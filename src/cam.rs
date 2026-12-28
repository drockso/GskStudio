//! File-only handoff for SolidCAM and "Open with". No network or machine commands.
use super::{Msg, Path, PathBuf, library};
use iced::futures::{Stream, channel::mpsc};
use std::{fs, io, time::Duration};

pub struct Inbox {
    _lock: fs::File,
    pub dir: PathBuf,
}

pub fn arguments(args: impl Iterator<Item = std::ffi::OsString>) -> Vec<PathBuf> {
    let paths: Vec<_> = args
        .filter(|a| !a.to_string_lossy().starts_with('-'))
        .map(PathBuf::from)
        .collect();
    if paths.len() > 1 && !paths.iter().any(|p| p.is_file()) {
        // Some postprocessors pass one path without quotes.
        let joined = PathBuf::from(
            paths
                .iter()
                .map(|p| p.as_os_str())
                .collect::<Vec<_>>()
                .join(std::ffi::OsStr::new(" ")),
        );
        if joined.is_file() {
            return vec![std::path::absolute(&joined).unwrap_or(joined)];
        }
    }
    paths
        .into_iter()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| std::path::absolute(&p).unwrap_or(p))
        .collect()
}

pub fn start(paths: &[PathBuf]) -> io::Result<Option<Inbox>> {
    route(library::save_path()?.with_file_name("editor-inbox"), paths)
}

fn route(dir: PathBuf, paths: &[PathBuf]) -> io::Result<Option<Inbox>> {
    fs::create_dir_all(&dir)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("owner.lock"))?;
    match file.try_lock() {
        Ok(()) => return Ok(Some(Inbox { _lock: file, dir })),
        Err(fs::TryLockError::WouldBlock) => (),
        Err(e) => return Err(e.into()),
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    serde_json::to_writer(tmp.as_file_mut(), paths)?;
    let name = tmp.path().with_extension("json");
    tmp.persist_noclobber(&name)?;
    // If the previous instance exits during launch, take ownership of pending requests.
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(60));
        if !name.try_exists()? {
            return Ok(None);
        }
        if file.try_lock().is_ok() {
            let _ = fs::remove_file(&name);
            return Ok(Some(Inbox { _lock: file, dir }));
        }
    }
    // A non-responsive editor should not swallow the generated file.
    fs::remove_file(name)?;
    Err(io::Error::other("Editor timeout"))
}

fn pending(dir: &Path) -> Option<Vec<PathBuf>> {
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    let mut paths = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "json")
            && let Ok(data) = fs::read(&path)
            && let Ok(files) = serde_json::from_slice::<Vec<PathBuf>>(&data)
            && fs::remove_file(path).is_ok()
        {
            paths
                .get_or_insert_with(Vec::new)
                .extend(files.into_iter().filter(|p| p.is_absolute()));
        }
    }
    paths
}

pub fn requests(dir: &PathBuf) -> impl Stream<Item = Msg> + use<> {
    let dir = dir.clone();
    let (mut tx, rx) = mpsc::channel(1);
    std::thread::spawn(move || {
        while !tx.is_closed() {
            if let Some(files) = pending(&dir)
                && iced::futures::executor::block_on(iced::futures::SinkExt::send(
                    &mut tx,
                    Msg::Incoming(files),
                ))
                .is_err()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cam_handoff() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Корпус 3 оси.tap");
        fs::write(&file, b"G00").unwrap();
        let args = arguments(file.to_str().unwrap().split(' ').map(Into::into));
        assert_eq!(args, vec![file]);
        let dir = folder.path().join("inbox");
        let primary = route(dir.clone(), &[]).unwrap().unwrap();
        let expected = args.clone();
        let sender = std::thread::spawn(move || route(dir, &args).unwrap().is_none());
        let mut got = Vec::new();
        for _ in 0..100 {
            got = pending(&primary.dir).unwrap_or_default();
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10))
        }
        assert!(sender.join().unwrap());
        assert_eq!(got, expected);
        assert!(pending(&primary.dir).is_none());
    }
}
