//! Exercise the real Windows entry point without opening a GUI or touching user settings.
#[test]
fn solidcam_command_line() {
    use std::{fs, path::PathBuf, process::Command, time::Duration};
    let temp = tempfile::tempdir().unwrap();
    let inbox = temp.path().join("GSK Studio/editor-inbox");
    fs::create_dir_all(&inbox).unwrap();
    let lock = fs::File::create(inbox.join("owner.lock")).unwrap();
    lock.try_lock().unwrap();
    let paths = [
        temp.path().join("Тест 01.tap"),
        temp.path().join("Новая деталь.CNC"),
    ];
    for path in &paths {
        fs::write(path, b"O0123\r\nG0X1\r\nM30\r\n").unwrap()
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_gsk-studio"))
        .env("LOCALAPPDATA", temp.path())
        .args(&paths)
        .spawn()
        .unwrap();
    let mut opened = None;
    for _ in 0..200 {
        if let Some(f) = fs::read_dir(&inbox)
            .unwrap()
            .flatten()
            .map(|f| f.path())
            .find(|p| p.extension().is_some_and(|e| e == "json"))
        {
            opened = Some(serde_json::from_slice::<Vec<PathBuf>>(&fs::read(&f).unwrap()).unwrap());
            fs::remove_file(f).unwrap();
            break;
        }
        std::thread::sleep(Duration::from_millis(10))
    }
    for _ in 0..100 {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if child.try_wait().unwrap().is_none() {
        let _ = child.kill();
    }
    assert!(child.wait().unwrap().success());
    assert_eq!(opened.as_deref(), Some(paths.as_slice()));
}
