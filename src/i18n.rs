use std::{
    collections::HashMap,
    fmt,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Language {
    #[default]
    Russian,
    English,
    German,
    Spanish,
    French,
    Chinese,
}

impl Language {
    pub const ALL: [Self; 6] = [
        Self::Russian,
        Self::English,
        Self::German,
        Self::Spanish,
        Self::French,
        Self::Chinese,
    ];
    pub fn code(self) -> &'static str {
        ["ru", "en", "de", "es", "fr", "zh-CN"][self as usize]
    }
    pub fn active() -> Self {
        LOCAL_LANGUAGE
            .get()
            .unwrap_or_else(|| Self::ALL[ACTIVE.load(Ordering::Relaxed)])
    }
    pub fn activate_local(self) {
        LOCAL_LANGUAGE.set(Some(self));
    }
    pub fn activate(self) {
        ACTIVE.store(self as usize, Ordering::Relaxed)
    }
    pub fn parse(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|l| l.code() == code.trim())
            .unwrap_or_default()
    }
}
impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            [
                "Русский",
                "English",
                "Deutsch",
                "Español",
                "Français",
                "简体中文",
            ][*self as usize],
        )
    }
}
thread_local! { static LOCAL_LANGUAGE: std::cell::Cell<Option<Language>> = const { std::cell::Cell::new(None) }; }
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

// Russian source text is the key. Never look up file contents, paths or user labels.
static TABLE: LazyLock<HashMap<&str, [&str; 6]>> = LazyLock::new(|| {
    include_str!("translations.tsv")
        .lines()
        .map(|line| {
            let row: [&str; 6] = line
                .split('\t')
                .collect::<Vec<_>>()
                .try_into()
                .expect("six translations per row");
            (row[0], row)
        })
        .collect()
});

// New OS threads do not inherit the MCP session's thread-local language.
pub fn spawn_localized<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> std::thread::JoinHandle<T> {
    let lang = Language::active();
    std::thread::spawn(move || {
        lang.activate_local();
        job()
    })
}

pub fn tr(key: &'static str) -> &'static str {
    let lang = Language::active();
    if lang == Language::Russian {
        return key;
    }
    TABLE.get(key).map_or(key, |row| row[lang as usize])
}

// Only substitute slots in the template. Values may themselves contain braces.
pub fn render(key: &'static str, args: &[&dyn fmt::Display]) -> String {
    use fmt::Write;
    let mut tail = tr(key);
    let mut out = String::new();
    for arg in args {
        let (prefix, rest) = tail.split_once('{').expect("missing translation slot");
        out.push_str(prefix);
        write!(out, "{arg}").unwrap();
        tail = rest.split_once('}').unwrap().1;
    }
    out.push_str(tail);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn language_is_inherited_by_background_jobs() {
        let operator = Language::active();
        for lang in Language::ALL {
            std::thread::spawn(move || {
                lang.activate_local();
                let result = spawn_localized(|| (Language::active(), tr("Параметры ЧПУ")))
                    .join()
                    .unwrap();
                assert_eq!(result, (lang, TABLE["Параметры ЧПУ"][lang as usize]));
            })
            .join()
            .unwrap();
        }
        assert_eq!(operator, Language::active());
    }

    #[test]
    fn reference_translations_are_complete() {
        for (text, skip) in [
            (include_str!("980mdi.tsv"), 3),
            (include_str!("980mdc.tsv"), 3),
            (include_str!("980tdc.tsv"), 4),
            (include_str!("980ttc.tsv"), 4),
            (include_str!("988t.tsv"), 4),
            (include_str!("988ta.tsv"), 4),
            (include_str!("988tc.tsv"), 4),
            (include_str!("commands.tsv"), 1),
        ] {
            for line in text.lines() {
                let fields: Vec<_> = line.split('\t').skip(skip).collect();
                assert_eq!(fields.len(), Language::ALL.len(), "{line}");
                for (i, s) in fields.iter().enumerate() {
                    assert!(!s.trim().is_empty(), "{line}");
                    if i > 0 {
                        assert!(
                            !s.chars().any(|c| matches!(c, 'А'..='я' | 'Ё' | 'ё')),
                            "{line}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn translations_are_complete() {
        assert_eq!(
            TABLE.len(),
            include_str!("translations.tsv").lines().count()
        );
        for (key, row) in TABLE.iter() {
            let slots = |s: &str| {
                s.split('{')
                    .skip(1)
                    .map(|p| p.split_once('}').unwrap().0.to_owned())
                    .collect::<Vec<_>>()
            };
            for lang in Language::ALL {
                let s = row[lang as usize];
                assert!(!s.is_empty());
                assert_eq!(slots(key), slots(s), "{s}");
                if lang != Language::Russian {
                    assert!(
                        !s.chars().any(|c| matches!(c, 'А'..='я' | 'Ё' | 'ё')),
                        "{s}"
                    )
                }
                assert_eq!(Language::parse(lang.code()), lang)
            }
        }
        assert_eq!(render("Размер {name}", &[&"A{B}"]), "Размер A{B}");
    }
}
