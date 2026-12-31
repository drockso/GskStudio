//! CNC documents are in-memory tabs. Only a verified upload commits a save.
use super::*;
use gsk::client::{Client, Config};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub net: [String; 3],
    pub name: String,
}
impl Source {
    pub fn location(&self) -> String {
        format!("{}:{}{DIR}/{}", self.net[0], self.net[1], self.name)
    }
    fn path(&self) -> String {
        format!("{DIR}/{}", self.name)
    }
}
#[derive(Clone, Debug)]
pub enum Done {
    Open(Source, Arc<Vec<u8>>),
    Save(Source, Arc<Vec<u8>>, String),
    Selected(String),
}
fn download(cfg: Config, src: Source, meter: &mut Meter) -> gsk::Result<Done> {
    let _turn=crate::device::enter(cfg.address);
    let mut client = Client::connect(cfg)?;
    let path = src.path();
    let size = client.stat(&path)?.size;
    if size > 16 * 1024 * 1024 {
        return Err(gsk::Error::Invalid(
            tr("Нужен текстовый файл G-кода до 16 МБ").into(),
        ));
    }
    meter.state.total = size as u64;
    meter.begin(Phase::Download, size);
    let mut bytes = Vec::new();
    client.receive(&path, &mut meter.wrap(&mut bytes))?;
    Ok(Done::Open(src, Arc::new(bytes)))
}
fn upload(
    cfg: Config,
    src: Source,
    bytes: Vec<u8>,
    original: String,
    reload: bool,
    meter: &mut Meter,
) -> gsk::Result<Done> {
    let mut tmp = tempfile::NamedTempFile::new()?;
    tmp.write_all(&bytes)?;
    let job = Job {
        config: cfg,
        remote: src.path(),
        local: tmp.path().into(),
        replace: true,
        action: Action::Send,
    };
    let Outcome::Uploaded(detail, _, _) =
        job.execute_guarded(None, meter, reload, Some(&original))?
    else {
        unreachable!()
    };
    Ok(Done::Save(src, Arc::new(bytes), detail))
}
impl Workspace {
    fn remote_tab(&self, source: &Source) -> Option<usize> {
        self.docs
            .iter()
            .position(|d| d.remote.as_ref() == Some(source))
    }
    pub(crate) fn show_remote(&mut self, src: Source, bytes: Vec<u8>) -> io::Result<()> {
        let mut d = Document::from_disk(Path::new(&src.name), bytes, None)?;
        d.path = None;
        d.remote = Some(src.clone());
        self.index = if let Some(i) = self.remote_tab(&src) {
            if !self.docs[i].dirty {
                self.docs[i] = d;
            }
            i
        } else {
            self.docs.push(d);
            self.docs.len() - 1
        };
        self.tool = Tool::None;
        self.active = true;
        self.message.clear();
        Ok(())
    }
}
impl Studio {
    fn remote_task(
        &mut self,
        src: Source,
        action: Action,
        label: &str,
        run: impl FnOnce(Config, &mut Meter) -> gsk::Result<Done> + Send + 'static,
    ) -> Task<Msg> {
        if (self.headless && (action != Action::Stat || !self.lib.mcp_cnc_write)) || self.busy.is_some() {
            return Task::none();
        }
        let title = format!("{label} · {}", src.name);
        if src.net != self.lib.net {
            return self.fail(&title,tr("Адрес ЧПУ изменился. Верните прежнее подключение или сохраните локальную копию.").into());
        }
        let cfg = match config(&src.net) {
            Ok(c) => c,
            Err(e) => return self.fail(&title, e),
        };
        let (mut meter, updates) = Meter::start(cfg.cancelled.clone());
        self.busy = Some((action, cfg.cancelled.clone(), title));
        self.modal = Dialog::None;
        self.cancelling = false;
        self.progress = (action != Action::Stat).then(Progress::default);
        Task::batch([
            updates,
            progress::worker(move || {
                Msg::ProgramDone(run(cfg, &mut meter).map_err(transfer::error))
            }),
        ])
    }
    pub fn program_action(&mut self, choose: bool) -> Task<Msg> {
        if (self.headless && (!choose || !self.lib.mcp_cnc_write))
            || self.editor.active
            || self.page != Page::Machine
            || self.machine_dir != MachineDir::Programs
            || self.remote.is_none()
        {
            return Task::none();
        }
        let Some(item) = self.selected() else {
            return Task::none();
        };
        let src = Source {
            net: self.lib.net.clone(),
            name: item.name.clone(),
        };
        if MachineDir::Programs.read_path(&src.name).is_none() {
            return Task::none();
        }
        self.modal = Dialog::None;
        if choose {
            let name = src.name.clone();
            return self.remote_task(
                src,
                Action::Stat,
                tr("Выбрать УП"),
                move |cfg, _| {
                    let _turn=crate::device::enter(cfg.address);
                    let mut client = Client::connect(cfg.clone())?;
                    client.stat(&format!("{DIR}/{name}"))?;
                    gskrm::program_selection::select(cfg.address, &name, &cfg.cancelled)?;
                    Ok(Done::Selected(name))
                },
            );
        }
        if let Some(i) = self.editor.remote_tab(&src)
            && self.editor.docs[i].dirty
        {
            self.editor.active = true;
            return self.editor_event(Event::Tab(i));
        }
        self.remote_task(
            src.clone(),
            Action::Receive,
            tr("Открыть в редакторе"),
            move |cfg, m| download(cfg, src, m),
        )
    }
    pub fn save_remote(&mut self) -> Task<Msg> {
        let Some(doc) = self.editor.current() else {
            return Task::none();
        };
        let Some(src) = doc.remote.clone() else {
            return Task::none();
        };
        if !doc.dirty {
            self.editor.message = tr("Сохранено").into();
            return Task::none();
        }
        let bytes = match doc.format.encode(&doc.content.text()) {
            Ok(b) => b,
            Err(e) => return self.fail(tr("Сохранить"), e.to_string()),
        };
        let hash = doc.saved_hash();
        let reload = !self.skip_reload;
        self.remote_task(
            src.clone(),
            Action::Send,
            tr("Сохранить на станке"),
            move |cfg, m| upload(cfg, src, bytes, hash, reload, m),
        )
    }
    pub fn program_done(&mut self, result: Result<Done, String>) -> Task<Msg> {
        let Some((_, _, title)) = self.busy.take() else {
            return Task::none();
        };
        self.progress = None;
        self.cancelling = false;
        let mut close = false;
        let mut focus = false;
        let result = match result {
            Ok(Done::Open(src, bytes)) => {
                focus = true;
                let location = src.location();
                self.editor
                    .show_remote(src, Arc::unwrap_or_clone(bytes))
                    .map(|_| location)
                    .map_err(|e| e.to_string())
            }
            Ok(Done::Selected(name)) => {
                self.notice = format!("{} · {name}", tr("УП выбрана"));
                Ok(self.notice.clone())
            }
            Ok(Done::Save(src, bytes, detail)) => {
                if let Some(Ok(list)) = self
                    .remote
                    .as_mut()
                    .and_then(|c| c.get_mut(&MachineDir::Programs))
                    && let Some(entry) = list.iter_mut().find(|f| f.name == src.name)
                {
                    entry.size = bytes.len() as u32;
                }
                if self.page == Page::Machine {
                    self.rebuild();
                }
                if let Some(i) = self.editor.remote_tab(&src) {
                    let d = &mut self.editor.docs[i];
                    d.original = Arc::unwrap_or_clone(bytes);
                    d.dirty = false;
                    d.typing = None;
                    d.generation = generation();
                    self.editor.message = format!("{} · {}", tr("Сохранено"), src.location());
                    close = self.editor.closing && self.editor.index == i;
                    focus = true;
                }
                Ok(detail)
            }
            Err(e) => Err(e),
        };
        let ok = result.is_ok();
        let detail = result.unwrap_or_else(|e| e);
        self.lib.history.insert(
            0,
            Record {
                mcp:self.headless, transfer:true,
                date: library::now(),
                target: format!(
                    "{} · {}:{}",
                    self.lib.model, self.lib.net[0], self.lib.net[1]
                ),
                title: title.clone(),
                detail: detail.clone(),
                ok,
            },
        );
        self.operation_logged();
        self.save();
        if !ok {
            return self.fail(&title, detail);
        }
        if close {
            return self.editor_event(Event::Discard);
        }
        if focus {
            return operation::focus("nc-edit");
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source() -> Source {
        Source {
            net: ["127.0.0.1".into(), "6000".into(), "0".into()],
            name: "O1006.CNC".into(),
        }
    }
    #[test]
    fn remote_and_local_are_distinct() {
        let mut w = Workspace::default();
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("O1006.CNC");
        fs::write(&local, b"local").unwrap();
        w.open(&local).unwrap();
        w.show_remote(source(), b"O1006\r\nM30".to_vec()).unwrap();
        assert_eq!(w.docs.len(), 2);
        assert_eq!(w.watched().len(), 1);
        assert!(w.current().unwrap().path.is_none());
        w.docs[1].transform("O1006\n(edited)\nM30".into());
        w.show_remote(source(), b"other".to_vec()).unwrap();
        assert_eq!(w.docs.len(), 2);
        assert!(w.docs[1].content.text().contains("edited"));
        let dest = dir.path().join("copy.CNC");
        w.docs[1].save(&dest).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"O1006\r\n(edited)\r\nM30");
        assert!(w.docs[1].remote.is_none());
        assert_eq!(fs::read(local).unwrap(), b"local");
    }
    #[test]
    fn edited_tab_does_not_follow_changed_endpoint() {
        let mut app = Studio::default();
        app.editor.show_remote(source(), b"O1006".to_vec()).unwrap();
        app.editor.docs[0].transform("O1006\nM30".into());
        app.lib.net[0] = "192.0.2.1".into();
        let _ = app.update(Msg::Ed(Event::Save(false)));
        assert!(app.busy.is_none() && app.editor.docs[0].dirty);
        assert!(matches!(app.modal, Dialog::Result(false, ..)));
    }
    #[test]
    fn menu_deletes_only_after_confirmation() {
        let rows = (1..4)
            .map(|i| gsk::client::DirEntry {
                name: format!("O100{i}.CNC"),
                size: 100,
                mode: 0x100600,
            })
            .collect();
        let mut app = Studio {
            remote: Some([(MachineDir::Programs, Ok(rows))].into_iter().collect()),
            ..Studio::default()
        };
        let _ = app.navigate(Page::Machine);
        let _ = app.update(Msg::Extend(1, true, false));
        let _ = app.update(Msg::ProgramMenu(1, iced::Point::ORIGIN));
        assert!(matches!(app.modal, Dialog::ProgramMenu(_)));
        assert_eq!(app.picked, Some(1));
        let _ = app.update(Msg::ProgramDelete);
        let Dialog::DeleteRemote(plan) = &app.modal else {
            panic!()
        };
        assert_eq!(plan.files.len(), 2);
        assert!(app.busy.is_none());
    }
    #[test]
    #[ignore = "python -B tests/remote_edit_smoke.py"]
    fn remote_editor_loopback() {
        let Ok(port) = std::env::var("STUDIO_EDITOR_TEST_PORT") else {
            return;
        };
        let mut cfg = Config::new(std::net::Ipv4Addr::LOCALHOST);
        cfg.port = port.parse().unwrap();
        let mut src = source();
        src.net[1] = port;
        let Done::Open(src, bytes) = download(cfg.clone(), src, &mut Meter::default()).unwrap()
        else {
            panic!()
        };
        let mut w = Workspace::default();
        w.show_remote(src.clone(), Arc::unwrap_or_clone(bytes))
            .unwrap();
        let d = &mut w.docs[0];
        let hash = d.saved_hash();
        d.transform("O1006\n(updated)\nM30".into());
        let bytes = d.format.encode(&d.content.text()).unwrap();
        let Done::Save(_, _, detail) = upload(
            cfg.clone(),
            src.clone(),
            bytes,
            hash.clone(),
            false,
            &mut Meter::default(),
        )
        .unwrap() else {
            panic!()
        };
        assert!(detail.contains("SHA-256"));
        assert!(
            upload(
                cfg,
                src,
                b"stale".to_vec(),
                hash,
                false,
                &mut Meter::default()
            )
            .is_err()
        );
    }
}
