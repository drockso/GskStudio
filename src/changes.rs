//! Shared review/commit path and durable audit for GUI and isolated MCP sessions.
use super::*;
use crate::gskrm::{
    Reader,
    data::{self, Change, Kind, Scalar, Target},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    net::Ipv4Addr,
    sync::{Mutex, atomic::AtomicU64},
    time::{Duration, Instant},
};

pub const TTL: u64 = 90;
static WRITER: Mutex<()> = Mutex::new(());
static JOURNAL: Mutex<()> = Mutex::new(());
static VERSION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct Sample {
    pub ip: Ipv4Addr,
    pub model: String,
    pub target: Target,
    pub raw: Scalar,
    pub(super) at: Instant,
}
#[derive(Clone, Debug)]
pub struct Review {
    pub sample: Sample,
    pub change: Change,
}
impl Sample {
    pub fn review(&self, text: &str) -> Result<Review, String> {
        if self.at.elapsed() >= Duration::from_secs(TTL) {
            return Err(describe("GSKRM · expired"));
        }
        let change =
            Change::new(self.target, self.raw, text).map_err(|e| describe(&e.to_string()))?;
        Ok(Review {
            sample: self.clone(),
            change,
        })
    }
}
pub fn inspect(ip: Ipv4Addr, target: Target) -> Result<Sample, String> {
    target.validate().map_err(|e| e.to_string())?;
    let mut reader = Reader::connect(ip).map_err(|e| e.to_string())?;
    let raw = data::read(&mut reader, target).map_err(|e| e.to_string())?;
    Ok(Sample {
        ip,
        model: reader.model,
        target,
        raw,
        at: Instant::now(),
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    GUI,
    MCP,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Blocked,
    Verified,
    Mismatch,
    Unconfirmed,
}
impl Status {
    pub fn title(self) -> &'static str {
        tr(match self {
            Self::Pending => "Нет результата",
            Self::Blocked => "Запись не началась.",
            Self::Verified => "Проверено",
            Self::Mismatch => "Расхождение",
            Self::Unconfirmed => "Не подтверждено",
        })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub time: String,
    pub source: Origin,
    pub ip: Ipv4Addr,
    pub model: String,
    pub target: Target,
    pub before: String,
    pub requested: String,
    pub observed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_expected: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_observed: Option<String>,
    pub status: Status,
    pub error: Option<String>,
}
fn path() -> io::Result<PathBuf> {
    Ok(library::save_path()?.with_file_name("parameter-changes.jsonl"))
}
fn append(file: &Path, row: &Entry) -> io::Result<()> {
    let _guard = JOURNAL
        .lock()
        .map_err(|_| io::Error::other("Journal lock"))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?
    }
    let mut log = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)?;
    let mut bytes = serde_json::to_vec(row)?;
    bytes.push(b'\n');
    log.write_all(&bytes)?;
    log.sync_data()?;
    VERSION.fetch_add(1, Ordering::SeqCst);
    Ok(())
}
fn rows_at(file: &Path) -> io::Result<Vec<Entry>> {
    let _guard = JOURNAL
        .lock()
        .map_err(|_| io::Error::other("Journal lock"))?;
    let text = match fs::read_to_string(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        r => r?,
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in text.lines().rev().filter(|s| !s.trim().is_empty()) {
        let row: Entry = serde_json::from_str(line)?;
        if seen.insert(row.id.clone()) {
            out.push(row)
        }
    }
    Ok(out)
}
pub fn history() -> Result<Vec<Entry>, String> {
    path().and_then(|p| rows_at(&p)).map_err(|e| e.to_string())
}
pub fn commit(
    plan: Review,
    source: Origin,
    authorized: impl Fn() -> bool,
) -> Result<Entry, String> {
    let file = path().map_err(|e| e.to_string())?;
    let _guard = WRITER
        .try_lock()
        .map_err(|_| tr("Идёт запись данных ЧПУ").to_owned())?;
    let sample = plan.sample;
    let c = plan.change;
    let mut row = Entry {
        id: mcp::random_key()?,
        time: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false),
        source,
        ip: sample.ip,
        model: sample.model.clone(),
        target: c.target,
        before: c.before.to_string(),
        requested: c.after.to_string(),
        observed: None,
        raw_before: c.target.bit.map(|_| sample.raw.to_string()),
        raw_expected: c.target.bit.map(|_| c.expected().to_string()),
        raw_observed: None,
        status: Status::Pending,
        error: None,
    };
    let permitted = || {
        if !authorized() {
            return Err(io::Error::other("Permission revoked / cancelled"));
        }
        if sample.at.elapsed() >= Duration::from_secs(TTL) {
            return Err(io::Error::other("GSKRM · expired"));
        }
        Ok(())
    };
    let mut attempted = false;
    let result = (|| -> io::Result<Scalar> {
        permitted()?;
        let mut reader = Reader::connect(sample.ip)?;
        if reader.model != sample.model {
            return Err(io::Error::other("GSKRM · model changed"));
        }
        data::commit(&mut reader, c, || {
            permitted()?;
            append(&file, &row)?;
            permitted()?;
            attempted = true;
            Ok(())
        })
    })();
    match result {
        Ok(actual) => {
            row.observed = Some(c.target.visible(actual).to_string());
            row.raw_observed = c.target.bit.map(|_| actual.to_string());
            row.status = if actual == c.expected() {
                Status::Verified
            } else {
                Status::Mismatch
            }
        }
        Err(e) => {
            row.status = if attempted {
                Status::Unconfirmed
            } else {
                Status::Blocked
            };
            row.error = Some(e.to_string())
        }
    }
    append(&file, &row)
        .map_err(|e| format!("{} · {} · {e}", tr("Ошибка журнала"), row.status.title()))?;
    Ok(row)
}

pub fn describe(err: &str) -> String {
    match err {
        "GSKRM · stale" | "GSKRM · expired" => {
            tr("Данные устарели. Прочитайте значение заново.").into()
        }
        "Permission revoked / cancelled" => {
            tr("Выполнение отменено или разрешение отозвано.").into()
        }
        "GSKRM · model changed" => tr("Модель ЧПУ изменилась. Прочитайте значение заново.").into(),
        "GSKRM · Δ = 0" => tr("Значение не изменилось").into(),
        "GSKRM · GetRMPurview ≠ 2" => tr("На ЧПУ нет права записи GSKRM").into(),
        "GSKRM · EMG / ALM" | "GSKRM · STOP" => tr("Требуется STOP без аварий").into(),
        _ => err.to_owned(),
    }
}
#[derive(Clone, Debug)]
pub enum Event {
    Kind(Kind),
    Index(String),
    Axis(String),
    Bit(String),
    Value(String),
    Read,
    Review,
    Cancel,
    Confirm,
    ReadDone(Result<Sample, String>),
    Written(Result<Entry, String>),
    Refresh,
    Page(usize),
    Filter(Option<Origin>),
}
#[derive(Default)]
pub struct Panel {
    pub kind: Kind,
    pub index: String,
    pub axis: String,
    pub bit: String,
    pub value: String,
    pub sample: Option<Sample>,
    pub review: Option<Review>,
    pub result: Option<Result<String, String>>,
    pub rows: Vec<Entry>,
    pub journal_error: Option<String>,
    pub filter: Option<Origin>,
    pub page: usize,
    version: u64,
    pub working: bool,
    pub writing: bool,
}
impl Panel {
    pub fn read_target(&self) -> Result<Target, String> {
        self.address(if self.kind == Kind::SetParamBitValue {
            Kind::SetParamValue
        } else {
            self.kind
        })
    }
    fn target(&self) -> Result<Target, String> {
        self.address(self.kind)
    }
    fn address(&self, k: Kind) -> Result<Target, String> {
        let invalid = || tr("Проверьте номер, ось и бит").to_owned();
        let target = Target {
            kind: k,
            index: self
                .index
                .trim()
                .trim_start_matches('#')
                .parse()
                .map_err(|_| invalid())?,
            axis: if k.parameter() {
                Some(self.axis.trim().parse().map_err(|_| invalid())?)
            } else {
                None
            },
            bit: if k == Kind::SetParamBitValue {
                Some(self.bit.trim().parse().map_err(|_| invalid())?)
            } else {
                None
            },
        };
        target.validate().map_err(|e| e.to_string())?;
        Ok(target)
    }
    pub fn refresh(&mut self, force: bool) {
        let now = VERSION.load(Ordering::SeqCst);
        if force || self.version != now {
            self.version = now;
            match history() {
                Ok(data) => {
                    self.rows = data;
                    self.journal_error = None;
                }
                Err(e) => self.journal_error = Some(e),
            }
        }
    }
    pub fn invalidate(&mut self) {
        self.sample = None;
        self.review = None;
        self.result = None;
    }
}
impl Studio {
    pub fn change_event(&mut self, event: Event) -> Task<Msg> {
        use Event::*;
        if self.headless {
            return Task::none();
        }
        let p = &mut self.changes;
        match event {
            ReadDone(r) if p.working => {
                self.busy = None;
                self.cancelling = false;
                p.working = false;
                match r {
                    Ok(s) => p.sample = Some(s),
                    Err(e) => p.result = Some(Err(describe(&e))),
                }
                return Task::none();
            }
            Written(result) if p.working => {
                self.busy = None;
                self.cancelling = false;
                p.working = false;
                p.writing = false;
                p.bit.clear();
                p.invalidate();
                p.result = Some(result.and_then(|row| {
                    if row.status == Status::Verified {
                        p.value.clear();
                        Ok(format!(
                            "{} · {} → {}",
                            row.status.title(),
                            row.before,
                            row.requested
                        ))
                    } else {
                        Err(format!(
                            "{} · {}",
                            row.status.title(),
                            row.error
                                .as_deref()
                                .map(describe)
                                .or(row.observed)
                                .unwrap_or_default()
                        ))
                    }
                }));
                p.page = 0;
                p.refresh(true);
                return Task::none();
            }
            _ if self.page != crate::Page::Changes
                || self.modal != Dialog::None
                || self.busy.is_some()
                || self.editor.active =>
            {
                return Task::none();
            }
            Refresh => {
                p.refresh(true);
                return Task::none();
            }
            Page(n) => {
                p.page = n;
                return Task::none();
            }
            Filter(f) => {
                p.filter = f;
                p.page = 0;
                return Task::none();
            }
            Cancel => {
                p.review = None;
                return Task::none();
            }
            Value(v) => {
                p.value = v;
                p.review = None;
                p.result = None;
                return Task::none();
            }
            Kind(k) => {
                if p.kind == k {
                    return Task::none();
                }
                p.kind = k;
                p.index.clear();
                p.axis = "0".into();
                p.bit.clear();
                p.value.clear();
            }
            Index(v) => p.index = v,
            Axis(v) => p.axis = v,
            Bit(v) if p.sample.is_some() && p.kind == data::Kind::SetParamBitValue => {
                p.bit = v;
                p.value.clear();
                p.result = None;
                p.review = None;
                return Task::none();
            }
            Read => {
                p.invalidate();
                p.bit.clear();
                p.value.clear();
                let (ip, target) = match config(&self.lib.net)
                    .map(|c| c.address)
                    .and_then(|ip| p.read_target().map(|t| (ip, t)))
                {
                    Ok(x) => x,
                    Err(e) => {
                        p.result = Some(Err(e));
                        return Task::none();
                    }
                };
                let flag = Arc::new(AtomicBool::new(false));
                p.working = true;
                self.busy = Some((
                    Action::Stat,
                    flag.clone(),
                    format!("{} · {}", tr("Прочитать"), target.address()),
                ));
                return progress::worker(move || {
                    let r = inspect(ip, target);
                    Msg::Changes(ReadDone(if flag.load(Ordering::SeqCst) {
                        Err(tr("Операция отменена").into())
                    } else {
                        r
                    }))
                });
            }
            Review => {
                if let Some(s) = &p.sample {
                    p.result = None;
                    let Ok(target) = p.target() else {
                        return Task::none();
                    };
                    if p.read_target().ok() != Some(s.target) {
                        return Task::none();
                    }
                    let mut selected = s.clone();
                    selected.target = target;
                    match selected.review(&p.value) {
                        Ok(plan) => p.review = Some(plan),
                        Err(e) => p.result = Some(Err(e)),
                    }
                }
                return Task::none();
            }
            Confirm => {
                let Some(plan) = p.review.take() else {
                    return Task::none();
                };
                if config(&self.lib.net).map(|c| c.address).ok() != Some(plan.sample.ip)
                    || p.target().ok() != Some(plan.change.target)
                {
                    p.invalidate();
                    return Task::none();
                }
                p.writing = true;
                let cancel = Arc::new(AtomicBool::new(false));
                p.working = true;
                self.busy = Some((
                    Action::Stat,
                    cancel.clone(),
                    format!("{} · {}", tr("Записать"), plan.change.target.address()),
                ));
                return progress::worker(move || {
                    Msg::Changes(Written(commit(plan, Origin::GUI, || {
                        !cancel.load(Ordering::SeqCst)
                    })))
                });
            }
            _ => return Task::none(),
        }
        p.value.clear();
        p.bit.clear();
        p.invalidate();
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gskrm::data::Kind::*;
    #[test]
    fn byte_read_before_bit_selection() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        let _ = app.change_event(Event::Kind(SetParamBitValue));
        assert!(app.changes.read_target().is_err());
        let _ = app.change_event(Event::Index("0701".into()));
        let target = app.changes.read_target().unwrap();
        assert_eq!(target.bit, None);
        assert!(app.changes.target().is_err());
        app.changes.sample = Some(Sample {
            ip: Ipv4Addr::LOCALHOST,
            model: "980MDi".into(),
            target,
            raw: Scalar::Integer(129),
            at: Instant::now(),
        });
        for bit in 0..8 {
            let _ = app.change_event(Event::Bit(bit.to_string()));
            assert!(app.changes.value.is_empty());
            let _ = app.change_event(Event::Value(
                if bit == 7 || bit == 0 { "0" } else { "1" }.into(),
            ));
            let _ = app.change_event(Event::Review);
            assert_eq!(
                app.changes.review.as_ref().unwrap().change.expected(),
                Scalar::Integer(129 ^ (1 << bit))
            );
        }
        let _ = app.change_event(Event::Index("".into()));
        assert!(app.changes.sample.is_none() && app.changes.bit.is_empty());
    }
    #[test]
    fn data_validation() {
        let target = Target {
            kind: SetMacroValue,
            index: 500,
            axis: None,
            bit: None,
        };
        for value in ["NaN", "inf", "-1e45", "1e-500", "1e-50", "", "1.1.1"] {
            assert!(target.parse_value(value).is_err());
        }
        assert!(
            Target {
                kind: SetMacroEmpty,
                ..target
            }
            .parse_value("0")
            .is_err()
        );
        assert!(
            Target {
                kind: SetParamValue,
                ..target
            }
            .parse_value("1")
            .is_err()
        );
        assert!(
            Target {
                kind: SetParamBitValue,
                axis: Some(0),
                bit: Some(8),
                ..target
            }
            .parse_value("1")
            .is_err()
        );
        assert!(
            Target {
                kind: SetParamValue,
                axis: Some(1),
                ..target
            }
            .parse_value("1.2")
            .is_err()
        );
        assert!(
            Target {
                index: 1000,
                ..target
            }
            .validate()
            .is_err()
        );
        assert!(
            Target {
                index: 0,
                kind: SetToolOffsetR,
                ..target
            }
            .validate()
            .is_err()
        );
        assert!(Change::new(target, Scalar::Float(1.), "1").is_err());
        let expired = Sample {
            ip: Ipv4Addr::LOCALHOST,
            model: "980MDi".into(),
            target,
            raw: Scalar::Float(1.),
            at: Instant::now() - Duration::from_secs(TTL),
        };
        assert!(expired.review("2").is_err());
    }

    #[test]
    #[ignore = "run python tests/mcp_smoke.py"]
    fn changes_gui_loopback() {
        use iced::futures::{StreamExt, executor::block_on};
        use iced_runtime::{Action, task::into_stream};
        let base = PathBuf::from(std::env::var("GSK_TEST_HOME").unwrap());
        assert!(base.join("mcp-smoke").is_file());
        assert!(path().unwrap().starts_with(&base));
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        app.lib.net = ["127.0.0.1".into(), "3333".into(), "0".into()];
        fn step(app: &mut Studio, e: Event) {
            if let Some(mut work) = into_stream(app.update(Msg::Changes(e))) {
                while let Some(action) = block_on(work.next()) {
                    if let Action::Output(msg) = action {
                        let _ = app.update(msg);
                    }
                }
            }
        }
        step(&mut app, Event::Index("500".into()));
        step(&mut app, Event::Read);
        assert!(app.changes.sample.is_some(), "{:?}", app.changes.result);
        step(&mut app, Event::Value("1,25".into()));
        step(&mut app, Event::Review);
        assert!(app.changes.review.is_some());
        step(&mut app, Event::Cancel);
        step(&mut app, Event::Confirm);
        assert!(history().unwrap().is_empty());
        step(&mut app, Event::Review);
        step(&mut app, Event::Confirm);
        assert_eq!(app.changes.rows.len(), 1, "{:?}", app.changes.result);
        let row = &app.changes.rows[0];
        assert_eq!((row.source, row.status), (Origin::GUI, Status::Verified));
        assert_eq!(row.before, "2.5");
        assert_eq!(row.observed.as_deref(), Some("1.25"));
    }
}
