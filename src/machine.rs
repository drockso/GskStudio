use super::*;
use gsk::client::{Client, DirEntry};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MachineDir {
    System,
    #[default]
    Programs,
    Ladder,
}
pub type Catalog = HashMap<MachineDir, Result<Vec<DirEntry>, String>>;

impl MachineDir {
    pub const ALL: [Self; 3] = [Self::System, Self::Programs, Self::Ladder];
    pub fn path(self) -> &'static str {
        match self {
            Self::System => "/user/NCDATA",
            Self::Programs => DIR,
            Self::Ladder => "/user/LDFILE",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::System => tr("Системные файлы"),
            Self::Programs => tr("Программы"),
            Self::Ladder => tr("Лестничные схемы"),
        }
    }
    pub fn read_path(self, name: &str) -> Option<String> {
        if name.trim() != name
            || name.ends_with('.')
            || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        {
            return None;
        }
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        let supported = match self {
            Self::System => matches!(ext.as_str(), "par" | "cmp" | "wmp" | "tll" | "mco" | "spr"),
            Self::Programs => ext == "cnc",
            Self::Ladder => matches!(ext.as_str(), "ld2" | "ldx"),
        };
        let path = format!("{}/{name}", self.path());
        (supported && wire::validate_path(&path).is_ok()).then_some(path)
    }
}

pub fn catalog(client: &mut Client) -> gsk::Result<Catalog> {
    let mut result = Catalog::new();
    // List programs first so a restricted system folder never prevents access to them.
    for dir in [MachineDir::Programs, MachineDir::System, MachineDir::Ladder] {
        let entries = match client.list(dir.path()) {
            Ok(mut files) => {
                files.retain(|f| !f.is_directory() && dir.read_path(&f.name).is_some());
                Ok(files)
            }
            Err(gsk::Error::Cancelled) => return Err(gsk::Error::Cancelled),
            Err(e @ gsk::Error::Remote { .. }) => Err(transfer::read_error(dir.path(), e)),
            Err(e) => return Err(e),
        };
        result.insert(dir, entries);
    }
    if result.values().all(Result::is_err) {
        return Err(gsk::Error::Invalid(
            MachineDir::ALL
                .iter()
                .filter_map(|dir| {
                    Some(format!(
                        "{} · {}",
                        dir.title(),
                        result.get(dir)?.as_ref().err()?
                    ))
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ));
    }
    Ok(result)
}

impl MachineDir {
    pub fn for_name(name: &str) -> Self {
        match name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("par" | "cmp" | "wmp" | "tll" | "mco" | "spr") => Self::System,
            Some("ld2" | "ldx") => Self::Ladder,
            _ => Self::Programs,
        }
    }
}
impl Studio {
    pub fn transfer_dir(&self) -> MachineDir {
        if self.page == Page::Machine {
            self.machine_dir
        } else {
            self.selected().map_or(MachineDir::Programs, |item| {
                MachineDir::for_name(&item.name)
            })
        }
    }
    pub fn machine_name(&self) -> String {
        if self.transfer_dir() != MachineDir::Programs
            || self.page == Page::Machine
                && self.upload.is_none()
                && self.selected().is_some_and(|f| f.name == self.draft)
        {
            self.draft.clone()
        } else {
            self.draft.trim().to_ascii_uppercase()
        }
    }
    pub fn machine_path(&self, name: &str) -> Option<String> {
        let dir = self.transfer_dir();
        if self.page == Page::Machine && self.upload.is_none() {
            if self
                .selected()
                .is_some_and(|f| f.name == name && f.location == dir.path())
            {
                return dir.read_path(name);
            }
        }
        if dir != MachineDir::Programs {
            let original = if self.page == Page::Machine {
                basename(self.upload.as_deref()?)
            } else {
                self.selected()?.name.clone()
            };
            if original != name {
                return None;
            }
            return dir.read_path(name);
        }
        wire::program_path(DIR, name).ok()
    }
    pub fn choose_upload(&mut self) -> Task<Msg> {
        let extensions = match self.machine_dir {
            MachineDir::Programs => &["cnc", "tap", "nc", "txt", "ngc", "mpf"][..],
            MachineDir::Ladder => &["ld2", "ldx"][..],
            MachineDir::System => &["par", "cmp", "wmp", "tll", "mco", "spr"][..],
        };
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr("Отправить на станок"))
            .add_filter(self.machine_dir.title(), extensions)
            .pick_file()
        else {
            return Task::none();
        };
        self.upload_path(path)
    }
    pub fn upload_path(&mut self, path: PathBuf) -> Task<Msg> {
        let name = basename(&path);
        if MachineDir::for_name(&name) != self.machine_dir
            || (self.machine_dir != MachineDir::Programs
                && self.machine_dir.read_path(&name).is_none())
        {
            return self.fail(
                tr("Отправка на станок"),
                tr("Файл не подходит для выбранного каталога.").into(),
            );
        }
        let task = self.modal(Dialog::Transfer(Action::Send));
        self.draft = if self.machine_dir != MachineDir::Programs || valid_name(&name) {
            name
        } else {
            String::new()
        };
        self.upload = Some(path);
        task
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_paths() {
        for d in MachineDir::ALL {
            assert!(d.read_path("../NCPROG/O1001.CNC").is_none());
            assert!(d.read_path("C:\\test.ld2").is_none());
        }
        assert!(MachineDir::Programs.read_path("PARAM.PAR").is_none());
        assert!(MachineDir::System.read_path("O1234.CNC").is_none());
        assert!(MachineDir::Ladder.read_path("TOFF.CMP").is_none());
        assert!(
            MachineDir::Ladder
                .read_path("TZB980MDi-PROBEMOD.LD2")
                .is_some()
        );
    }
    #[test]
    #[ignore = "run with python test_gui.py"]
    fn browse_three_directories() {
        let mut config = gsk::client::Config::new(std::net::Ipv4Addr::LOCALHOST);
        config.port = std::env::var("GSK_DIR_PORT").unwrap().parse().unwrap();
        config.local_port = 0;
        let mut client = Client::connect(config.clone()).unwrap();
        let mut app = Studio {
            remote: Some(catalog(&mut client).unwrap()),
            ..Studio::default()
        };
        let _ = app.navigate(Page::Machine);
        let tmp = tempfile::tempdir().unwrap();
        for (dir, file) in [
            (MachineDir::System, "param.par"),
            (MachineDir::Programs, "O1006.CNC"),
            (MachineDir::Ladder, "TZB980MDi-A.LD2"),
        ] {
            let _ = app.update(Msg::MachineDir(dir));
            assert_eq!(app.items.len(), 1);
            let _ = app.modal(Dialog::Transfer(Action::Receive));
            let name = app.machine_name();
            assert_eq!(name, file);
            let remote = app.machine_path(&name).unwrap();
            assert_eq!(remote, format!("{}/{file}", dir.path()));
            let local = tmp.path().join(file);
            Job {
                config: config.clone(),
                remote,
                action: Action::Receive,
                local: local.clone(),
                replace: false,
            }
            .execute_checked(None, &mut Meter::default())
            .unwrap();
            assert_eq!(std::fs::read(local).unwrap(), file.as_bytes());
            app.modal = Dialog::None;
            let source = tmp.path().join("updated").join(file);
            std::fs::create_dir_all(source.parent().unwrap()).unwrap();
            std::fs::write(&source, b"test replacement").unwrap();
            let _ = app.modal(Dialog::Transfer(Action::Send));
            app.upload = Some(source.clone());
            app.draft = file.into();
            if dir != MachineDir::Programs {
                assert!(!app.confirm_data);
                let _ = app.network(Action::Send);
                assert!(app.busy.is_none());
                assert!(app.machine_path("other.par").is_none());
            }
            let target = app.machine_path(&app.machine_name()).unwrap();
            assert_eq!(target, format!("{}/{file}", dir.path()));
            Job {
                config: config.clone(),
                remote: target,
                action: Action::Send,
                local: source,
                replace: true,
            }
            .execute_checked(None, &mut Meter::default())
            .unwrap();
            app.modal = Dialog::None;
        }
        let mut limited = config;
        limited.port = std::env::var("GSK_LIMITED_PORT").unwrap().parse().unwrap();
        let dirs = catalog(&mut Client::connect(limited).unwrap()).unwrap();
        assert!(
            dirs[&MachineDir::System]
                .as_ref()
                .unwrap_err()
                .contains("0x801A")
        );
        assert_eq!(dirs[&MachineDir::Programs].as_ref().unwrap().len(), 1);
        assert_eq!(dirs[&MachineDir::Ladder].as_ref().unwrap().len(), 1);
    }
}
