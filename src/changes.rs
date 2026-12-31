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
fn connect_for(ip: Ipv4Addr, model: Model, kind: Kind) -> io::Result<Reader> {
    if kind == Kind::SetPlcData && model != Model::Mdi {
        return Err(io::Error::other("PLC · 980MDi"));
    }
    model.check_network().map_err(io::Error::other)?;
    if kind.parameter() {
        Reader::connect_parameters(ip, model.name())
    } else {
        Reader::connect(ip)
    }
}
pub fn inspect(ip: Ipv4Addr, model: Model, target: Target) -> Result<Sample, String> {
    target.validate().map_err(|e| e.to_string())?;
    let _turn=crate::device::enter(ip);
    let mut reader = connect_for(ip, model, target.kind).map_err(|e| e.to_string())?;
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
    model: Model,
    source: Origin,
    authorized: impl Fn() -> bool,
) -> Result<Entry, String> {
    let file = path().map_err(|e| e.to_string())?;
    let _turn=crate::device::enter(plan.sample.ip);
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
        let mut reader = connect_for(sample.ip, model, c.target.kind)?;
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
        // GSKRM SDK: NCRM_ERR_CNCMODE. STOP alone does not grant writes.
        "GSK RM 0x0007 (0x31)" | "GSK RM 0x0007 (0xB0)" => format!(
            "{}\n{err}",
            tr("ЧПУ отклонило запись параметра в текущем режиме или состоянии. Проверьте режим и разрешение записи параметров на стойке.")
        ),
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
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Common,
    Axis,
    Spindle,
    Channel,
    Machine,
    Manual,
}

impl Scope {
    pub fn indexed(self) -> bool {
        matches!(self, Self::Axis | Self::Spindle | Self::Manual)
    }
}

fn spec(model: Model, n: u16) -> Option<(Kind, Scope)> {
    if model == Model::Mdi {
        return mdi_spec(n);
    }
    let note = nc::guide_notes(model).find(|row| row.number.parse::<u16>() == Ok(n))?;
    let scope = match note.scope {
        "common" => Scope::Common,
        "axis" => Scope::Axis,
        "spindle" => Scope::Spindle,
        "channel" => Scope::Channel,
        "machine" => Scope::Machine,
        _ => return None,
    };
    let kind = if note.bit.is_some() {
        Kind::SetParamBitValue
    } else {
        Kind::SetParamValue
    };
    Some((kind, scope))
}

fn axis_name_param(model: Model) -> u16 {
    match model {
        Model::Mdc | Model::Tdc | Model::Ttc => 225,
        _ => 1020,
    }
}

// GSK980MDi 2022 parameter tables. Panel numbers only, never PRMV offsets.
// An unknown number must not inherit the previous parameter's write mode.
pub(crate) fn mdi_spec(n: u16) -> Option<(Kind, Scope)> {
    use Kind::{SetParamBitValue as Bits, SetParamValue as Number};
    use Scope::*;
    Some(match n {
        1..=4
        | 7..=13
        | 172..=175
        | 200
        | 300
        | 520
        | 528
        | 540
        | 542
        | 551
        | 553
        | 562
        | 582
        | 584
        | 588
        | 600
        | 650
        | 700
        | 701
        | 760
        | 780
        | 800
        | 801
        | 810
        | 830
        | 831 => (Bits, Common),
        187 | 188 => (Bits, Axis),
        15
        | 16
        | 22..=24
        | 31
        | 32
        | 34
        | 42..=46
        | 1020
        | 1022
        | 1240..=1243
        | 1246
        | 1260
        | 3620..=3622
        | 3624
        | 5040
        | 5043
        | 5044
        | 5421
        | 8010 => (Number, Axis),
        3720..=3722 | 3724 | 3730 | 3731 | 3741..=3744 | 3760 | 3761 | 5261 | 5271 => {
            (Number, Spindle)
        }
        21
        | 25..=27
        | 29
        | 30
        | 36
        | 37
        | 41
        | 60
        | 71
        | 76
        | 84
        | 86..=88
        | 1010
        | 1026
        | 1027
        | 1030
        | 3010
        | 3017
        | 3020
        | 3021
        | 3030..=3032
        | 3216
        | 3410
        | 3412
        | 3710
        | 3726
        | 3735
        | 3736
        | 3740
        | 3751..=3753
        | 4900..=4902
        | 4960
        | 5012
        | 5025
        | 5026
        | 5032
        | 5033
        | 5108
        | 5110
        | 5114
        | 5115
        | 5122
        | 5211
        | 5213
        | 5216
        | 5221..=5224
        | 5231..=5234
        | 5321..=5324
        | 5410
        | 5411
        | 6044..=6046 => (Number, Common),
        _ => return None,
    })
}

pub type AxisNames = [Option<char>; 6];

// Use the same parameter indices as the editor. A compact list of active axes
// from the dashboard cannot establish the slot of a disabled or missing axis.
pub(crate) fn axis_names(model: Model, mut read: impl FnMut(Target) -> io::Result<Scalar>) -> Result<AxisNames, String> {
    let mut names = [None; 6];
    for (slot, name) in names.iter_mut().enumerate() {
        let target = Target {
            kind: Kind::SetParamValue,
            index: axis_name_param(model),
            axis: Some(slot as u8),
            bit: None,
        };
        match read(target) {
            Ok(Scalar::Integer(code)) => {
                *name = char::from_u32(code as u32).filter(|c| "XYZABC".contains(*c));
            }
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::InvalidInput => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    // A controller may return the same value for several unsupported slots.
    let raw = names;
    for name in &mut names {
        if name.is_some() && raw.iter().filter(|v| **v == *name).count() > 1 {
            *name = None;
        }
    }
    if names.iter().all(Option::is_none) {
        return Err(tr("Не удалось определить имена осей. Используйте номера.").into());
    }
    Ok(names)
}

#[derive(Clone, Debug)]
pub enum Event {
    Kind(Kind),
    Index(String),
    ParameterQuery(String),
    ToggleParameters,
    ExpandParameter(&'static str, bool),
    PickParameter(&'static str, Option<usize>),
    ParameterMode(Option<Kind>),
    Axis(u8),
    LoadAxes,
    AxesLoaded(Result<AxisNames, String>),
    Bit(String),
    Value(String),
    Read,
    Review,
    Cancel,
    Confirm,
    ReadDone(Result<Sample, String>),
    Written(Result<Entry, String>),
}
pub struct ParameterGroup {
    pub number: &'static str,
    pub parent: Option<nc::Note>,
    pub children: Vec<nc::Note>,
    pub open: bool,
    matches: u8,
    whole: bool,
}
impl ParameterGroup {
    pub fn visible_bits(&self) -> impl Iterator<Item = &nc::Note> {
        self.children.iter().filter(|n| {
            self.whole || n.bit.is_some_and(|b| self.matches & (1 << b) != 0)
        })
    }
}
#[derive(Default)]
pub struct Panel {
    pub kind: Kind,
    pub index: String,
    pub parameter_query: String,
    pub parameters_hidden: bool,
    expanded: std::collections::BTreeMap<&'static str, bool>,
    parameter_spec: Option<(Kind, Scope)>,
    pub hint_bit: Option<usize>,
    pub axis: u8,
    pub manual_mode: bool,
    pub axis_names: AxisNames,
    pub bit: String,
    pub value: String,
    pub sample: Option<Sample>,
    pub review: Option<Review>,
    pub result: Option<Result<String, String>>,
    pub rows: Vec<Entry>,
    pub journal_error: Option<String>,
    version: u64,
    pub working: bool,
    pub writing: bool,
}
impl Panel {
    pub fn reset_connection(&mut self) {
        self.invalidate();
        self.axis_names = [None; 6];
        self.axis = 0;
        self.manual_mode = false;
        self.parameter_spec = None;
        self.hint_bit = None;
        self.parameter_query.clear();
        self.expanded.clear();
        self.index.clear();
        self.bit.clear();
        self.value.clear();
        if self.kind.parameter() {
            self.kind = Kind::SetParamValue;
        }
    }
    pub fn scope(&self) -> Scope {
        self.parameter_spec.map_or(Scope::Manual, |(_, scope)| scope)
    }
    fn select_parameter(&mut self, model: Model, index: String, hint: Option<usize>) {
        self.parameter_spec = index.trim().trim_start_matches('#').parse().ok()
            .and_then(|n| spec(model, n));
        self.index = index;
        self.hint_bit = hint;
        self.manual_mode = false;
        self.axis = 0;
        self.kind = self.automatic_kind();
    }
    fn automatic_kind(&self) -> Kind {
        self.parameter_spec.map_or(Kind::SetParamValue, |(kind, _)| kind)
    }
    pub fn parameters(&self, model: Model) -> Vec<nc::Note> {
        nc::search_notes(model, &self.parameter_query, false)
    }
    pub fn parameter_groups(&self, model: Model) -> Vec<ParameterGroup> {
        // Several dictionaries have only bit records. Build their parent from
        // the complete model, even when the query matches only one child.
        let mut positions = std::collections::BTreeMap::new();
        let mut groups = Vec::new();
        let searching = !self.parameter_query.trim().is_empty();
        let selected = self.index.trim().trim_start_matches('#').parse::<u16>().ok();
        for hit in self.parameters(model) {
            let i = *positions.entry(hit.number).or_insert_with(|| {
                let open = searching || selected == hit.number.parse().ok();
                groups.push(ParameterGroup {
                    number: hit.number,
                    parent: None,
                    children: vec![],
                    open: self.expanded.get(hit.number).copied().unwrap_or(open),
                    matches: 0,
                    whole: false,
                });
                groups.len() - 1
            });
            match hit.bit {
                Some(b) => groups[i].matches |= 1 << b,
                None => groups[i].whole = true,
            }
        }
        for note in nc::guide_notes(model) {
            if let Some(&i) = positions.get(note.number) {
                if note.bit.is_some() {
                    groups[i].children.push(note);
                } else {
                    groups[i].parent = Some(note);
                }
            }
        }
        groups
    }
    pub fn read_target(&self) -> Result<Target, String> {
        self.address(if self.kind == Kind::SetParamBitValue {
            Kind::SetParamValue
        } else {
            self.kind
        })
    }
    fn target(&self) -> Result<Target, String> {
        if self.kind.parameter() && self.scope() == Scope::Manual && !self.manual_mode {
            return Err(tr("Выберите тип параметра").to_owned());
        }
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
            axis: k.parameter().then_some(if !self.scope().indexed() {
                0
            } else {
                self.axis
            }),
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
        let model = self.lib.model;
        let p = &mut self.changes;
        let reset_scroll = matches!(event, Index(_) | Kind(_));
        match event {
            AxesLoaded(result) if p.working => {
                self.busy = None;
                self.cancelling = false;
                p.working = false;
                match result {
                    Ok(names) => p.axis_names = names,
                    Err(e) => p.result = Some(Err(describe(&e))),
                }
                return Task::none();
            }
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
                if p.kind.variable() {self.macros.invalidate();}
                if p.kind.parameter() {self.workspace.servo.live=None;}
                if p.kind.column().is_some() {self.workspace.tool=None;}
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
                p.refresh(true);
                if let Some(Err(message)) = &p.result
                    && self.modal == Dialog::None
                {
                    self.modal = Dialog::Result(false, label(p.kind).into(), message.clone());
                }
                return Task::none();
            }
            _ if self.page != crate::Page::Changes
                || self.modal != Dialog::None
                || self.busy.is_some()
                || self.editor.active =>
            {
                return Task::none();
            }
            Cancel => {
                p.review = None;
                return Task::none();
            }
            ParameterQuery(q) if p.kind.parameter() => {
                p.expanded.clear();
                p.parameter_query = q;
                return scroll("change-parameters", 0.);
            }
            // Iced routes typing and paste through the same full-field events.
            // Reject mixed input as a whole so "1a2" never becomes tool 12.
            Index(ref v) if p.kind.column().is_some() && !v.bytes().all(|b| b.is_ascii_digit()) => {
                return Task::none();
            }
            Value(v) => {
                if p.kind.column().is_some() {
                    let digits = v.strip_prefix('-').unwrap_or(&v);
                    if !digits
                        .bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
                        || digits.matches(['.', ',']).count() > 1
                    {
                        return Task::none();
                    }
                }
                p.value = v;
                p.review = None;
                p.result = None;
                return Task::none();
            }
            Kind(k) => {
                if p.kind == k || (k.parameter() && p.kind.parameter()) {
                    return Task::none();
                }
                p.kind = k;
                p.parameter_spec = None;
                p.hint_bit = None;
                p.manual_mode = false;
                p.index.clear();
                p.parameter_query.clear();
                p.expanded.clear();
                p.axis = 0;
                p.bit.clear();
                p.value.clear();
            }
            ToggleParameters if p.kind.parameter() => {
                p.parameters_hidden = !p.parameters_hidden;
                return Task::none();
            }
            ExpandParameter(number, open) if p.kind.parameter() => {
                p.expanded.insert(number, open);
                return Task::none();
            }
            PickParameter(number, bit) if p.kind.parameter() => {
                if !nc::guide_notes(model).any(|n| n.number == number && (bit.is_none() || n.bit == bit)) {
                    return Task::none();
                }
                p.expanded.insert(number, true);
                if p.kind == data::Kind::SetParamBitValue
                    && p.index.trim().trim_start_matches('#').parse::<u16>().ok() == number.parse().ok()
                {
                    // Browsing another bit of the same word does not change the axis or the sample.
                    p.hint_bit = bit;
                    p.bit.clear();
                    p.value.clear();
                    p.review = None;
                    return Task::none();
                }
                p.select_parameter(model, number.into(), bit);
            }
            Index(v) => {
                if p.kind.parameter() {
                    let number = v.trim().trim_start_matches('#');
                    p.expanded.clear();
                    p.parameter_query = number.into();
                    p.select_parameter(model, v, None);
                } else {
                    p.index = v;
                }
            }
            ParameterMode(mode) if p.kind.parameter() && mode.is_none_or(|k| k.parameter()) => {
                let kind = mode.unwrap_or_else(|| p.automatic_kind());
                if p.manual_mode == mode.is_some() && p.kind == kind {
                    return Task::none();
                }
                p.kind = kind;
                p.manual_mode = mode.is_some();
            }
            Axis(v) if p.kind.parameter() && p.scope().indexed() && v < 6 && v != p.axis => {
                p.axis = v
            }
            LoadAxes if p.kind.parameter() && p.review.is_none() => {
                let ip = match config(&self.lib.net) {
                    Ok(c) => c.address,
                    Err(e) => {
                        p.result = Some(Err(e));
                        return Task::none();
                    }
                };
                p.axis_names = [None; 6];
                p.result = None;
                let flag = Arc::new(AtomicBool::new(false));
                p.working = true;
                self.busy = Some((
                    Action::Stat,
                    flag.clone(),
                    format!("{} · P{:04}", tr("Имена осей"), axis_name_param(model)),
                ));
                return progress::worker(move || {
                    let result =
                        connect_for(ip, model, data::Kind::SetParamValue)
                            .map_err(|e| e.to_string())
                            .and_then(|mut reader| {
                                axis_names(model, |target| {
                                    if flag.load(Ordering::SeqCst) {
                                        return Err(io::Error::new(
                                            io::ErrorKind::Interrupted,
                                            tr("Операция отменена"),
                                        ));
                                    }
                                    data::read(&mut reader, target)
                                })
                            });
                    Msg::Changes(AxesLoaded(if flag.load(Ordering::SeqCst) {
                        Err(tr("Операция отменена").into())
                    } else {
                        result
                    }))
                });
            }
            Bit(v) if p.sample.is_some() && p.kind == data::Kind::SetParamBitValue => {
                let Ok(bit @ 0..=7) = v.parse::<u8>() else {
                    return Task::none();
                };
                let Some(Scalar::Integer(raw)) = p.sample.as_ref().map(|s| s.raw) else {
                    return Task::none();
                };
                if p.bit == v {
                    p.bit.clear();
                    p.value.clear();
                } else {
                    p.bit = v;
                    p.value = (1 - ((raw >> bit) & 1)).to_string();
                }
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
                    let r = inspect(ip, model, target);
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
                if plan.change.target.kind.parameter()
                    && plan.change.target.index == axis_name_param(model)
                {
                    p.axis_names = [None; 6];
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
                    Msg::Changes(Written(commit(plan, model, Origin::GUI, || {
                        !cancel.load(Ordering::SeqCst)
                    })))
                });
            }
            _ => return Task::none(),
        }
        p.value.clear();
        p.bit.clear();
        p.invalidate();
        if p.kind.parameter() && reset_scroll {
            return scroll("change-parameters", 0.);
        }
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
        app.lib.model = Model::Mdi;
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
            assert_eq!(
                app.changes.value,
                if bit == 7 || bit == 0 { "0" } else { "1" }
            );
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
    fn tool_fields_reject_mixed_input() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        app.lib.model = Model::Mdi;
        for kind in [SetToolOffsetL, SetToolOffsetR, SetToolAbrL, SetToolAbrR] {
            let _ = app.change_event(Event::Kind(kind));
            let _ = app.change_event(Event::Index("003".into()));
            for invalid in ["3a", "1a2", "-5", "2.5", "3 5", "３", "1,2"] {
                let _ = app.change_event(Event::Index(invalid.into()));
                assert_eq!(app.changes.index, "003");
            }
            for valid in ["-", "-0,", "-0.05", "1,25"] {
                let _ = app.change_event(Event::Value(valid.into()));
                assert_eq!(app.changes.value, valid);
            }
            for invalid in ["1e4", "1-2", "5 mm", "0,1.2", "--1", "5%"] {
                let _ = app.change_event(Event::Value(invalid.into()));
                assert_eq!(app.changes.value, "1,25");
            }
            let _ = app.change_event(Event::Index(String::new()));
            assert!(app.changes.index.is_empty());
        }
    }
    #[test]
    fn axis_slots_follow_p1020() {
        let read = |raw: &[u8; 6]| {
            axis_names(Model::Mdi, |t| {
                assert_eq!(t.kind, SetParamValue);
                assert_eq!(t.index, 1020);
                assert_eq!(t.bit, None);
                Ok(Scalar::Integer(raw[t.axis.unwrap() as usize].into()))
            })
        };
        assert_eq!(read(b"XYZACB").unwrap(), b"XYZACB".map(|b| Some(b as char)));
        assert_eq!(
            read(b"XYZ-C?").unwrap(),
            [Some('X'), Some('Y'), Some('Z'), None, Some('C'), None]
        );
        assert_eq!(
            read(b"XYZAAC").unwrap(),
            [Some('X'), Some('Y'), Some('Z'), None, None, Some('C')]
        );
        assert!(read(b"XXXXXX").is_err());
        assert!(axis_names(Model::Mdi, |_| Err(io::Error::other("offline"))).is_err());
    }
    #[test]
    fn axis_selection_resets_previous_read() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        app.lib.model = Model::Mdi;
        for kind in [SetParamValue, SetParamBitValue] {
            let _ = app.change_event(Event::Kind(kind));
            let _ = app.change_event(Event::Index(
                if kind == SetParamBitValue {
                    "0187"
                } else {
                    "1020"
                }
                .into(),
            ));
            assert_eq!(app.changes.kind, kind);
            assert_eq!(app.changes.read_target().unwrap().axis, Some(0));
            for axis in 1..=5 {
                app.changes.sample = Some(Sample {
                    ip: Ipv4Addr::LOCALHOST,
                    model: "980MDi".into(),
                    target: app.changes.read_target().unwrap(),
                    raw: Scalar::Integer(0),
                    at: Instant::now(),
                });
                app.changes.bit = "2".into();
                app.changes.value = "1".into();
                let _ = app.change_event(Event::Axis(axis));
                assert_eq!(app.changes.read_target().unwrap().axis, Some(axis));
                assert!(
                    app.changes.sample.is_none()
                        && app.changes.bit.is_empty()
                        && app.changes.value.is_empty()
                );
                assert!(app.busy.is_none());
            }
            let _ = app.change_event(Event::Axis(6));
            assert_eq!(app.changes.axis, 5);
        }
    }
    #[test]
    fn automatic_parameter_types() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        app.lib.model = Model::Mdi;
        let _ = app.change_event(Event::Kind(SetParamValue));
        for n in nc::mdi_notes() {
            let _ = app.change_event(Event::PickParameter(n.number, n.bit));
            let (kind, scope) = (app.changes.kind, app.changes.scope());
            match n.number {
                "0104" | "0105" | "3712" => assert_eq!(scope, Scope::Manual),
                "0701" | "0780" => assert_eq!((kind, scope), (SetParamBitValue, Scope::Common)),
                "0187" | "0188" => assert_eq!((kind, scope), (SetParamBitValue, Scope::Axis)),
                "3720" => assert_eq!((kind, scope), (SetParamValue, Scope::Spindle)),
                "0022" => assert_eq!((kind, scope), (SetParamValue, Scope::Axis)),
                _ => assert_ne!(scope, Scope::Manual, "{}", n.number),
            }
        }
        let _ = app.change_event(Event::Index("22".into()));
        let _ = app.change_event(Event::Axis(4));
        let _ = app.change_event(Event::Index("#701".into()));
        assert_eq!(app.changes.kind, SetParamBitValue);
        let _ = app.change_event(Event::ParameterMode(Some(SetParamValue)));
        assert_eq!(app.changes.kind, SetParamValue);
        assert_eq!(app.changes.read_target().unwrap().axis, Some(0));
        let _ = app.change_event(Event::ParameterMode(None));
        assert_eq!(app.changes.kind, SetParamBitValue);
        for id in ["0022", "9999"] {
            let _ = app.change_event(Event::Index(id.into()));
            let _ = app.change_event(Event::Axis(2));
            if id == "9999" {
                assert!(app.changes.read_target().is_ok());
                assert!(app.changes.target().is_err());
            }
            for kind in [SetParamBitValue, SetParamValue] {
                let _ = app.change_event(Event::ParameterMode(Some(kind)));
                assert!(app.changes.sample.is_none() && app.changes.review.is_none());
                let target = app.changes.read_target().unwrap();
                assert_eq!(target.axis, Some(2));
                assert_eq!(target.kind, SetParamValue);
                app.changes.sample = Some(Sample {
                    ip: Ipv4Addr::LOCALHOST,
                    model: "980MDi".into(),
                    target,
                    raw: Scalar::Integer(0),
                    at: Instant::now(),
                });
                if kind == SetParamBitValue {
                    let _ = app.change_event(Event::Bit("2".into()));
                } else {
                    let _ = app.change_event(Event::Value("5".into()));
                }
                let _ = app.change_event(Event::Review);
                assert_eq!(
                    app.changes.review.as_ref().unwrap().change.target.kind,
                    kind
                );
            }
        }
        let _ = app.change_event(Event::Index("9998".into()));
        assert!(!app.changes.manual_mode && app.changes.target().is_err());
        assert!(app.changes.read_target().is_ok());
    }
    #[test]
    fn parameter_edits_follow_the_configured_model() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        for model in Model::ALL {
            app.lib.model = model;
            app.changes.reset_connection();
            let _ = app.change_event(Event::Kind(SetParamValue));
            let rows = app.changes.parameters(model);
            assert!(!rows.is_empty());
            for n in rows {
                let _ = app.change_event(Event::PickParameter(n.number, n.bit));
                assert_eq!(app.changes.index, n.number, "{model}");
                assert_eq!(app.changes.hint_bit, n.bit);
                if model != Model::Mdi || n.bit.is_some() {
                    assert_eq!(app.changes.kind == SetParamBitValue, n.bit.is_some());
                    assert_ne!(app.changes.scope(), Scope::Manual, "{model} {}", n.number);
                }
                assert_eq!(app.changes.read_target().unwrap().kind, SetParamValue);
            }
            let _ = app.change_event(Event::Index("9999".into()));
            assert_eq!(app.changes.scope(), Scope::Manual);
            let _ = app.change_event(Event::ParameterMode(Some(SetParamValue)));
            assert_eq!(app.changes.target().unwrap().index, 9999);
        }
        app.lib.model = Model::Mdc;
        let _ = app.change_event(Event::PickParameter("187", Some(0)));
        let _ = app.change_event(Event::Axis(2));
        let _ = app.change_event(Event::PickParameter("187", Some(1)));
        assert_eq!(app.changes.hint_bit, Some(1));
        assert_eq!(app.changes.read_target().unwrap().axis, Some(2));
        assert_eq!(spec(Model::Ttc, 1), Some((SetParamBitValue, Scope::Channel)));
        assert_eq!(spec(Model::Tdc, 1), Some((SetParamBitValue, Scope::Common)));
        assert_eq!(spec(Model::Mdc, 225), Some((SetParamValue, Scope::Axis)));
        assert_eq!(spec(Model::Ta, 930), Some((SetParamBitValue, Scope::Common)));
        assert_eq!(spec(Model::Tc, 930), None);
        app.changes.reset_connection();
        assert!(app.changes.index.is_empty() && app.changes.read_target().is_err());
    }
    #[test]
    fn parameter_mode_rejection_is_visible() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        app.changes.kind = SetParamBitValue;
        app.changes.working = true;
        let code = "GSK RM 0x0007 (0x31)";
        let message = describe(code);
        assert!(message.contains(code) && message.len() > code.len());
        let _ = app.change_event(Event::Written(Err(message.clone())));
        assert!(matches!(app.modal, Dialog::Result(false, _, ref text) if text == &message));
    }
    #[test]
    fn parameter_tree() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        for (model, count) in Model::ALL.into_iter().zip([119, 159, 121, 147, 200, 259, 279]) {
            app.lib.model = model;
            app.changes.reset_connection();
            let _ = app.change_event(Event::Kind(SetParamValue));
            let groups = app.changes.parameter_groups(model);
            assert_eq!(groups.len(), count, "{model}");
            assert!(groups.iter().all(|g| !g.open));
            let g = groups.iter().find(|g| !g.children.is_empty()).unwrap();
            let _ = app.change_event(Event::PickParameter(g.number, None));
            assert_eq!(app.changes.kind, SetParamBitValue);
            assert!(app.changes.parameter_groups(model).iter().any(|g| g.open));
            let _ = app.change_event(Event::ExpandParameter(g.number, false));
            assert!(app.changes.parameter_groups(model).iter().all(|g| !g.open));
            assert_eq!(app.changes.index, g.number);
        }
        for (model, query, number, bit) in [
            (Model::Mdi, "P0701.3", "0701", 3),
            (Model::Ta, "MODBUS", "0930", 2),
        ] {
            app.lib.model = model;
            let _ = app.change_event(Event::ParameterQuery(query.into()));
            let groups = app.changes.parameter_groups(model);
            let g = groups.iter().find(|g| g.number == number).unwrap();
            assert!(g.open);
            assert_eq!(g.visible_bits().map(|n| n.bit).collect::<Vec<_>>(), [Some(bit)]);
        }
    }
    #[test]
    fn parameter_picker() {
        let mut app = Studio::default();
        app.page = crate::Page::Changes;
        app.lib.model = Model::Mdi;
        for kind in [SetParamValue, SetParamBitValue] {
            let _ = app.change_event(Event::Kind(kind));
            let _ = app.change_event(Event::Index("0701".into()));
            let target = app.changes.read_target().unwrap();
            app.changes.sample = Some(Sample {
                ip: Ipv4Addr::LOCALHOST,
                model: "980MDi".into(),
                target,
                raw: Scalar::Integer(1),
                at: Instant::now(),
            });
            let _ = app.change_event(Event::ParameterQuery("gsklink".into()));
            assert!(app.changes.sample.is_some());
            let found = app.changes.parameters(app.lib.model);
            let note = found.iter().find(|n| n.number == "0780").unwrap();
            let _ = app.change_event(Event::PickParameter(note.number, note.bit));
            assert_eq!(app.changes.read_target().unwrap().index, 780);
            assert!(app.changes.sample.is_none() && app.busy.is_none());
            assert!(app.changes.bit.is_empty() && app.changes.value.is_empty());
        }
        let _ = app.change_event(Event::Index("701".into()));
        assert_eq!(app.changes.parameters(app.lib.model)[0].number, "0701");
        let _ = app.change_event(Event::ParameterQuery("B000".into()));
        assert!(app.changes.parameters(app.lib.model).is_empty());
        let _ = app.change_event(Event::ParameterQuery(String::new()));
        assert_eq!(app.changes.parameters(app.lib.model).len(), nc::guide_notes(Model::Mdi).count());
        for lang in Language::ALL {
            lang.activate_local();
            let note = nc::mdi_notes().next().unwrap();
            let _ = app.change_event(Event::ParameterQuery(note.text.to_owned()));
            assert!(
                app.changes
                    .parameters(app.lib.model)
                    .iter()
                    .any(|n| n.number == note.number)
            );
        }
        Language::Russian.activate_local();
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
        app.lib.model = Model::Mdi;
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
        if let Ok(name) = std::env::var("GSK_TEST_PARAM_MODEL") {
            let model = Model::ALL.into_iter().find(|m| m.name() == name).unwrap();
            app.lib.model = model;
            let (number, bit) = match model {
                Model::Mdi => ("0001", None),
                Model::Mdc => ("001", Some(1)),
                Model::Tdc | Model::Ttc => ("0001", Some(0)),
                Model::T | Model::Ta | Model::Tc => ("0000", Some(2)),
                Model::Unselected => unreachable!(),
            };
            step(&mut app, Event::Kind(SetParamValue));
            step(&mut app, Event::PickParameter(number, bit));
            assert_eq!(app.changes.kind, SetParamBitValue);
            assert_eq!(app.changes.hint_bit, bit);
            step(&mut app, Event::Read);
            assert_eq!(app.changes.sample.as_ref().unwrap().raw, Scalar::Integer(128));
            assert!(app.changes.bit.is_empty() && app.changes.value.is_empty());
            step(&mut app, Event::Bit(bit.unwrap_or(1).to_string()));
            step(&mut app, Event::Review);
            assert!(app.changes.review.is_some());
            step(&mut app, Event::Confirm);
            let row = &app.changes.rows[0];
            assert_eq!(row.status, Status::Verified, "{row:?}");
            assert_eq!(row.target.axis, Some(0));
            assert_eq!(row.target.bit, Some(bit.unwrap_or(1) as u8));
            return;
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

pub fn label(kind: Kind) -> &'static str {
    use Kind::*;
    tr(match kind {
        SetMacroValue => "Записать переменную",
        SetMacroEmpty => "Очистить переменную",
        SetParamValue => "Параметр ЧПУ",
        SetParamBitValue => "Бит параметра",
        SetToolOffsetL => "Длина инструмента",
        SetToolOffsetR => "Радиус инструмента",
        SetToolAbrL => "Износ по длине",
        SetToolAbrR => "Износ по радиусу",
        SetWormOffset => "Компенсация шага",
        SetPlcData => "Бит PLC",
    })
}
