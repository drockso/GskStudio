use crate::i18n::{Language, tr};
use crate::{DIR, project};
use gsk::{client::Config, wire};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Library {
    #[serde(default)]
    pub model: crate::Model,
    pub net: [String; 3],
    #[serde(default)]
    pub macro_modbus: bool,
    #[serde(default)]
    pub panel_standard: bool,
    #[serde(default)]
    pub mcp_enabled: bool,
    #[serde(default)]
    pub mcp_cnc_write: bool,
    #[serde(default)]
    pub mcp_data_write: bool,
    #[serde(default)]
    pub mcp_plc_write: bool,
    #[serde(default)]
    pub mcp_port: Option<u16>,
    pub folders: Vec<Folder>,
    pub stars: HashSet<PathBuf>,
    pub history: Vec<Record>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub transfer: bool,
    #[serde(default)]
    pub mcp: bool,
    pub date: String,
    pub target: String,
    pub title: String,
    pub detail: String,
    pub ok: bool,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Folder {
    pub id: usize,
    pub parent: usize,
    #[serde(default)]
    pub ladder: bool,
    #[serde(default)]
    pub custom_name: bool,
    pub name: String,
    pub source: Option<PathBuf>,
    pub files: Vec<PathBuf>,
}
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Meta {
    pub bytes: u64,
    pub modified: Option<std::time::SystemTime>,
    pub changed: Option<bool>,
    pub date: String,
    pub missing: bool,
}
impl Meta {
    pub fn read(path: &Path) -> Self {
        match fs::metadata(path) {
            Ok(m) if m.is_file() => {
                let time = m
                    .modified()
                    .ok()
                    .map(chrono::DateTime::<chrono::Local>::from);
                Self {
                    bytes: m.len(),
                    modified: time.map(Into::into),
                    changed: None,
                    date: time
                        .map(|t| t.format("%d.%m.%Y  %H:%M:%S").to_string())
                        .unwrap_or_default(),
                    missing: false,
                }
            }
            _ => Self {
                missing: true,
                ..Self::default()
            },
        }
    }
}

pub fn now() -> String {
    chrono::Local::now()
        .format("%d.%m.%Y  %H:%M:%S")
        .to_string()
}
pub fn save_language(lang: Language) -> io::Result<()> {
    let path = save_path()?.with_file_name("language.txt");
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(lang.code().as_bytes())?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
pub fn size(bytes: u64) -> String {
    let decimal = if matches!(Language::active(), Language::English | Language::Chinese) {
        "."
    } else {
        ","
    };
    match bytes {
        0..1024 => crate::i18n::render("{bytes} Б", &[&bytes]),
        1024..1048576 => crate::i18n::render(
            "{:.1} КБ",
            &[&format!("{:.1}", bytes as f64 / 1024.).replace('.', decimal)],
        ),
        _ => crate::i18n::render(
            "{:.2} МБ",
            &[&format!("{:.2}", bytes as f64 / 1048576.).replace('.', decimal)],
        ),
    }
}
pub fn basename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn valid_name(name: &str) -> bool {
    wire::program_path(DIR, name).is_ok()
}
pub fn config(net: &[String; 3]) -> Result<Config, String> {
    let ip: std::net::Ipv4Addr = net[0]
        .trim()
        .parse()
        .map_err(|_| tr("Введите IPv4-адрес станка"))?;
    if ip.octets()[0] == 0 || ip.is_multicast() || ip.is_broadcast() {
        return Err(tr("Укажите адрес одного контроллера").into());
    }
    let mut cfg = Config::new(ip);
    cfg.port = net[1]
        .trim()
        .parse()
        .ok()
        .filter(|n| *n != 0)
        .ok_or(tr("Порт ЧПУ должен быть от 1 до 65535"))?;
    // Keep existing bindings compatible. An invalid legacy value means automatic selection.
    cfg.local_port = net[2].trim().parse().unwrap_or(0);
    Ok(cfg)
}
pub fn save_path() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("GSK Studio").join("workspace.json"))
        .ok_or_else(|| io::Error::other(tr("Не найден каталог LocalAppData")))
}
impl Folder {
    pub fn is_ladder(&self) -> bool {
        self.parent != 0
            && (self.ladder
                || matches!(
                    self.name.trim().to_lowercase().as_str(),
                    "ladder" | "ladder file" | "ladder files" | "лестничные схемы"
                ))
    }
}
impl Library {
    pub fn ladder(&self, project: usize) -> Option<usize> {
        self.folders
            .iter()
            .find(|f| f.parent == project && f.is_ladder())
            .map(|f| f.id)
    }
    pub fn ensure_ladder(&mut self, project: usize) -> Option<usize> {
        if self.folder(project)?.parent != 0 {
            return None;
        }
        if let Some(id) = self.ladder(project) {
            return Some(id);
        }
        let id = self.create(project, "Ladder".into());
        self.folders.last_mut()?.ladder = true;
        Some(id)
    }

    pub fn load() -> (Self, Option<String>, bool) {
        if let Ok(path) = save_path()
            && path.exists()
        {
            match fs::read(&path).and_then(|b| serde_json::from_slice(&b).map_err(io::Error::other))
            {
                Ok(lib) => return (lib, None, false),
                Err(e) => {
                    return (
                        Self::initial().0,
                        Some(crate::i18n::render(
                            "Не удалось прочитать {}. Сохранение отключено. {e}",
                            &[&path.display(), &e],
                        )),
                        true,
                    );
                }
            }
        }
        let (lib, warning) = Self::initial();
        (lib, warning, false)
    }
    fn initial() -> (Self, Option<String>) {
        let ini = std::env::var_os("LOCALAPPDATA")
            .and_then(|p| {
                fs::read(
                    PathBuf::from(p)
                        .join(r"VirtualStore\Program Files (x86)\GSKComm-M\bin\GSKCC.ini"),
                )
                .ok()
            })
            .or_else(|| fs::read(r"C:\Program Files (x86)\GSKComm-M\bin\GSKCC.ini").ok())
            .unwrap_or_default();
        let ini = project::decode(&ini);
        let value = |k: &str, default: &str| {
            ini.lines()
                .filter_map(|s| s.split_once('='))
                .find(|(key, _)| key.trim() == k)
                .map(|(_, v)| v.trim())
                .unwrap_or(default)
                .to_owned()
        };
        let mut lib = Self {
            model: crate::Model::from_code(&value("CNCType", "4")),
            net: [
                value("DestIP", "192.168.0.100"),
                value("DestPort", "6000"),
                value("LocalPort", "0"),
            ],
            ..Self::default()
        };
        let mut errors = vec![];
        for (k, v) in ini.lines().filter_map(|l| l.split_once('=')) {
            if k.strip_prefix("Project")
                .is_some_and(|s| s.parse::<usize>().is_ok())
                && !v.trim().is_empty()
                && let Err(e) = lib.import(Path::new(v.trim()))
            {
                errors.push(e)
            }
        }
        (lib, (!errors.is_empty()).then(|| errors.join("\n")))
    }
    pub fn save(&self) -> io::Result<()> {
        let path = save_path()?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut tmp, self)?;
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    pub fn folder(&self, id: usize) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }
    pub fn ancestors(&self, mut id: usize) -> Vec<usize> {
        let mut ids = Vec::new();
        while let Some(f) = self.folder(id) {
            if ids.contains(&id) {
                break;
            }
            ids.push(id);
            id = f.parent;
        }
        ids.reverse();
        ids
    }
    pub fn create(&mut self, parent: usize, name: String) -> usize {
        let id = self.folders.iter().map(|f| f.id).max().unwrap_or_default() + 1;
        self.folders.push(Folder {
            id,
            parent,
            name,
            ..Folder::default()
        });
        id
    }
    pub fn import(&mut self, path: &Path) -> Result<usize, String> {
        if self
            .folders
            .iter()
            .any(|f| f.source.as_deref() == Some(path))
        {
            return Err(tr("Этот проект уже есть в библиотеке").into());
        }
        let nodes = project::load(path).ok_or_else(|| {
            crate::i18n::render("Не удалось прочитать проект {}", &[&path.display()])
        })?;
        let start = self.folders.len();
        let mut levels = [0; 34];
        for n in nodes {
            if let Some(file) = n.path {
                let file = if file.is_absolute() {
                    file
                } else {
                    path.parent().unwrap_or(Path::new(".")).join(file)
                };
                self.folders[levels[n.level - 1]].files.push(file);
            } else {
                let parent = if n.level == 1 {
                    0
                } else {
                    self.folders[levels[n.level - 1]].id
                };
                let title = match n.label.as_str() {
                    "Part Programs" => "Программы",
                    "System Files" => "Системные файлы",
                    "Ladder File" | "Ladder Files" => "Ladder",
                    _ => n.label.strip_suffix("(980MDc)").unwrap_or(&n.label),
                };
                levels[n.level] = self.folders.len();
                self.create(parent, title.to_owned());
                self.folders[levels[n.level]].source = n.source;
            }
        }
        Ok(self.folders[start].id)
    }
    pub fn remove(&mut self, id: usize) {
        let subtree: HashSet<_> = self
            .folders
            .iter()
            .filter(|f| self.ancestors(f.id).contains(&id))
            .map(|f| f.id)
            .collect();
        self.folders.retain(|f| !subtree.contains(&f.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ladder_is_unique_in_each_project_and_removal_keeps_sources() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("example.LD2");
        std::fs::write(&file, b"test").unwrap();
        let mut lib = Library::default();
        let a = lib.create(0, "First".into());
        let b = lib.create(0, "Second".into());
        let old = lib.create(a, "Лестничные схемы".into());
        assert_eq!(lib.ensure_ladder(a), Some(old));
        assert_eq!(lib.ladder(b), None);
        let id = lib.ensure_ladder(b).unwrap();
        assert_eq!(lib.ensure_ladder(b), Some(id));
        assert_eq!(lib.ensure_ladder(id), None);
        lib.folders
            .iter_mut()
            .find(|f| f.id == id)
            .unwrap()
            .files
            .push(file.clone());
        let mut restored: Library =
            serde_json::from_slice(&serde_json::to_vec(&lib).unwrap()).unwrap();
        assert_eq!(restored.ladder(b), Some(id));
        restored.remove(b);
        assert!(restored.folder(id).is_none());
        assert_eq!(restored.ladder(a), Some(old));
        assert_eq!(std::fs::read(file).unwrap(), b"test");
    }
}
