use super::*;
use gsk::client::{Client, DirEntry};

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub net: [String; 3],
    pub dir: MachineDir,
    pub files: Vec<(String, u64)>,
}

impl Studio {
    pub(crate) fn deletion_plan(&self) -> Option<Plan> {
        if self.page != Page::Machine || self.editor.active || self.remote.is_none() {
            return None;
        }
        let files: Vec<_> = self
            .items
            .iter()
            .filter(|f| self.selection.paths.contains(&f.path))
            .map(|f| Some((f.name.clone(), f.meta.as_ref()?.bytes)))
            .collect::<Option<_>>()?;
        if files.is_empty() || files.len() != self.selection.paths.len() {
            return None;
        }
        Some(Plan {
            net: self.lib.net.clone(),
            dir: self.machine_dir,
            files,
        })
    }
    pub fn ask_delete(&mut self, index: Option<usize>) -> Task<Msg> {
        if let Some(i) = index {
            let Some(item) = self.items.get(i) else {
                return Task::none();
            };
            if !self.selection.paths.contains(&item.path) {
                let _ = self.pick(i);
            }
        }
        let Some(plan) = self.deletion_plan() else {
            return Task::none();
        };
        self.modal(Dialog::DeleteRemote(plan))
    }
    pub fn delete_confirmed(&mut self) -> Task<Msg> {
        let Dialog::DeleteRemote(plan) = &self.modal else {
            return Task::none();
        };
        if self.deletion_plan().as_ref() != Some(plan)
            || (plan.dir != MachineDir::Programs && !self.confirm_data)
        {
            return Task::none();
        }
        let plan = plan.clone();
        if let Err(e) = self.lib.model.check_network() {
            return self.fail(tr("Контроллер ЧПУ"), e);
        }
        let cfg = match config(&plan.net) {
            Ok(c) => c,
            Err(e) => return self.fail(tr("Проверьте настройки связи"), e),
        };
        self.busy = Some((
            Action::Delete,
            cfg.cancelled.clone(),
            format!("{} · {}", tr("Удалить со станка"), plan.files.len()),
        ));
        self.modal = Dialog::None;
        self.cancelling = false;
        progress::worker(move || {
            let _turn=crate::device::enter(cfg.address);
            let mut client = match Client::connect(cfg) {
                Ok(c) => c,
                Err(e) => return Msg::DeleteDone(None, Err(transfer::error(e))),
            };
            let result = client
                .list(plan.dir.path())
                .map_err(transfer::error)
                .and_then(|current| plan.execute(&current, |path| client.delete_file(path)));
            let catalog = machine::catalog(&mut client).ok();
            let result = result.and_then(|detail| {
                let Some(Ok(entries)) = catalog.as_ref().and_then(|c| c.get(&plan.dir)) else {
                    return Err(format!(
                        "{detail}\n{}",
                        tr("Обновите каталог и проверьте результат.")
                    ));
                };
                if entries
                    .iter()
                    .any(|e| plan.files.iter().any(|(n, _)| n == &e.name))
                {
                    return Err(tr("Обновите каталог и проверьте результат.").into());
                }
                Ok(Outcome::Info(detail))
            });
            Msg::DeleteDone(catalog, result)
        })
    }
}

impl Plan {
    pub(crate) fn execute(
        &self,
        current: &[DirEntry],
        mut delete: impl FnMut(&str) -> gsk::Result<()>,
    ) -> Result<String, String> {
        let mut seen = HashSet::new();
        let mut paths = Vec::new();
        for (name, size) in &self.files {
            let changed = || {
                format!(
                    "{name} · {}",
                    tr("Каталог изменился. Обновите список и повторите выбор.")
                )
            };
            let path = self.dir.read_path(name).ok_or_else(changed)?;
            if !seen.insert(name.to_ascii_lowercase())
                || !current
                    .iter()
                    .any(|e| !e.is_directory() && e.name == *name && u64::from(e.size) == *size)
            {
                return Err(changed());
            }
            paths.push(path);
        }
        let mut done = Vec::new();
        for path in &paths {
            if let Err(e) = delete(path) {
                return Err(format!(
                    "{path}\n{}\n{}\n{} · {} / {}\n{}",
                    transfer::error(e),
                    tr("Обновите каталог и проверьте результат."),
                    tr("Удаление подтверждено"),
                    done.len(),
                    paths.len(),
                    done.join("\n")
                ));
            }
            done.push(path.as_str());
        }
        Ok(format!(
            "{} · {}\n{}",
            tr("Удаление подтверждено"),
            done.len(),
            done.join("\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entries() -> Vec<DirEntry> {
        (1..=4)
            .map(|i| DirEntry {
                name: format!("O{i:04}.CNC"),
                size: i,
                mode: 0x100600,
            })
            .collect()
    }
    #[test]
    fn remote_selection_and_confirmation() {
        let mut app = Studio {
            remote: Some(
                [(MachineDir::Programs, Ok(entries()))]
                    .into_iter()
                    .collect(),
            ),
            ..Studio::default()
        };
        let _ = app.navigate(Page::Machine);
        let _ = app.update(Msg::Extend(2, true, false));
        assert_eq!(app.selection.paths.len(), 2);
        let _ = app.update(Msg::Extend(3, true, true));
        assert_eq!(app.selection.paths.len(), 3);
        let _ = app.update(Msg::SelectAll);
        let _ = app.update(Msg::AskDelete(None));
        let Dialog::DeleteRemote(p) = &app.modal else {
            panic!()
        };
        assert_eq!(p.files.len(), 4);
        let _ = app.update(Msg::DialogKey {
            uncaptured_enter: true,
        });
        assert!(app.busy.is_none() && app.modal == Dialog::None);
        let _ = app.update(Msg::MachineDir(MachineDir::System));
        assert!(app.selection.paths.is_empty());
    }
    #[test]
    fn system_delete_requires_extra_confirmation() {
        let mut files = entries();
        files.truncate(1);
        files[0].name = "PARAM.PAR".into();
        let mut app = Studio {
            remote: Some([(MachineDir::System, Ok(files))].into_iter().collect()),
            machine_dir: MachineDir::System,
            ..Studio::default()
        };
        let _ = app.navigate(Page::Machine);
        let _ = app.update(Msg::AskDelete(Some(0)));
        assert!(matches!(app.modal, Dialog::DeleteRemote(_)));
        let _ = app.update(Msg::DeleteConfirmed);
        assert!(app.busy.is_none());
        let _ = app.update(Msg::Back);
        assert_eq!(app.modal, Dialog::None);
    }
    #[test]
    fn preflight_and_stop_on_error() {
        let current = entries();
        let p = Plan {
            dir: MachineDir::Programs,
            net: Default::default(),
            files: current
                .iter()
                .map(|e| (e.name.clone(), u64::from(e.size)))
                .collect(),
        };
        assert!(p.execute(&current[..3], |_| panic!()).is_err());
        let mut requests = vec![];
        let res = p.execute(&current, |path| {
            requests.push(path.to_owned());
            if requests.len() == 2 {
                Err(gsk::Error::Remote {
                    operation: 5,
                    code: 0x8018,
                })
            } else {
                Ok(())
            }
        });
        assert_eq!(
            requests,
            ["/user/NCPROG/O0001.CNC", "/user/NCPROG/O0002.CNC"]
        );
        assert!(res.unwrap_err().contains("1 / 4"));
    }
    #[test]
    fn delete_loopback() {
        use std::net::{Ipv4Addr, UdpSocket};
        let sock = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        sock.set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let mut cfg = gsk::client::Config::new(Ipv4Addr::LOCALHOST);
        cfg.port = sock.local_addr().unwrap().port();
        cfg.timeout = std::time::Duration::from_millis(500);
        let worker = std::thread::spawn(move || {
            for op in [0x3f, 5, 5] {
                let mut b = [0; 512];
                let (n, peer) = sock.recv_from(&mut b).unwrap();
                assert_eq!(b[8], op);
                b.swap(1, 3);
                b[8] |= 0x80;
                if op == 5 {
                    assert_eq!(&b[9..n], b"\x17\x00/user/NCPROG/O0001.CNC\0");
                    if b[5] % 2 == 0 {
                        b[8] |= 0x40;
                        b[9] = 0x18;
                        b[10] = 0x80;
                    }
                }
                sock.send_to(&b[..11], peer).unwrap();
            }
        });
        let mut c = Client::connect(cfg).unwrap();
        let results = [
            c.delete_file("/user/NCPROG/O0001.CNC"),
            c.delete_file("/user/NCPROG/O0001.CNC"),
        ];
        worker.join().unwrap();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(results.iter().any(|r| matches!(
            r,
            Err(gsk::Error::Remote {
                operation: 5,
                code: 0x8018
            })
        )));
    }
}
