//! Read-only 980MDi monitoring. Firmware may reject individual functions even
//! when the file session is active. A valid rejection is not a transport error.
use super::{Query, Reader, exchange, invalid};
use std::{
    collections::HashMap,
    io,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Field {
    Work(u8, u8),
    Mode,
    State,
    Running,
    Main,
    Line,
    Block,
    Emergency,
    Program,
    AxisCount,
    Names,
    Precision,
    Units,
    Position(u8),
    Parts,
    Tool,
    Runtime,
    Cutting,
    Rate(u8),
    G,
    M,
    Alarms,
    Alarm(u32),
    LogCount,
    Log(u32),
    OffsetCount,
    Group,
    Groups,
    ToolsPerGroup,
    Access,
    Files,
    PitchCount,
    Param(u16, u8),
    Diagnostic(u16, u8),
    Plc(u16, u16),
    PlcK,
    PanelBank(u16),
    Pitch(u16),
    Offset(u16, u8), // number, kind (H, H wear, D, D wear)
    GroupLife(u16),
    Used(u16, u16),
    ToolState(u16, u16),
}
use Field::*;
fn plc_read(ty: u16, start: u16, count: u16) -> Vec<u8> {
    let mut v = vec![0xa5];
    for word in [ty, start, count] {
        v.extend(word.to_le_bytes())
    }
    v
}
pub(super) fn plc_values<const N: usize>(b: &[u8], ty: u16, start: u16) -> io::Result<[u8; N]> {
    if word(b, 0)? != ty || word(b, 2)? != start || usize::from(word(b, 4)?) != N {
        return Err(invalid("PLC · address"));
    }
    part(b, 6)
}

impl Field {
    pub(super) fn payload(self) -> io::Result<Vec<u8>> {
        let path = |op| vec![op, 0];
        let index = |op, n: u16| {
            let [lo, hi] = n.to_le_bytes();
            vec![op, lo, hi]
        };
        let pair = |op, n: u16, v: u16| {
            let [a, b] = n.to_le_bytes();
            let [c, d] = v.to_le_bytes();
            vec![op, 0, a, b, c, d]
        };
        let alarm = |op, i: u32| {
            let mut b = vec![op];
            b.extend(i.to_le_bytes());
            b
        };
        Ok(match self {
            Work(row @ 0..=5, axis @ 0..=4) => {
                let [lo, hi] = (5221u16 + 20 * u16::from(row) + u16::from(axis)).to_le_bytes();
                vec![super::MACRO, 0, lo, hi]
            }
            Access => vec![0x0a],
            Mode => path(0x10),
            State => path(0x11),
            Running => path(0x12),
            AxisCount => path(0x13),
            Names => vec![0x14, 0, 0],
            Position(k @ 0..=3) => vec![0x15, 0, k],
            Parts => path(0x16),
            Tool => path(0x17),
            Runtime => path(0x18),
            Cutting => path(0x19),
            // GetSpindleSpeedAct/Prog use a zero-based spindle index on the wire.
            Rate(k @ 0..=8) => vec![0x1a, k, 0, 0],
            G => path(0x1b),
            M => path(0x1c),
            Block => path(0x1d),
            Precision => path(0x1e),
            Units => vec![0x1f, 0, 0],
            Main => path(0x20),
            Emergency => path(0x22),
            Line => path(0x23),
            Program => path(0xaa),
            Alarms => vec![0x81],
            Alarm(i) => alarm(0x82, i),
            LogCount => vec![0x83],
            Log(i) => alarm(0x84, i),
            OffsetCount => vec![0x40],
            Group => path(0x70),
            Groups => path(0x79),
            ToolsPerGroup => path(0x7a),
            Files => vec![0x90],
            PitchCount => vec![0x60],
            Param(n, a) | Diagnostic(n, a) => {
                let mut v = index(
                    if matches!(self, Param(..)) {
                        0x30
                    } else {
                        0x80
                    },
                    n,
                );
                v.push(a);
                v
            }
            PlcK => plc_read(u16::from(b'K'), 0, 80),
            Plc(t, n) => plc_read(t, n, 1),
            PanelBank(t @ (88 | 89)) => plc_read(t, 0, 128),
            Pitch(n) => index(0x61, n),
            Offset(n, k @ 0..=3) => {
                let [a, b] = n.to_le_bytes();
                // 980MDi uses H/D columns in separate geometry and wear planes.
                // Verified against TOFF.CMP. Values above 1 can alias other tools.
                let column = k / 2;
                let wear = k % 2;
                vec![0x41, 0, a, b, column, wear]
            }
            GroupLife(n) => {
                let [a, b] = n.to_le_bytes();
                vec![0x72, 0, a, b]
            }
            Used(g, n) => pair(0x76, g, n),
            ToolState(g, n) => pair(0x77, g, n),
            _ => return Err(invalid("GSKRM · index")),
        })
    }
}
#[derive(Clone, Debug, serde::Serialize)]
pub struct AlarmItem {
    pub number: u32,
    pub warning: bool,
    pub message: String,
    pub epoch: Option<u32>,
}

#[derive(Default, Debug, Clone)]
pub struct Snapshot {
    pub model: String,
    pub mode: Option<u32>,
    pub state: Option<u32>,
    pub emergency: Option<u32>,
    pub program: Option<String>,
    pub main: Option<String>,
    pub line: Option<u32>,
    pub block: Option<u32>,
    pub tool: Option<(u16, u16)>,
    pub offsets: Option<u32>,
    pub group: Option<u16>,
    pub groups: Option<u32>,
    pub parts: Option<u32>,
    pub runtime: Option<u32>,
    pub cutting: Option<u32>,
    pub rates: [Option<f32>; 9],
    pub axes: Vec<u8>,
    pub units: Vec<u32>,
    pub precision: Option<usize>,
    pub coord: [Vec<f32>; 4],
    pub g: Vec<u16>,
    pub m: Vec<u16>,
    pub alarms: Option<(u32, u32)>,
    pub messages: Vec<AlarmItem>,
    pub access: Option<u8>,
    pub files: Option<u32>,
    pub pitch_count: Option<u32>,
    pub log_count: Option<u32>,
    pub log: Vec<AlarmItem>,
    pub unavailable: Vec<(Field, String)>,
}

// Many 980MDi replies include unused bytes beyond the declared payload.
// Read exactly the typed fields; never turn padding into another axis.
fn part<const N: usize>(b: &[u8], at: usize) -> io::Result<[u8; N]> {
    b.get(at..at + N)
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| invalid(crate::i18n::tr("Неполный ответ GSKRM")))
}
fn word(b: &[u8], at: usize) -> io::Result<u16> {
    Ok(u16::from_le_bytes(part(b, at)?))
}
fn num(b: &[u8], at: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(part(b, at)?))
}
fn real(b: &[u8], at: usize) -> io::Result<f32> {
    let x = f32::from_le_bytes(part(b, at)?);
    if x.is_finite() && x.abs() < 1e20 {
        Ok(x)
    } else {
        Err(invalid("GSKRM · float"))
    }
}
fn array<T>(
    b: &[u8],
    size: usize,
    max: usize,
    parse: impl Fn(&[u8], usize) -> io::Result<T>,
) -> io::Result<Vec<T>> {
    let n = word(b, 0)? as usize;
    if n > max {
        return Err(invalid("GSKRM · count"));
    }
    (0..n).map(|i| parse(b, 2 + size * i)).collect()
}
fn string(b: &[u8], at: usize, skip: usize) -> io::Result<String> {
    let n = word(b, at)? as usize;
    if n < skip || n > 1024 {
        return Err(invalid("GSKRM · text length"));
    }
    let bytes = b
        .get(at + 2 + skip..at + 2 + n)
        .ok_or_else(|| invalid("GSKRM · text"))?;
    let text = bytes.split(|&v| v == 0).next().unwrap_or_default();
    let value = match std::str::from_utf8(text) {
        Ok(x) => x.to_owned(),
        Err(_) => encoding_rs::GBK.decode(text).0.into_owned(),
    };
    Ok(value.trim().chars().filter(|c| !c.is_control()).collect())
}
fn alarm_item(b: &[u8], history: bool) -> io::Result<AlarmItem> {
    let i = if history { 4 } else { 0 };
    Ok(AlarmItem {
        number: num(b, 0)?,
        warning: part::<1>(b, i + 4)?[0] != 0,
        message: string(b, i + 6, 0)?,
        epoch: if history { Some(num(b, 4)?) } else { None },
    })
}

// One request at a time, paced from the start of the preceding request.
// Time spent waiting for the controller counts towards that interval.
const REQUEST_SPACING: Duration = Duration::from_millis(15);

impl Field {
    // A fast pass always reads absolute position, actual feed and spindle.
    // Spread secondary queries across ten passes on the same connection.
    fn slot(self) -> Option<u8> {
        Some(match self {
            State | Mode | Emergency => 0,
            Program | Running | Line | Block => 1,
            Alarms | Alarm(_) => 2,
            Position(1) | Units => 3,
            Position(2) | Rate(0) => 4,
            Position(3) | Rate(3) => 5,
            G | M => 6,
            Rate(2) | Rate(5) | Rate(6) => 7,
            Tool | Group | Main => 8,
            Rate(7) | Rate(8) | Parts => 9,
            _ => return None,
        })
    }

    fn reuse_for(self) -> Option<Duration> {
        match self {
            Names | Precision | OffsetCount | Groups | PitchCount => Some(Duration::from_secs(30)),
            Runtime | Cutting | Files | LogCount | Access => Some(Duration::from_secs(4)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PanelData {
    pub mode: u32,
    pub state: u32,
    pub x: [u8; 128],
    pub y: [u8; 128],
}
impl Monitor {
    pub fn plc_k(&mut self, reader: &mut Reader, cancel: &impl Fn() -> bool) -> io::Result<[u8; 80]> {
        plc_values(&self.fetch(reader, PlcK, cancel)?, u16::from(b'K'), 0)
    }

    // 980MDi echoes ASCII X and Y as u16, start and byte count. Ignore the
    // extra trailing byte observed after PLC data, never pad missing bits.
    pub fn panel(
        &mut self,
        reader: &mut Reader,
        cancel: &impl Fn() -> bool,
    ) -> io::Result<PanelData> {
        let mode = num(&self.fetch(reader, Mode, cancel)?, 0)?;
        let state = num(&self.fetch(reader, State, cancel)?, 0)?;
        let mut read = |bank: u8| {
            let ty = u16::from(bank);
            let b = self.fetch(reader, PanelBank(ty), cancel)?;
            plc_values(&b, ty, 0)
        };
        Ok(PanelData {
            mode,
            state,
            x: read(b'X')?,
            y: read(b'Y')?,
        })
    }
}

/// One monitor per connection. F5 and new connections start with empty caches.
#[derive(Default)]
pub struct Monitor {
    unsupported: HashMap<Field, String>,
    cached: HashMap<Field, (Instant, Vec<u8>)>,
    last_request: Option<Instant>,
    fast_slot: Option<u8>,
}
impl Monitor {
    pub fn next_pass(&mut self, fast: bool) {
        let next = if fast {
            Some(self.fast_slot.map_or(0, |n| (n + 1) % 10))
        } else {
            None
        };
        if fast || self.fast_slot.is_some() {
            self.cached
                .retain(|field, _| field.slot().is_none() || (fast && field.slot() != next));
        }
        self.fast_slot = next;
    }
    fn fetch(
        &mut self,
        reader: &mut Reader,
        f: Field,
        cancel: &impl Fn() -> bool,
    ) -> io::Result<Vec<u8>> {
        if let Some(t) = self.last_request {
            let wait = REQUEST_SPACING.saturating_sub(t.elapsed());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        if cancel() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if reader.failed {
            return Err(invalid(crate::i18n::tr("Сеанс GSKRM завершён")));
        }
        let _turn=crate::device::enter(reader.ip);
        if cancel(){return Err(io::ErrorKind::Interrupted.into());}
        self.last_request = Some(Instant::now());
        let res = exchange(&mut reader.socket, Query::Observe(f));
        if res.as_ref().is_err_and(|e| {
            !matches!(
                e.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
            )
        }) {
            reader.failed = true;
        }
        res
    }
    fn read_field<T>(
        &mut self,
        reader: &mut Reader,
        field: Field,
        cancel: &impl Fn() -> bool,
        unavailable: &mut Vec<(Field, String)>,
        parse: impl FnOnce(&[u8]) -> io::Result<T>,
    ) -> io::Result<Option<T>> {
        if let Some(reason) = self.unsupported.get(&field) {
            unavailable.push((field, reason.clone()));
            return Ok(None);
        }
        if let Some((expires, bytes)) = self.cached.get(&field)
            && Instant::now() < *expires
        {
            // Only successfully parsed replies enter this session's cache.
            return parse(bytes).map(Some);
        }
        let bytes = match self.fetch(reader, field, cancel) {
            Ok(bytes) => bytes,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
                ) =>
            {
                let reason = e.to_string();
                if e.kind() == io::ErrorKind::Unsupported {
                    self.unsupported.insert(field, reason.clone());
                }
                unavailable.push((field, reason));
                return Ok(None);
            }
            Err(e) => return Err(io::Error::new(e.kind(), format!("{field:?} · {e}"))),
        };
        match parse(&bytes) {
            Ok(value) => {
                if let Some(ttl) = field.reuse_for().or_else(|| {
                    (self.fast_slot.is_some() && field.slot().is_some())
                        .then_some(Duration::from_secs(2))
                }) {
                    self.cached.insert(field, (Instant::now() + ttl, bytes));
                }
                Ok(Some(value))
            }
            Err(e) => {
                unavailable.push((field, e.to_string()));
                Ok(None)
            }
        }
    }

    pub fn work_offset(
        &mut self,
        reader: &mut Reader,
        row: u8,
        axis: u8,
        cancel: &impl Fn() -> bool,
    ) -> io::Result<Option<f32>> {
        let mut missing = Vec::new();
        Ok(self
            .read_field(reader, Work(row, axis), cancel, &mut missing, super::value)?
            .flatten())
    }
    pub fn snapshot(
        &mut self,
        reader: &mut Reader,
        history: bool,
        cancel: impl Fn() -> bool,
        mut progress: impl FnMut(u32, u32),
    ) -> io::Result<Snapshot> {
        if history {
            self.fast_slot = None;
            self.cached.clear();
        }
        let mut s = Snapshot {
            model: reader.model.clone(),
            ..Default::default()
        };
        macro_rules! read {
            ($f:expr,$parse:expr) => {
                self.read_field(reader, $f, &cancel, &mut s.unavailable, $parse)?
            };
        }
        let uint = |b: &[u8]| num(b, 0);
        let name = |b: &[u8]| string(b, 0, 0);
        s.mode = read!(Mode, uint);
        s.state = read!(State, uint);
        if s.mode.is_none() && s.state.is_none() {
            return Err(invalid(
                s.unavailable
                    .iter()
                    .map(|(f, e)| format!("{f:?} · {e}"))
                    .collect::<Vec<_>>()
                    .join(" · "),
            ));
        }
        s.emergency = read!(Emergency, uint);
        s.alarms = read!(Alarms, |b: &[u8]| num(b, 0)
            .and_then(|a| num(b, 4).map(|w| (a, w))));
        if let Some((a, w)) = s.alarms {
            for i in 0..a.saturating_add(w).min(12) {
                if let Some(item) = read!(Alarm(i), |b: &[u8]| alarm_item(b, false)) {
                    s.messages.push(item)
                } else {
                    break;
                }
            }
        }
        if let Some((line, program)) = read!(Program, |b: &[u8]| num(b, 2)
            .and_then(|v| string(b, 0, 4).map(|p| (v, p))))
        {
            s.program = Some(program);
            s.line = Some(line);
        } else {
            s.program = read!(Running, name);
            s.line = read!(Line, uint);
        }
        s.main = read!(Main, name);
        s.block = read!(Block, uint);
        s.tool = read!(Tool, |b: &[u8]| word(b, 0)
            .and_then(|t| word(b, 2).map(|h| (t, h))));
        s.axes = read!(Names, |b: &[u8]| array(b, 1, 16, |bytes, i| part::<1>(
            bytes, i
        )
        .map(|a| a[0])))
        .unwrap_or_default();
        s.units = read!(Units, |b: &[u8]| array(b, 4, 16, num)).unwrap_or_default();
        s.precision = read!(Precision, uint)
            .filter(|n| *n <= 7)
            .map(|n| n as usize);
        for k in 0..4 {
            s.coord[k] =
                read!(Position(k as u8), |b: &[u8]| array(b, 4, 16, real)).unwrap_or_default();
        }
        for k in 0..9 {
            s.rates[k] = read!(Rate(k as u8), |b: &[u8]| real(b, 0));
        }
        s.g = read!(G, |b: &[u8]| array(b, 2, 64, word)).unwrap_or_default();
        s.m = read!(M, |b: &[u8]| array(b, 2, 64, word)).unwrap_or_default();
        s.parts = read!(Parts, uint);
        s.runtime = read!(Runtime, uint);
        s.cutting = read!(Cutting, uint);
        s.offsets = read!(OffsetCount, uint);
        s.group = read!(Group, |b: &[u8]| word(b, 0));
        s.groups = read!(Groups, uint);
        s.access = read!(Access, |b: &[u8]| part::<1>(b, 0).map(|a| a[0]));
        s.files = read!(Files, uint);
        s.pitch_count = read!(PitchCount, uint);
        s.log_count = read!(LogCount, uint);
        if history {
            let total = s.log_count.ok_or_else(|| invalid("GSKRM · LogCount"))?;
            progress(0, total);
            for i in 0..total {
                if let Some(item) = read!(Log(i), |b: &[u8]| alarm_item(b, true)) {
                    s.log.push(item);
                    if (i + 1) % 10 == 0 || i + 1 == total {
                        progress(i + 1, total)
                    }
                } else {
                    break;
                }
            }
        }
        Ok(s)
    }
}

impl Monitor {
    pub fn tool_count(&mut self, reader: &mut Reader, life: bool, cancel: &impl Fn() -> bool) -> io::Result<u16> {
        let field = if life { ToolsPerGroup } else { OffsetCount };
        let count = num(&self.fetch(reader, field, cancel)?, 0)?;
        u16::try_from(count).map_err(|_| invalid("GSKRM · tool count"))
    }

    /// Some 980MDi controllers report 33 slots but only accept H/D 1..=32.
    /// Keep a valid final row on inclusive controllers. Only a rejected first
    /// column at the upper boundary can end an otherwise complete table.
    pub fn offset_row(
        &mut self,
        reader: &mut Reader,
        number: u16,
        last_in_table: bool,
        cancel: &impl Fn() -> bool,
    ) -> Result<Option<Vec<String>>, String> {
        let mut values = Vec::with_capacity(4);
        for col in 0..4 {
            let field = Offset(number, col);
            match self.detail(reader, field, cancel) {
                Ok(value) => values.push(value),
                Err(e) if last_in_table && number > 1 && col == 0
                    && matches!(e.get_ref().and_then(|err| err.downcast_ref::<super::ObservationError>()),
                                Some(super::ObservationError(4))) => return Ok(None),
                Err(e) => return Err(format!("{field:?} · {e}")),
            }
        }
        Ok(Some(values))
    }

    /// Explicit, one-off reads for the details page. Raw controller units, no
    /// assumed scaling or conversion of PLC address types.
    pub fn detail(
        &mut self,
        reader: &mut Reader,
        f: Field,
        cancel: impl Fn() -> bool,
    ) -> io::Result<String> {
        let b = self.fetch(reader, f, &cancel)?;
        match f {
            Plc(ty, addr) => {
                let [n] = plc_values(&b, ty, addr)?;
                Ok(format!("{n:08b}  ·  0x{n:02X}  ·  {n}"))
            }
            GroupLife(_) => Ok(format!("{}  ·  unit {}", num(&b, 2)?, word(&b, 0)?)),
            Used(..) => Ok(num(&b, 0)?.to_string()),
            ToolState(..) => Ok(part::<1>(&b, 0)?[0].to_string()),
            Offset(..) => Ok(real(&b, 0)?.to_string()),
            Param(..) | Pitch(_) => Ok((num(&b, 0)? as i32).to_string()),
            Diagnostic(..) => Ok(format!(
                "{}  ·  0x{:08X}{:08X}",
                num(&b, 0)? as i32,
                num(&b, 4)?,
                num(&b, 0)?
            )),
            _ => Err(invalid("GSKRM · field")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mdi_replies_ignore_trailing_bytes() {
        let line = b"\x0a\0\x01\0\0\0O1006\0\0\0\x5e\0\x62";
        assert_eq!(num(line, 2).unwrap(), 1);
        assert_eq!(string(line, 0, 4).unwrap(), "O1006");
        let p = b"\x04\x00\x0c\x02\x20\x42\x0c\x02\x8c\x42\x7d\x7f\x85\x43\x5e\x00\x62\x00\x32";
        let a = array(p, 4, 16, real).unwrap();
        assert_eq!(a.len(), 4);
        assert!((a[0] - 40.002).abs() < 0.001);
        assert!(array(&p[..17], 4, 16, real).is_err());
        assert_eq!(num(&[0x1a, 3, 0, 0, 0x39], 0).unwrap(), 794);
        assert_eq!(real(&[0, 0, 0xc8, 0x42, 0x39], 0).unwrap(), 100.);
        assert_eq!(array(&[1, 0, 30, 0, 15], 2, 5, word).unwrap(), [30]);
        assert!(string(&[0xff, 0xff], 0, 0).is_err());
        assert!(real(&f32::NAN.to_le_bytes(), 0).is_err());
        assert!(array(&[0xff, 0xff], 4, 16, real).is_err());
    }
    #[test]
    fn panel_block_checks_every_echo_and_length() {
        let mut bytes = vec![89, 0, 18, 0, 12, 0];
        bytes.extend([1, 0, 10, 0, 2, 128, 0, 7, 2, 0, 0, 0, 0x39]);
        assert_eq!(plc_values::<12>(&bytes, 89, 18).unwrap()[5], 128);
        assert!(plc_values::<12>(&bytes, 88, 18).is_err());
        assert!(plc_values::<12>(&bytes, 89, 19).is_err());
        assert!(plc_values::<12>(&bytes[..17], 89, 18).is_err());
        bytes[4] = 11;
        assert!(plc_values::<12>(&bytes, 89, 18).is_err());
        assert!(PanelBank(90).payload().is_err());
    }
    #[test]
    fn read_packets() {
        for (row, axis, id) in [(0, 0, 5221), (1, 2, 5243), (5, 4, 5325)] {
            assert_eq!(
                Query::Observe(Work(row, axis)).packet().unwrap(),
                Query::Variable(id).packet().unwrap()
            );
        }
        assert!(Work(6, 0).payload().is_err());
        assert!(Work(0, 5).payload().is_err());
        for (f, data) in [
            (Mode, vec![0x10, 0]),
            (Rate(4), vec![0x1a, 4, 0, 0]),
            (Position(2), vec![0x15, 0, 2]),
            (Alarms, vec![0x81]),
            (Program, vec![0xaa, 0]),
        ] {
            let bytes = Query::Observe(f).packet().unwrap();
            assert_eq!(bytes.len(), bytes[2] as usize + 6);
            assert_eq!(bytes[12..bytes.len() - 2], data);
        }
        assert!(Rate(9).payload().is_err());
        assert!(Position(4).payload().is_err());
        assert!(Offset(1, 4).payload().is_err());
        assert_eq!(
            Offset(0x123, 3).payload().unwrap(),
            [0x41, 0, 0x23, 1, 1, 1]
        );
    }
    #[test]
    fn alarm_formats() {
        let log = alarm_item(
            &[0x23, 1, 0, 0, 4, 3, 2, 1, 1, 0, 4, 0, b'A', b'B', b'C', 0],
            true,
        )
        .unwrap();
        assert_eq!(log.number, 291);
        assert_eq!(log.epoch, Some(0x01020304));
        assert!(log.warning);
        assert_eq!(log.message, "ABC");
        assert!(alarm_item(&[0; 7], false).is_err());
    }
}
