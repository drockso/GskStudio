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
        Self::ALL[ACTIVE.load(Ordering::Relaxed)]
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
                    assert!(!s.contains(['я', 'ы', 'ж', 'ч']), "{s}")
                }
                assert_eq!(Language::parse(lang.code()), lang)
            }
        }
        assert_eq!(render("Размер {name}", &[&"A{B}"]), "Размер A{B}");
    }
}
