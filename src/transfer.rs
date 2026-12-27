use crate::i18n::tr;
use gsk::{
    Error, Result,
    client::{Client, Config, DirEntry},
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
    Stat,
    Send,
    Receive,
    Compare,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Catalog(Vec<DirEntry>),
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

impl Job {
    pub fn execute(self) -> Result<Outcome> {
        let Self {
            config,
            remote,
            action,
            local,
            replace,
        } = self;
        let mut client = Client::connect(config)?;
        match action {
            Action::List => {
                let mut entries = client.list(&remote)?;
                entries.retain(|e| !e.is_directory());
                entries.sort_by(|a, b| a.name.cmp(&b.name));
                Ok(Outcome::Catalog(entries))
            }
            Action::Stat => Ok(Outcome::Info(crate::i18n::render(
                "{remote}   •   {} байт",
                &[&remote, &client.stat(&remote)?.size],
            ))),
            Action::Receive => {
                let mut tmp = NamedTempFile::new_in(local.parent().unwrap_or(Path::new(".")))?;
                let size = client.receive(&remote, tmp.as_file_mut())?;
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
                let (mut staged, size, hash) = snapshot(&local)?;
                if action == Action::Send {
                    client
                        .send(&remote, staged.as_file_mut(), size, !replace)
                        .map_err(|e| match e {
                            Error::Invalid(_) => Error::Invalid(
                                tr("Файл уже существует. Для замены включите перезапись.").into(),
                            ),
                            _ => Error::Invalid(crate::i18n::render(
                                "Запись не подтверждена. На ЧПУ возможен неполный файл. {e}",
                                &[&e],
                            )),
                        })?;
                    verify(&mut client, &remote, &hash).map_err(|e| {
                        Error::Invalid(crate::i18n::render(
                            "Файл записан, проверка не пройдена. {e}",
                            &[&e],
                        ))
                    })?;
                    Ok(Outcome::Uploaded(
                        crate::i18n::render(
                            "{remote}   •   {size} байт отправлено. SHA-256 совпадает.",
                            &[&remote, &size],
                        ),
                        local,
                        hash,
                    ))
                } else {
                    verify(&mut client, &remote, &hash)?;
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
fn snapshot(path: &Path) -> Result<(NamedTempFile, u32, String)> {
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

fn verify(client: &mut Client, remote: &str, expected: &str) -> Result<()> {
    let mut received = NamedTempFile::new()?;
    client.receive(remote, received.as_file_mut())?;
    let actual = hash_file(received.as_file_mut())?;
    if actual != expected {
        return Err(Error::Verification(format!(
            "{remote}: expected {expected}, received {actual}"
        )));
    }
    Ok(())
}
