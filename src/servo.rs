//! Read-only 980MDi equipment and CNC-side axis settings.
//! The Modbus addresses below are zero-based. Drive-internal numbers belong
//! to separate per-drive backups, never to the CNC P-number namespace.
use super::*;
use gsk::client::{Client, Config};
use gskrm::data::{self, Kind, Scalar, Target};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    net::Ipv4Addr,
};

#[derive(Clone, Debug, Serialize)]
pub struct Drive {
    pub slot: String,
    pub axis: Option<char>,
    pub drive: Option<String>,
    pub motor: Option<String>,
    pub load: Option<f32>,
    pub backlash: Option<f32>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Axis {
    pub index: u8,
    pub name: char,
    pub parameters: BTreeMap<u16, i32>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub at: String,
    pub drives: Vec<Drive>,
    pub axes: Vec<Axis>,
    pub warnings: Vec<String>,
}

fn real(bytes: &[u8], i: usize) -> Option<f32> {
    let b = bytes.get(i * 4..i * 4 + 4)?;
    let v = f32::from_be_bytes([b[2], b[3], b[0], b[1]]);
    (v.is_finite() && v.abs() < 1e30).then_some(v)
}
fn identity(b: &[u8]) -> (Option<String>, Option<String>) {
    let Ok(s) = std::str::from_utf8(b.split(|&v| v == 0).next().unwrap_or_default()) else {
        return (None, None);
    };
    let item = |v: &str| (!v.trim().is_empty()).then(|| v.trim().to_owned());
    // Our MDi returns a leading space and just the motor in some slots.
    match s.split_once(',') {
        Some((d, m)) => (item(d), item(m)),
        None if s.starts_with(' ') => (None, item(s)),
        None => (item(s), None),
    }
}
fn modbus(
    s: &mut (impl Read + Write),
    stop: &impl Fn() -> bool,
    warnings: &mut Vec<String>,
) -> io::Result<Vec<Drive>> {
    let mut tid = 0;
    let mut read = |addr, count| {
        if stop() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        tid += 1;
        macros::registers(s, tid, addr, count)
    };
    gskrm::model_name(&read(63000, 9)?)?;
    let count = read(63013, 1)?;
    let n = usize::from(u16::from_be_bytes([count[0], count[1]]));
    if n > 6 {
        return Err(io::Error::other("980MDi · 63014"));
    }
    let mut optional = |addr, count| match read(addr, count) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.to_string().contains("Modbus FC03 · 0x") => {
            warnings.push(format!("{} · {e}", addr + 1));
            Ok(vec![])
        }
        Err(e) => Err(e),
    };
    let names = optional(63014, 4)?;
    let load = if n > 0 {
        optional(62600, (n * 2) as u8)?
    } else {
        vec![]
    };
    let backlash = if n > 0 {
        optional(62700, (n * 2) as u8)?
    } else {
        vec![]
    };
    let spindle = optional(62650, 2)?;
    let mut drives = vec![];
    for pair in 0..4 {
        let sp = pair == 3;
        let block = optional(if sp { 63500 } else { 63100 + pair * 40 }, 40)?;
        for j in 0..2 {
            let i = if sp { j } else { pair as usize * 2 + j };
            let (drive, motor) = identity(block.get(j * 40..j * 40 + 40).unwrap_or_default());
            if (sp || i >= n)
                && drive.is_none()
                && motor.is_none()
                && !(sp && i == 0 && !spindle.is_empty())
            {
                continue;
            }
            let axis = if !sp && i < n {
                names
                    .get(i)
                    .copied()
                    .filter(u8::is_ascii_alphabetic)
                    .map(char::from)
            } else {
                None
            };
            drives.push(Drive {
                slot: format!("{}{}", if sp { "S" } else { "#" }, i + 1),
                axis,
                drive,
                motor,
                load: if sp {
                    real(&spindle, i)
                } else {
                    real(&load, i)
                },
                backlash: if sp { None } else { real(&backlash, i) },
            });
        }
    }
    Ok(drives)
}
pub fn axis_numbers() -> impl Iterator<Item = u16> {
    nc::mdi_notes().filter_map(|note| {
        let n = note.number.parse().ok()?;
        matches!(changes::mdi_spec(n), Some((_, changes::Scope::Axis))).then_some(n)
    })
}
pub fn guide() -> impl Iterator<Item = (u16, &'static str)> {
    let lang = crate::i18n::Language::active() as usize;
    include_str!("gr-l.tsv").lines().map(move |line| {
        let mut f = line.split('\t');
        (f.next().unwrap().parse().unwrap(), f.nth(lang).unwrap())
    })
}
fn axis_settings(ip: Ipv4Addr, stop: &impl Fn() -> bool) -> Result<Vec<Axis>, String> {
    let mut reader = gskrm::Reader::connect(ip).map_err(|e| e.to_string())?;
    let mut get = |target| {
        if stop() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        data::read(&mut reader, target)
    };
    let names = changes::axis_names(Model::Mdi, &mut get)?;
    let mut axes = vec![];
    for (slot, name) in names.into_iter().enumerate() {
        let Some(name) = name else { continue };
        let index = slot as u8;
        let mut parameters = BTreeMap::new();
        for number in axis_numbers() {
            if number == 1020 {
                parameters.insert(number, name as i32);
                continue;
            }
            match get(Target {
                kind: Kind::SetParamValue,
                axis: Some(index),
                index: number,
                bit: None,
            }) {
                Ok(Scalar::Integer(v)) => {
                    parameters.insert(number, v);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
                    ) =>
                {
                    ()
                }
                Err(e) => return Err(e.to_string()),
                _ => (),
            }
        }
        axes.push(Axis {
            index,
            name,
            parameters,
        });
    }
    Ok(axes)
}
pub fn read(ip: Ipv4Addr, model: Model, stop: impl Fn() -> bool) -> Result<Snapshot, String> {
    if model != Model::Mdi {
        return Err("980MDi / 980MDi-H".into());
    }
    let _turn = device::enter(ip);
    let mut warnings = vec![];
    let check = || {
        if stop() {
            Err(tr("Операция отменена").to_owned())
        } else {
            Ok(())
        }
    };
    check()?;
    let drives = macros::modbus_connection(ip)
        .and_then(|mut s| modbus(&mut s, &stop, &mut warnings))
        .unwrap_or_else(|e| {
            warnings.push(format!("Modbus TCP · {e}"));
            vec![]
        });
    check()?;
    let axes = axis_settings(ip, &stop).unwrap_or_else(|e| {
        warnings.push(format!("GSKRM · {e}"));
        vec![]
    });
    check()?;
    if drives.is_empty() && axes.is_empty() {
        return Err(warnings.join("\n"));
    }
    Ok(Snapshot {
        at: library::now(),
        drives,
        axes,
        warnings,
    })
}

const DIR_SERVO: &str = "/user/SERVO";
#[derive(Clone, Debug, Serialize)]
pub struct Backup {
    pub path: String,
    pub bytes: u32,
}
pub fn backups(cfg: Config) -> Result<Vec<Backup>, String> {
    let _turn = device::enter(cfg.address);
    let mut client = Client::connect(cfg).map_err(transfer::error)?;
    let files = match client.list(DIR_SERVO) {
        Err(gsk::Error::Remote {
            code: 0x8005 | 0x8016,
            ..
        }) => return Err(tr("Каталог /user/SERVO отсутствует или недоступен.").into()),
        other => other.map_err(transfer::error)?,
    };
    Ok(files
        .into_iter()
        .filter_map(|f| {
            let path = format!("{DIR_SERVO}/{}", f.name);
            (!f.is_directory()
                && f.name.to_ascii_lowercase().ends_with(".spr")
                && !f.name.contains('/')
                && wire::validate_path(&path).is_ok())
            .then_some(Backup {
                path,
                bytes: f.size,
            })
        })
        .collect())
}
fn download(cfg: Config, file: Backup, path: PathBuf) -> Result<(), String> {
    let _turn = device::enter(cfg.address);
    let mut client = Client::connect(cfg).map_err(transfer::error)?;
    let mut tmp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("SPR")?).map_err(|e| e.to_string())?;
    client
        .receive(&file.path, &mut tmp)
        .map_err(transfer::error)?;
    tmp.persist_noclobber(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Default, Debug, Clone)]
pub struct Table {
    pub name: String,
    pub data: BTreeMap<u16, (String, String)>,
}
fn table(file: &Path) -> Result<Table, String> {
    let mut text = String::new();
    std::fs::File::open(file)
        .and_then(|f| f.take(512001).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() > 512000 {
        return Err(tr("Неизвестный формат").into());
    }
    parse(basename(file), &text)
}
fn parse(name: String, text: &str) -> Result<Table, String> {
    let mut data = BTreeMap::new();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let sep = if line.contains('\t') {
            '\t'
        } else if line.contains(';') {
            ';'
        } else {
            ','
        };
        let mut cols = line.splitn(3, sep).map(str::trim);
        let id = cols.next().unwrap_or_default();
        if i == 0
            && matches!(
                id.to_lowercase().as_str(),
                "number" | "номер" | "no" | "parameter" | "№"
            )
        {
            continue;
        }
        let error = || format!("{} · {}", tr("Неизвестный формат"), i + 1);
        let n = id
            .strip_prefix("PA")
            .or_else(|| id.strip_prefix("pa"))
            .unwrap_or(id)
            .parse::<u16>()
            .ok()
            .filter(|v| *v <= 9999)
            .ok_or_else(error)?;
        let value = cols.next().ok_or_else(error)?;
        if !value
            .replace(',', ".")
            .parse::<f64>()
            .is_ok_and(f64::is_finite)
            || value.len() > 32
            || data.len() >= 2000
        {
            return Err(error());
        }
        if data
            .insert(
                n,
                (value.to_owned(), cols.next().unwrap_or_default().into()),
            )
            .is_some()
        {
            return Err(error());
        }
    }
    if data.is_empty() {
        return Err(tr("Нет данных").into());
    }
    Ok(Table { name, data })
}
#[derive(Default)]
pub struct Panel {
    pub files: bool,
    pub guide: bool,
    pub collapsed: bool,
    pub live: Option<Snapshot>,
    pub backups: Option<Vec<Backup>>,
    pub tables: [Option<Table>; 2],
    pub query: String,
    pub differences: bool,
    pub error: Option<String>,
}
#[derive(Debug, Clone)]
pub enum Event {
    Files(bool),
    Guide,
    Edit(u16, u8),
    Collapse,
    Search(String),
    Diff,
    Import(usize),
    Download(usize),
    Read,
    Done(Result<Output, String>),
}
#[derive(Debug, Clone)]
pub enum Output {
    Live(Snapshot),
    Files(Vec<Backup>),
    Saved(PathBuf),
}
impl Studio {
    pub fn servo_event(&mut self, e: Event) -> Task<Msg> {
        let p = &mut self.workspace.servo;
        match e {
            Event::Done(result) => {
                self.busy = None;
                self.cancelling = false;
                match result {
                    Ok(Output::Live(v)) => p.live = Some(v),
                    Ok(Output::Files(v)) => p.backups = Some(v),
                    Ok(Output::Saved(path)) => self.notice = path.display().to_string(),
                    Err(e) => p.error = Some(e),
                }
            }
            _ if self.page != Page::Servo
                || self.lib.model != Model::Mdi
                || self.busy.is_some()
                || self.modal != Dialog::None
                || self.headless =>
            {
                return Task::none();
            }
            Event::Edit(n, slot) => {
                let Some(live) = p.live.as_ref() else {
                    return Task::none();
                };
                if self.editor.active
                    || !axis_numbers().any(|id| id == n)
                    || !live
                        .axes
                        .iter()
                        .any(|a| a.index == slot && a.parameters.contains_key(&n))
                {
                    return Task::none();
                }
                let mut names = [None; 6];
                for a in &live.axes {
                    names[a.index as usize] = Some(a.name);
                }
                let open = self.navigate(Page::Changes);
                let kind = self.change_event(changes::Event::Kind(Kind::SetParamValue));
                let number = self.change_event(changes::Event::Index(format!("{n:04}")));
                self.changes.axis_names = names;
                let axis = self.change_event(changes::Event::Axis(slot));
                if self.changes.axis != slot {
                    return open;
                }
                let read = self.change_event(changes::Event::Read);
                return Task::batch([open, kind, number, axis, read]);
            }
            Event::Guide => {
                p.guide = true;
                p.files = false;
                p.query.clear();
                p.error = None;
                return scroll("servo", 0.);
            }
            Event::Files(v) => {
                p.guide = false;
                p.files = v;
                p.query.clear();
                p.error = None;
                return scroll("servo", 0.);
            }
            Event::Collapse => p.collapsed = !p.collapsed,
            Event::Search(s) => p.query = s,
            Event::Diff => {
                p.differences = !p.differences;
                return scroll("servo", 0.);
            }
            Event::Import(i) => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV / TSV", &["csv", "tsv", "txt"])
                    .pick_file()
                {
                    match table(&path) {
                        Ok(t) => {
                            p.tables[i] = Some(t);
                            p.query.clear();
                            p.error = None;
                            p.differences = false;
                            return scroll("servo", 0.);
                        }
                        Err(e) => p.error = Some(format!("{} · {e}", basename(&path))),
                    }
                }
            }
            Event::Read if p.guide => return Task::none(),
            Event::Read | Event::Download(_) => {
                let files = p.files;
                let cfg = match config(&self.lib.net) {
                    Ok(c) => c,
                    Err(e) => {
                        p.error = Some(e);
                        return Task::none();
                    }
                };
                let model = self.lib.model;
                let save = if let Event::Download(i) = e {
                    let Some(b) = p.backups.as_ref().and_then(|v| v.get(i)).cloned() else {
                        return Task::none();
                    };
                    let Some(path) = rfd::FileDialog::new()
                        .set_file_name(b.path.rsplit('/').next().unwrap())
                        .add_filter("SPR", &["spr"])
                        .save_file()
                    else {
                        return Task::none();
                    };
                    Some((b, path))
                } else {
                    if files {
                        p.backups = None
                    } else {
                        p.live = None
                    }
                    None
                };
                p.error = None;
                self.busy = Some((
                    Action::Stat,
                    cfg.cancelled.clone(),
                    tr("Параметры сервоприводов").into(),
                ));
                return progress::worker(move || {
                    let out = if let Some((b, path)) = save {
                        download(cfg, b, path.clone()).map(|_| Output::Saved(path))
                    } else if files {
                        backups(cfg).map(Output::Files)
                    } else {
                        read(cfg.address, model, || cfg.cancelled.load(Ordering::Relaxed))
                            .map(Output::Live)
                    };
                    Msg::Workspace(Route::Servo(Event::Done(out)))
                });
            }
        }
        Task::none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decode_motor_and_low_word_first_backlash() {
        assert_eq!(
            identity(b" 130SJT-M060D(A9II)\0"),
            (None, Some("130SJT-M060D(A9II)".into()))
        );
        assert_eq!(
            identity(b"Drive,Motor\0"),
            (Some("Drive".into()), Some("Motor".into()))
        );
        assert_eq!(real(&[0xd7, 0x0a, 0x3b, 0xa3], 0), Some(0.005));
        assert_eq!(real(&[], 0), None);
    }
    #[test]
    #[ignore = "Requires explicit GSK_SERVO_READ_IP and a connected 980MDi"]
    fn read_servo_hardware() {
        let ip = std::env::var("GSK_SERVO_READ_IP").unwrap().parse().unwrap();
        let snapshot = read(ip, Model::Mdi, || false).unwrap();
        assert!(!snapshot.axes.is_empty(), "{:?}", snapshot.warnings);
        for axis in snapshot.axes {
            let missing: Vec<_> = axis_numbers()
                .filter(|n| !axis.parameters.contains_key(n))
                .collect();
            println!(
                "{}: {} read, missing {missing:?}",
                axis.name,
                axis.parameters.len()
            );
        }
    }
    #[test]
    fn complete_guide() {
        let ids = guide().map(|(n, _)| n).collect::<Vec<_>>();
        assert_eq!(ids.len(), 113);
        assert!(ids.windows(2).all(|p| p[0] < p[1]));
        assert!(
            include_str!("gr-l.tsv").lines().all(|l| l
                .split('\t')
                .filter(|v| !v.is_empty())
                .count()
                == 7)
        );
        let axes = axis_numbers().collect::<Vec<_>>();
        assert_eq!(axes.len(), 32);
        assert!(axes.contains(&187) && axes.contains(&8010) && !axes.contains(&701));
        assert!(parse("test".into(), "PA156;2\n156;1").is_err());
        assert_eq!(parse("test".into(), "PA156;2").unwrap().data[&156].0, "2");
    }
    #[test]
    fn parameter_tables() {
        let t = parse(
            "A".into(),
            "Number;Value;Comment\n0001;122;Motor\n0002;-1,2",
        )
        .unwrap();
        assert_eq!(t.data[&1].0, "122");
        for bad in ["0001;5\n1;6", "1;NaN", "x;1", "10000;1", ""] {
            assert!(parse("B".into(), bad).is_err());
        }
    }
}
