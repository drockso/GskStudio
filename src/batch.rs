use super::*;
use std::fs;

#[derive(Default)]
pub struct Selection {
    pub paths: HashSet<PathBuf>,
    anchor: Option<PathBuf>,
    range_base: Option<HashSet<PathBuf>>,
}
impl Selection {
    pub fn add_focus(&mut self, path: &Path) {
        self.anchor = Some(path.to_owned());
        self.range_base = None;
        self.paths.insert(path.to_owned());
    }
}

impl Studio {
    pub fn select_row(&mut self, i: usize, ctrl: bool, shift: bool) -> Task<Msg> {
        if !ctrl && !shift {
            return self.pick(i);
        }
        let Some(item) = self.items.get(i) else {
            return Task::none();
        };
        let path = item.path.clone();
        let anchor = self
            .selection
            .anchor
            .as_ref()
            .and_then(|a| self.items.iter().position(|f| &f.path == a))
            .or(self.picked)
            .unwrap_or(i);
        let set = &mut self.selection.paths;
        if shift {
            if ctrl {
                // Keep disjoint selections, but shrink the current range on reversal.
                let base = self.selection.range_base.get_or_insert_with(|| set.clone());
                set.clone_from(base);
            } else {
                self.selection.range_base = None;
                set.clear()
            }
            self.selection.anchor = Some(self.items[anchor].path.clone());
            set.extend(
                self.items[i.min(anchor)..=i.max(anchor)]
                    .iter()
                    .map(|f| f.path.clone()),
            );
        } else {
            self.selection.range_base = None;
            self.selection.anchor = Some(path.clone());
            if !set.insert(path.clone()) {
                set.remove(&path);
                let next = self
                    .items
                    .iter()
                    .position(|f| set.contains(&f.path))
                    .unwrap_or(self.items.len());
                return self.focus_row(next);
            }
        }
        self.focus_row(i)
    }

    pub fn send_selected(&mut self) -> Task<Msg> {
        if !matches!(self.modal, Dialog::None | Dialog::File(_))
            || self.selected().is_none()
            || self.page == Page::Machine
        {
            return Task::none();
        }
        if self.selection.paths.len() <= 1 {
            return self.modal(Dialog::Transfer(Action::Send));
        }
        let paths = self
            .items
            .iter()
            .filter(|f| self.selection.paths.contains(&f.path))
            .map(|f| f.path.clone())
            .collect();
        self.prepare_batch(paths, false)
    }

    pub fn send_folder(&mut self, id: usize) -> Task<Msg> {
        if self.modal != Dialog::Folder(id) || self.lib.folder(id).is_none() {
            return Task::none();
        }
        let paths = self.folder_programs(id);
        self.prepare_batch(paths, true)
    }
    pub(crate) fn folder_programs(&self, id: usize) -> Vec<PathBuf> {
        self.lib
            .folders
            .iter()
            .filter(|f| self.lib.ancestors(f.id).contains(&id))
            .flat_map(|f| f.files.iter().cloned())
            .collect()
    }

    fn prepare_batch(&mut self, paths: Vec<PathBuf>, folder: bool) -> Task<Msg> {
        if let Err(e) = self.lib.model.check_network() {
            return self.fail(tr("Контроллер ЧПУ"), e);
        }
        self.batch_id += 1;
        let id = self.batch_id;
        self.batch = None;
        self.modal = Dialog::Batch(id);
        self.error.clear();
        self.replace = true;
        Task::perform(
            async move { prepare(paths, folder).map(Arc::new) },
            move |r| Msg::Prepared(id, r),
        )
    }

    pub fn start_batch(&mut self) -> Task<Msg> {
        self.start_batch_checked(false)
    }
    pub fn start_batch_checked(&mut self, verify_sources: bool) -> Task<Msg> {
        if !matches!(self.modal, Dialog::Batch(_)) {
            return Task::none();
        }
        let Some(plan) = self.batch.take() else {
            return Task::none();
        };
        let cfg = match config(&self.lib.net) {
            Ok(c) => c,
            Err(e) => return self.fail(tr("Проверьте настройки связи"), e),
        };
        let replace = self.replace;
        let flag = cfg.cancelled.clone();
        let total = plan.files.len();
        self.busy = Some((
            Action::Send,
            flag.clone(),
            format!("{} · 1/{total}", tr("Отправка на станок")),
        ));
        self.modal = Dialog::None;
        self.cancelling = false;
        self.remote = None;
        self.last_read = None;
        let (meter, updates) = Meter::start(flag);
        self.progress = Some(Progress::default());
        Task::batch([
            updates,
            Task::run(queue(plan, cfg, replace, meter, verify_sources, replace && (if self.headless {self.mcp.reload_confirmed} else {!self.skip_reload})), |msg| msg),
        ])
    }
}
fn queue(
    plan: Arc<Plan>,
    cfg: gsk::client::Config,
    replace: bool,
    mut meter: Meter,
    verify_sources: bool,
    reload: bool,
) -> impl iced::futures::Stream<Item = Msg> {
    let total = plan.files.len();
    meter.state.total = plan.files.iter().map(|f| 2 * f.bytes).sum();
    let flag = cfg.cancelled.clone();
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    crate::i18n::spawn_localized(move || {
        // The MCP review concerns every source. Reject stale plans before opening the CNC.
        if verify_sources {
            for file in &plan.files {
                if flag.load(Ordering::Relaxed) || tx.is_closed() {
                    break;
                }
                let hash = fs::File::open(&file.source)
                    .ok()
                    .and_then(|mut f| transfer::hash_file(&mut f).ok());
                if hash.as_ref() != Some(&file.hash) {
                    let _ = tx.unbounded_send(Msg::BatchEnd(Err(format!(
                        "{} · {}",
                        file.name,
                        tr("Файл изменился. Передача остановлена.")
                    ))));
                    return;
                }
            }
        }
        let mut done = 0;
        let mut error = None;
        for file in &plan.files {
            if flag.load(Ordering::Relaxed) {
                error = Some(tr("Операция отменена").into());
                break;
            }
            let name = &file.name;
            if tx
                .unbounded_send(Msg::Progress(format!("{}/{total} · {name}", done + 1)))
                .is_err()
            {
                return;
            }
            let job = Job {
                config: cfg.clone(),
                action: Action::Send,
                local: plan.dir.path().join(name),
                remote: format!("{DIR}/{name}"),
                replace,
            };
            match job.execute_with_reload(Some(&file.hash), &mut meter, reload) {
                Ok(Outcome::Uploaded(detail, _, hash)) => {
                    done += 1;
                    if tx
                        .unbounded_send(Msg::Verified(file.source.clone(), hash, detail))
                        .is_err()
                    {
                        return;
                    }
                }
                Err(e) => {
                    error = Some(format!("{name} · {}", transfer::error(e)));
                    break;
                }
                _ => unreachable!(),
            }
        }
        let summary = format!("{} · {done}/{total}", tr("Отправлено и проверено"));
        let result = match error {
            Some(e) => Err(format!("{summary}\n{e}")),
            None => Ok(Outcome::Info(summary)),
        };
        let _ = tx.unbounded_send(Msg::BatchEnd(result));
    });
    rx
}

#[derive(Debug)]
pub struct Plan {
    dir: tempfile::TempDir,
    pub files: Vec<Program>,
    pub skipped: usize,
}
#[derive(Debug)]
pub struct Program {
    pub hash: String,
    pub source: PathBuf,
    bytes: u64,
    pub name: String,
    pub mismatch: Option<String>,
}

// Freeze the exact bytes shown for confirmation before starting any network operation.
fn prepare(paths: Vec<PathBuf>, folder: bool) -> Result<Plan, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut names = HashMap::new();
    let mut skipped = 0;
    for source in paths {
        if !seen.insert(source.clone()) {
            continue;
        }
        let name = basename(&source).to_ascii_uppercase();
        if folder && !name.ends_with(".CNC") {
            skipped += 1;
            continue;
        }
        if !valid_name(&name) {
            return Err(format!(
                "{}\n{}",
                tr("Нужно имя вида O1234.CNC с латинской буквой O"),
                source.display()
            ));
        }
        if let Some(first) = names.insert(name.clone(), source.clone()) {
            return Err(format!(
                "{} · {name}\n{}\n{}",
                tr("Совпадают имена на ЧПУ"),
                first.display(),
                source.display()
            ));
        }
        let target = dir.path().join(&name);
        let meta = fs::metadata(&source).map_err(|e| format!("{name} · {e}"))?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > u32::MAX as u64 {
            return Err(format!(
                "{name} · {}",
                tr("Нужен файл размером от 1 байта до 4 ГБ минус 1 байт")
            ));
        }
        let mut input = fs::File::open(&source).map_err(|e| format!("{name} · {e}"))?;
        let mut output = fs::File::create(&target).map_err(|e| e.to_string())?;
        let n = std::io::copy(&mut input, &mut output).map_err(|e| format!("{name} · {e}"))?;
        drop(output);
        if n != meta.len()
            || input.metadata().ok().and_then(|m| m.modified().ok()) != meta.modified().ok()
        {
            return Err(format!(
                "{name} · {}",
                tr("Пустой файл или размер изменился")
            ));
        }
        let preview = Preview::load(&target);
        if let Some(e) = preview.error {
            return Err(format!("{name} · {e}"));
        }
        let mismatch = preview.program.filter(|p| format!("{p}.CNC") != name);
        let hash = transfer::hash_file(&mut fs::File::open(&target).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        files.push(Program {
            hash,
            bytes: n,
            source,
            name,
            mismatch,
        });
    }
    if files.is_empty() {
        return Err(tr("В папке нет программ CNC").into());
    }
    Ok(Plan {
        dir,
        files,
        skipped,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_and_send_defaults() {
        let mut app = Studio::default();
        for i in 0..5 {
            let name = format!("O{i:04}.CNC");
            app.items.push(Item {
                path: name.clone().into(),
                name,
                ..Default::default()
            });
        }
        let _ = app.pick(1);
        let _ = app.select_row(3, true, false);
        assert_eq!(app.selection.paths.len(), 2);
        let _ = app.select_row(3, true, false);
        assert_eq!(app.picked, Some(1));
        let _ = app.pick(1);
        let _ = app.select_row(4, false, true);
        assert_eq!(app.selection.paths.len(), 4);
        let _ = app.select_row(2, false, true);
        assert_eq!(app.selection.paths.len(), 2);
        let _ = app.update(Msg::SelectAll);
        assert_eq!(app.selection.paths.len(), 5);
        let _ = app.update(Msg::SendSelected);
        assert!(matches!(app.modal, Dialog::Batch(_)) && app.replace && app.busy.is_none());
        let _ = app.update(Msg::Back);
        let _ = app.update(Msg::Escape);
        assert_eq!(app.selection.paths.len(), 1);
        let _ = app.update(Msg::SendSelected);
        assert_eq!(app.modal, Dialog::Transfer(Action::Send));
        assert!(app.replace);
        let _ = app.update(Msg::Replace(false));
        let _ = app.update(Msg::Input("O0012.CNC".into()));
        assert!(!app.replace);
    }
    #[test]
    fn arrows_context_and_confirm_keys() {
        use iced::event::Status;
        use keyboard::{
            Key, Modifiers as M,
            key::{Code, Named, Physical},
        };
        let key = |named, code, mods, repeat| {
            Studio::shortcut(
                Key::Named(named),
                Physical::Code(code),
                mods,
                repeat,
                Status::Ignored,
            )
        };
        let mut app = Studio::default();
        app.lib.net = ["127.0.0.1".into(), "6000".into(), "0".into()];
        for i in 0..6 {
            let name = format!("O{i:04}.CNC");
            app.items.push(Item {
                path: name.clone().into(),
                name,
                ..Default::default()
            });
        }
        let _ = app.pick(0);
        let down = |mods| key(Named::ArrowDown, Code::ArrowDown, mods, false).unwrap();
        let up = |mods| key(Named::ArrowUp, Code::ArrowUp, mods, false).unwrap();
        let _ = app.update(down(M::SHIFT));
        assert_eq!(app.selection.paths.len(), 2);
        let _ = app.update(up(M::SHIFT));
        assert_eq!(app.selection.paths.len(), 1);
        let _ = app.update(Msg::Extend(3, true, false));
        let _ = app.update(down(M::CTRL | M::SHIFT));
        let _ = app.update(down(M::CTRL | M::SHIFT));
        let _ = app.update(up(M::CTRL | M::SHIFT));
        assert_eq!(app.selection.paths.len(), 3);
        assert!(app.selection.paths.contains(&app.items[0].path));
        let _ = app.update(down(M::CTRL));
        assert_eq!(app.selection.paths.len(), 4);
        let _ = app.update(Msg::More(0,iced::Point::ORIGIN));
        assert_eq!(app.modal, Dialog::File(iced::Point::ORIGIN));
        let _ = app.update(Msg::SendSelected);
        assert!(matches!(app.modal, Dialog::Batch(_)));
        let _ = app.update(Msg::DialogKey {
            uncaptured_enter: false,
        });
        assert!(app.busy.is_none()); // Still preparing
        let _ = app.update(Msg::Back);
        let _ = app.update(Msg::More(2,iced::Point::ORIGIN));
        assert_eq!(app.selection.paths.len(), 1);
        let _ = app.update(Msg::SendSelected);
        assert_eq!(app.draft, "O0002.CNC");
        assert!(app.replace);
        assert!(key(Named::Space, Code::Space, M::NONE, true).is_none());
        assert!(key(Named::Enter, Code::Enter, M::NONE, true).is_none());
        let _ = app.update(key(Named::Space, Code::Space, M::CTRL, false).unwrap());
        assert!(app.busy.is_none());
        let _ = app.update(Msg::Input("O00 02.CNC".into()));
        assert_eq!(app.draft, "O0002.CNC");
        let _ = app.update(key(Named::Space, Code::Space, M::NONE, false).unwrap());
        assert!(app.busy.is_some());
        // Dropping the task avoids polling any network job.
        app.busy = None;
        let _ = app.update(Msg::SendSelected);
        let _ = app.update(key(Named::Enter, Code::Enter, M::NONE, false).unwrap());
        assert!(app.busy.is_some());
    }
    #[test]
    fn dialog_keys_cancel_and_dismiss_without_destructive_actions() {
        use keyboard::{
            Key, Modifiers as M,
            key::{Code, Named, Physical},
        };
        for (named, code) in [
            (Named::Enter, Code::Enter),
            (Named::Space, Code::Space),
            (Named::Enter, Code::NumpadEnter),
        ] {
            let key = || {
                Studio::shortcut(
                    Key::Named(named),
                    Physical::Code(code),
                    M::NONE,
                    false,
                    iced::event::Status::Ignored,
                )
                .unwrap()
            };
            let mut app = Studio::default();
            let flag = Arc::new(AtomicBool::new(false));
            app.busy = Some((Action::Send, flag.clone(), "test".into()));
            let _ = app.update(key());
            assert!(app.cancelling && flag.load(Ordering::Relaxed));
            assert!(app.busy.is_some());
            app.busy = None;
            let id = app.lib.create(0, "test".into());
            for dialog in [
                Dialog::Result(false, "error".into(), String::new()),
                Dialog::Result(true, "ok".into(), String::new()),
                Dialog::Remove(id),
                Dialog::Reload(id),
                Dialog::Unlink,
                Dialog::ClearLog,
            ] {
                app.modal = dialog;
                let _ = app.update(key());
                assert_eq!(app.modal, Dialog::None);
                assert!(app.lib.folder(id).is_some());
            }
            assert!(
                Studio::shortcut(
                    Key::Named(named),
                    Physical::Code(code),
                    M::NONE,
                    true,
                    iced::event::Status::Ignored
                )
                .is_none()
            );
        }
    }
    #[test]
    fn folder_scope() {
        let mut app = Studio::default();
        for (id, parent) in [(1, 0), (2, 1), (3, 2), (4, 1), (5, 0)] {
            app.lib.folders.push(library::Folder {
                id,
                parent,
                files: vec![format!("O{id:04}.CNC").into()],
                ..Default::default()
            });
        }
        app.query = "no match".into();
        assert_eq!(
            app.folder_programs(2),
            [PathBuf::from("O0002.CNC"), PathBuf::from("O0003.CNC")]
        );
        assert_eq!(app.folder_programs(1).len(), 4);
    }
    #[test]
    fn preflight_and_frozen_copy() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("o0001.cnc");
        fs::write(&a, b"O0002\nM30").unwrap();
        let other = d.path().join("plc.ld2");
        let plan = prepare(vec![other.clone(), a.clone(), a.clone()], true).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.skipped, 1);
        assert_eq!(plan.files[0].mismatch.as_deref(), Some("O0002"));
        fs::write(&a, b"O0001").unwrap();
        assert_eq!(
            fs::read(plan.dir.path().join("O0001.CNC")).unwrap(),
            b"O0002\nM30"
        );
        assert!(prepare(vec![other], false).is_err());
        assert!(
            prepare(vec![a.clone(), d.path().join("sub/O0001.CNC")], true)
                .unwrap_err()
                .contains(tr("Совпадают имена на ЧПУ"))
        );
        assert!(prepare(vec![a, d.path().join("O0003.CNC")], true).is_err());
    }

    #[test]
    #[ignore = "run with python test_gui.py"]
    fn batch_loopback() {
        use iced::futures::{StreamExt, executor::block_on};
        let d = tempfile::tempdir().unwrap();
        let files: Vec<_> = ["O3010.CNC", "O3011.CNC"]
            .iter()
            .map(|name| {
                let p = d.path().join(name);
                fs::write(&p, format!("{}\nM30", &name[..5])).unwrap();
                p
            })
            .collect();
        let plan = Arc::new(prepare(files.clone(), false).unwrap());
        let run = |replace: bool, cancel: bool| {
            let mut cfg = gsk::client::Config::new(std::net::Ipv4Addr::LOCALHOST);
            cfg.port = std::env::var("GSK_BATCH_PORT").unwrap().parse().unwrap();
            cfg.local_port = 0;
            cfg.cancelled.store(cancel, Ordering::Relaxed);
            block_on(queue(plan.clone(), cfg, replace, Meter::default(), false, false).collect::<Vec<_>>())
        };
        let messages = run(false, false);
        assert!(matches!(
            messages.as_slice(),
            [Msg::Progress(_), Msg::BatchEnd(Err(_))]
        ));
        let messages = run(true, false);
        assert!(
            matches!(messages.as_slice(),[Msg::Progress(_),Msg::Verified(a,_,_),Msg::Progress(_),Msg::Verified(b,_,_),Msg::BatchEnd(Ok(_))] if a==&files[0] && b==&files[1]),
            "{messages:?}"
        );
        assert!(matches!(
            run(true, true).as_slice(),
            [Msg::BatchEnd(Err(_))]
        ));
    }
}
