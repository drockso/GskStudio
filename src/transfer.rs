use crate::{
    i18n::tr,
    progress::{Meter, Phase},
};
use gsk::{
    Error, Result,
    client::{Client, Config},
};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    List,
    Delete,
    Stat,
    Send,
    Receive,
    Compare,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Catalog(crate::machine::Catalog),
    Info(String),
    Saved(PathBuf, u32),
    Uploaded(String, PathBuf, String),
}

pub struct Job {
    pub config: Config,
    pub remote: String,
    pub action: Action,
    pub local: PathBuf,
    pub replace: bool,
}

// Network file transfer codes from GSKComm-M 2.6.0.2274. Gaps are intentional.
fn description(code: u16) -> &'static str {
    tr(match code {
        0x800B => "ЧПУ не удалось удалить файл.",
        0xFFFF => "Неизвестная ошибка обмена с ЧПУ.",
        0x8001 => "ЧПУ не распознало команду.",
        0x8002 => "Длина данных не соответствует ожидаемой.",
        0x8003 => "ЧПУ не поддерживает запрошенный режим открытия файла.",
        0x8004 => "Неверный путь к файлу на ЧПУ.",
        0x8005 => "ЧПУ не удалось открыть или создать файл.",
        0x8006 => "На ЧПУ исчерпан лимит одновременно открытых файлов.",
        0x8007 => "ЧПУ не распознало идентификатор открытого файла.",
        0x800A => "Не удалось закрыть файл или каталог на ЧПУ.",
        0x800C => "Путь не указывает на каталог.",
        0x800D => "Вместо файла указан каталог.",
        0x800E => "Чтение запрещено. Возможно, файл открыт только для записи.",
        0x800F => "Запись запрещена. Возможно, файл открыт только для чтения.",
        0x8010 => "Не удалось создать каталог на ЧПУ.",
        0x8011 => "Достигнут конец файла.",
        0x8012 => "Раздел памяти ЧПУ не подключён. Путь недоступен.",
        0x8014 => "Не удалось получить имя раздела памяти ЧПУ.",
        0x8016 => "Не удалось прочитать свойства файла. Проверьте путь и наличие файла на ЧПУ.",
        0x8017 => "Недостаточно прав для операции с файлом на ЧПУ.",
        0x8018 => {
            "ЧПУ использует этот файл. Проверьте, не выбрана ли эта программа на станке. Повторите, когда файл освободится."
        }
        0x8019 => "Не удалось отформатировать раздел памяти ЧПУ.",
        0x8100 => "Превышено время ожидания операции.",
        0x8101 => "Буфер отправки заполнен.",
        0x8102 => "Не удалось отправить данные.",
        0x8103 => "Не удалось получить данные.",
        0x8104 => "Не удалось открыть файл на компьютере.",
        0x8108 => "Неверный параметр команды.",
        0x8109 => "Файл пропущен.",
        0x801A => {
            "ЧПУ запрещает передачу файла в текущем режиме или состоянии. Повторите после завершения обработки."
        }
        0x801B => "Достигнут предел количества файлов на ЧПУ.",
        0x801C => "На ЧПУ недостаточно свободной памяти.",
        0x801D => "Имя файла не соответствует формату ЧПУ.",
        0x801E => "Достигнут предел одновременных подключений к ЧПУ.",
        0x8008 | 0x8009 | 0x8105 | 0x8106 => "Ошибка чтения или записи файла.",
        0x8107 => "Пользователь остановил передачу.",
        _ => "Неизвестный код ответа ЧПУ. Сохраните код и номер операции для диагностики.",
    })
}

pub fn read_error(path: &str, e: Error) -> String {
    if matches!(e, Error::Remote { code: 0x801A, .. })
        && (path == "/user/NCDATA" || path.starts_with("/user/NCDATA/"))
    {
        format!(
            "{}\n{}",
            error(e),
            tr("Для скачивания NCDATA выберите на станке режим EDIT и повторите попытку.")
        )
    } else {
        error(e)
    }
}

pub fn error(e: Error) -> String {
    match e {
        Error::Remote { operation, code } => format!(
            "{}\nGSK 0x{code:04X} · {} 0x{operation:02X}",
            description(code),
            tr("Код операции")
        ),
        Error::Cancelled => tr("Операция отменена").into(),
        Error::Timeout { .. } => {
            tr("Станок не ответил вовремя. Проверьте адрес, порт и подключение к сети.").into()
        }
        Error::Verification(_) => {
            tr("Содержимое файлов различается. Контрольные суммы SHA-256 не совпали.").into()
        }
        _ => e.to_string(),
    }
}

fn upload_error(e: Error) -> Error {
    match e {
        // Explicit rejections of stat/open arrive before the first write.
        Error::Remote {
            operation: 0x06 | 0x01,
            ..
        } => e,
        Error::Invalid(_) => {
            Error::Invalid(tr("Файл уже существует. Для замены включите перезапись.").into())
        }
        _ => Error::Invalid(crate::i18n::render(
            "Запись не подтверждена. На ЧПУ возможен неполный файл. {e}",
            &[&error(e)],
        )),
    }
}

const PARK: &[u8] = b"%\r\nO8999\r\nM30\r\n%\r\n";
fn ensure_temporary(client: &mut Client) -> Result<()> {
    let path = "/user/NCPROG/O8999.CNC";
    match client.stat(path) {
        Ok(info) if info.size != PARK.len() as u32 => {
            return Err(Error::Invalid(
                tr("O8999.CNC занят другой программой. Файл сохранён без изменений.").into(),
            ));
        }
        Ok(_) => (),
        Err(e) if e.is_not_found() => client.send(path, &mut &PARK[..], PARK.len() as u32, true)?,
        Err(e) => return Err(e),
    }
    let mut actual = Vec::new();
    if client.stat(path)?.size != PARK.len() as u32
        || client.receive(path, &mut actual)? != PARK.len() as u32
        || actual != PARK
    {
        return Err(Error::Invalid(
            tr("O8999.CNC занят другой программой. Файл сохранён без изменений.").into(),
        ));
    }
    Ok(())
}

impl Job {
    #[cfg(test)]
    pub fn execute_checked(self, expected: Option<&str>, meter: &mut Meter) -> Result<Outcome> {
        self.execute_with_reload(expected, meter, false)
    }
    pub fn execute_with_reload(
        self,
        expected: Option<&str>,
        meter: &mut Meter,
        reload: bool,
    ) -> Result<Outcome> {
        self.execute_guarded(expected, meter, reload, None)
    }
    pub fn execute_guarded(
        self,
        expected: Option<&str>,
        meter: &mut Meter,
        reload: bool,
        baseline: Option<&str>,
    ) -> Result<Outcome> {
        let Self {
            config,
            remote,
            action,
            local,
            replace,
        } = self;
        let ip = config.address;
        let cancel = config.cancelled.clone();
        let _turn=crate::device::enter(ip);
        if cancel.load(std::sync::atomic::Ordering::SeqCst){return Err(Error::Cancelled)}
        let mut client = Client::connect(config)?;
        match action {
            Action::Delete => Err(Error::Invalid("Missing deletion plan".into())),
            Action::List => crate::machine::catalog(&mut client).map(Outcome::Catalog),
            Action::Stat => Ok(Outcome::Info(crate::i18n::render(
                "{remote}   •   {} байт",
                &[&remote, &client.stat(&remote)?.size],
            ))),
            Action::Receive => {
                let mut tmp = NamedTempFile::new_in(local.parent().unwrap_or(Path::new(".")))?;
                let expected_size = client.stat(&remote)?.size;
                meter.state.total = expected_size as u64;
                meter.begin(Phase::Download, expected_size);
                let size = client.receive(&remote, &mut meter.wrap(tmp.as_file_mut()))?;
                tmp.as_file().sync_all()?;
                let saved = if replace {
                    tmp.persist(&local)
                } else {
                    tmp.persist_noclobber(&local)
                };
                saved.map_err(|e| Error::Io(e.error))?;
                Ok(Outcome::Saved(local, size))
            }
            Action::Send | Action::Compare => {
                let (mut staged, size, hash) = snapshot(&local, expected)?;
                if meter.state.total == 0 && action == Action::Send {
                    meter.state.total = 2 * u64::from(size)
                }
                if action == Action::Send {
                    let check_version = |client: &mut Client| -> Result<()> {
                        if let Some(hash) = baseline {
                            let mut current = NamedTempFile::new()?;
                            client.receive(&remote, current.as_file_mut())?;
                            if hash_file(current.as_file_mut())? != hash {
                                return Err(Error::Invalid(tr("УП изменилась на станке. Сохраните локальную копию и откройте УП заново.").into()));
                            }
                        }
                        Ok(())
                    };
                    check_version(&mut client)?;
                    meter.begin(Phase::Upload, size);
                    let first = client.send(
                        &remote,
                        &mut meter.wrap(staged.as_file_mut()),
                        size,
                        !replace,
                    );
                    let switched = match first {
                        Ok(()) => None,
                        Err(Error::Remote {
                            operation: 0x01 | 0x06,
                            code: 0x8018,
                        }) if reload
                            && !remote.eq_ignore_ascii_case("/user/NCPROG/O8999.CNC")
                            && !remote.eq_ignore_ascii_case("/user/NCPROG/O0000.CNC")
                            && replace
                            && remote
                                .strip_prefix("/user/NCPROG/")
                                .is_some_and(crate::library::valid_name) =>
                        {
                            let name = remote.rsplit('/').next().unwrap();
                            staged.as_file_mut().rewind()?;
                            let temp = "O8999.CNC";
                            let session = crate::gskrm::program_selection::Switched::begin(
                                ip,
                                name,
                                temp,
                                &cancel,
                                || {
                                    ensure_temporary(&mut client)
                                        .map_err(|e| io::Error::other(error(e)))
                                },
                            )
                            .map_err(|why| {
                                Error::Invalid(format!(
                                    "{name} · {}\n{}\nGSK 0x8018 · {why}",
                                    tr("Запись не началась."),
                                    tr("Проверьте выбор УП на стойке. В STOP выберите другую УП и повторите отправку.")
                                ))
                            })?;
                            Some(session)
                        }
                        Err(e) => return Err(upload_error(e)),
                    };
                    let mut write_and_verify = || -> Result<()> {
                        if switched.is_some() {
                            check_version(&mut client)?;
                            client
                                .send(&remote, &mut meter.wrap(staged.as_file_mut()), size, false)
                                .map_err(upload_error)?;
                        }
                        meter.uploaded();
                        verify(&mut client, &remote, &hash, meter, size).map_err(|e| {
                            let message = read_error(&remote, e);
                            Error::Invalid(crate::i18n::render(
                                "Файл записан, проверка не пройдена. {e}",
                                &[&message],
                            ))
                        })?;
                        Ok(())
                    };
                    write_and_verify().map_err(|e| {
                        if let Some(session) = &switched {
                            Error::Invalid(
                                format!(
                                    "{} · {}\n{}",
                                    tr("Временная УП"),
                                    session.temporary,
                                    error(e)
                                ) + "\n"
                                    + tr("Проверьте файл и выбор УП на ЧПУ."),
                            )
                        } else {
                            e
                        }
                    })?;
                    let mut detail = crate::i18n::render(
                        "{remote}   •   {size} байт отправлено. SHA-256 совпадает.",
                        &[&remote, &size],
                    );
                    if let Some(session) = switched {
                        detail.push_str(&format!(
                            " {} · {} → {remote}.",
                            tr("Временная УП"),
                            session.temporary
                        ));
                        session.restore(&cancel).map_err(|e| {
                            Error::Invalid(format!(
                                "{detail}\n{} · {e}",
                                tr("Повторный выбор УП не подтверждён. Проверьте ЧПУ.")
                            ))
                        })?;
                        detail.push_str(&format!(" {}", tr("УП выбрана заново.")));
                    }
                    Ok(Outcome::Uploaded(detail, local, hash))
                } else {
                    let remote_size = client.stat(&remote)?.size;
                    meter.state.total = remote_size as u64;
                    verify(&mut client, &remote, &hash, meter, remote_size)?;
                    Ok(Outcome::Info(crate::i18n::render(
                        "{remote}   •   {size} байт. SHA-256 совпадает.",
                        &[&remote, &size],
                    )))
                }
            }
        }
    }
}

// Snapshot and readback follow GskRust's CLI (src/main.rs).
pub(crate) fn snapshot(
    path: &Path,
    expected: Option<&str>,
) -> Result<(NamedTempFile, u32, String)> {
    let mut source = File::open(path).map_err(|e| {
        Error::Invalid(crate::i18n::render(
            "Не удалось прочитать файл. {e}",
            &[&format!("{}: {e}", path.display())],
        ))
    })?;
    let metadata = source.metadata()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > u32::MAX as u64 {
        return Err(Error::Invalid(
            tr("Нужен файл размером от 1 байта до 4 ГБ минус 1 байт").into(),
        ));
    }
    let mut staged = NamedTempFile::new()?;
    let copied = io::copy(&mut source, staged.as_file_mut())?;
    if copied != metadata.len() {
        return Err(Error::Invalid(
            tr("Размер файла изменился во время чтения").into(),
        ));
    }
    let hash = hash_file(staged.as_file_mut())?;
    if expected.is_some_and(|s| s != hash) {
        return Err(Error::Invalid(
            tr("Файл изменился. Передача остановлена.").into(),
        ));
    }
    staged.as_file_mut().rewind()?;
    Ok((staged, copied as u32, hash))
}

pub(crate) fn hash_file(file: &mut File) -> Result<String> {
    file.seek(SeekFrom::Start(0))?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn verify(
    client: &mut Client,
    remote: &str,
    expected: &str,
    meter: &mut Meter,
    size: u32,
) -> Result<()> {
    meter.begin(Phase::Verify, size);
    let mut received = NamedTempFile::new()?;
    client.receive(remote, &mut meter.wrap(received.as_file_mut()))?;
    let actual = hash_file(received.as_file_mut())?;
    if actual != expected {
        return Err(Error::Verification(format!(
            "{remote}: expected {expected}, received {actual}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run with python -B tests/reload_smoke.py"]
    fn reload_loopback() {
        let Ok(port) = std::env::var("GSK_RELOAD_PORT") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("O1006.CNC");
        std::fs::write(&local, b"O1006\nM30").unwrap();
        let mut config = Config::new(std::net::Ipv4Addr::LOCALHOST);
        config.port = port.parse().unwrap();
        let result = Job {
            config,
            remote: "/user/NCPROG/O1006.CNC".into(),
            action: Action::Send,
            local,
            replace: true,
        }
        .execute_guarded(
            None,
            &mut Meter::default(),
            true,
            if std::env::var("GSK_EDITOR_RELOAD").as_deref() == Ok("1") {
                Some("0682c5f2076f099c34cfdd15a9e063849ed437a49677e6fcc5b4198c76575be5")
            } else {
                None
            },
        );
        if std::env::var("GSK_COLLISION").unwrap() == "1" {
            assert!(error(result.unwrap_err()).contains("O8999.CNC"));
        } else if std::env::var("GSK_CORRUPT").unwrap() == "1" {
            assert!(error(result.unwrap_err()).contains("SHA-256"));
        } else {
            assert!(matches!(result.unwrap(), Outcome::Uploaded(..)));
        }
    }

    #[test]
    fn network_error_table() {
        let mut codes = std::collections::HashSet::new();
        for row in include_str!("../GSK-ERRORS.md")
            .lines()
            .filter(|s| s.starts_with("| 0x"))
        {
            let mut cells = row.split('|').map(str::trim).skip(1);
            let code = u16::from_str_radix(&cells.next().unwrap()[2..], 16).unwrap();
            assert!(codes.insert(code));
            cells.next();
            assert_eq!(description(code), tr(cells.next().unwrap()));
            let text = error(Error::Remote { operation: 6, code });
            assert!(text.contains(&format!("0x{code:04X}")) && text.contains("0x06"));
        }
        assert_eq!(codes.len(), 39);
        assert!(
            error(Error::Remote {
                operation: 3,
                code: 0x8013
            })
            .contains("0x8013")
        );
        assert_ne!(description(0x8013), description(0x8018));
        for operation in [1, 6, 3, 4] {
            let msg = error(upload_error(Error::Remote {
                operation,
                code: 0x8018,
            }));
            assert_eq!(msg.contains("неполный файл"), matches!(operation, 3 | 4));
            assert!(msg.contains("0x8018"));
        }
    }
    #[test]
    #[ignore = "run with python test_gui.py"]
    fn in_use_open_rejection() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("O1006.CNC");
        std::fs::write(&local, b"O1006\nM30").unwrap();
        let mut config = Config::new(std::net::Ipv4Addr::LOCALHOST);
        config.port = std::env::var("GSK_BUSY_PORT").unwrap().parse().unwrap();
        config.local_port = 0;
        let err = Job {
            config,
            remote: "/user/NCPROG/O1006.CNC".into(),
            action: Action::Send,
            local,
            replace: true,
        }
        .execute_checked(None, &mut Meter::default())
        .unwrap_err();
        let msg = error(err);
        assert!(
            msg.contains("0x8018") && msg.contains("0x01") && msg.contains("использует этот файл"),
            "{msg}"
        );
        assert!(!msg.contains("неполный файл"));
    }
}
