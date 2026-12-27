use super::{Meta, Msg, transfer};
use iced::futures::{Stream, channel::mpsc};
use std::{fs::File, path::Path, time::Duration};

// A bounded timer keeps disk I/O off the UI thread, even with no mouse events.
pub fn ticks() -> impl Stream<Item = Msg> {
    let (mut tx, rx) = mpsc::channel(1);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            if let Err(e) = tx.try_send(Msg::Poll)
                && e.is_disconnected()
            {
                break;
            }
        }
    });
    rx
}

pub fn inspect(path: &Path, previous: Option<&Meta>, sent: Option<&String>, force: bool) -> Meta {
    let mut meta = Meta::read(path);
    let Some(hash) = sent else { return meta };
    if meta.missing {
        return meta;
    }
    // Avoid re-reading large programs until the length or high-resolution time changes.
    if !force
        && let Some(old) = previous
        && old.changed.is_some()
        && meta.modified.is_some()
        && old.modified == meta.modified
        && old.bytes == meta.bytes
    {
        meta.changed = old.changed;
        return meta;
    }
    meta.changed = File::open(path)
        .ok()
        .and_then(|mut f| transfer::hash_file(&mut f).ok())
        .map(|now| now != *hash);
    meta
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Job, Outcome};
    use std::fs;

    #[test]
    #[ignore = "run with python test_gui.py"]
    fn verified_upload_and_local_edits() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("O1245.CNC");
        let upload = || {
            let mut cfg = gsk::client::Config::new(std::net::Ipv4Addr::LOCALHOST);
            cfg.port = std::env::var("GSK_TEST_PORT").unwrap().parse().unwrap();
            let job = Job {
                config: cfg,
                remote: "/user/NCPROG/O1245.CNC".into(),
                action: Action::Send,
                local: file.clone(),
                replace: true,
            };
            let Outcome::Uploaded(_, p, hash) = job.execute().unwrap() else {
                panic!()
            };
            assert_eq!(p, file);
            hash
        };
        fs::write(&file, b"O1245\nM30").unwrap();
        assert_eq!(inspect(&file, None, None, false).changed, None);
        let hash = upload();
        let original = inspect(&file, None, Some(&hash), true);
        assert_eq!(original.changed, Some(false));
        assert_eq!(original.date.len(), 20);
        fs::write(&file, b"O1245\nM99").unwrap();
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(original.modified.unwrap() + Duration::from_secs(2))
            .unwrap();
        let modified = inspect(&file, Some(&original), Some(&hash), false);
        assert_eq!(modified.changed, Some(true));
        assert_eq!(
            inspect(&file, Some(&modified), Some(&hash), false).changed,
            Some(true)
        );
        fs::write(&file, b"O1245\nM30").unwrap();
        assert_eq!(
            inspect(&file, Some(&modified), Some(&hash), false).changed,
            Some(false)
        );
        fs::write(&file, b"O1245\nG21\nM30").unwrap();
        let changed = inspect(&file, None, Some(&hash), false);
        assert_eq!(changed.changed, Some(true));
        let next = upload();
        assert_eq!(
            inspect(&file, Some(&changed), Some(&next), true).changed,
            Some(false)
        );
    }
}
