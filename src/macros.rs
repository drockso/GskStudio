use crate::{Dialog, Msg, Page, Studio, gskrm, tr};
use iced::{Task, futures::channel::mpsc};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub fn ids(first: u16, last: u16) -> impl Iterator<Item = u16> {
    gskrm::BANKS
        .iter()
        .flat_map(move |&(lo, hi)| first.max(lo)..=last.min(hi))
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Range,
    All,
    System,
}

pub fn visible(v: Option<f32>, hide_empty: bool) -> bool {
    !hide_empty || v.is_some()
}

#[derive(Default)]
struct Job {
    stop: Arc<AtomicBool>,
    progress: Option<(u64, mpsc::UnboundedSender<Msg>)>,
}
impl Job {
    fn check(&self) -> io::Result<()> {
        if self.stop.load(Ordering::Relaxed)
            || self.progress.as_ref().is_some_and(|(_, tx)| tx.is_closed())
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }
    fn report(&self, chunk: &[Result<Option<f32>, String>]) {
        if let Some((id, tx)) = &self.progress {
            let _ = tx.unbounded_send(Msg::Macro(Event::Progress(*id, chunk.to_vec())));
        }
    }
}

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

type Values = Vec<Result<Option<f32>, String>>;
#[derive(Debug, Clone)]
pub enum Event {
    Scope(Mode),
    Hide(bool),
    Cancel,
    Progress(u64, Values),
    Protocol(bool),
    From(String),
    To(String),
    Guide,
    Read,
    Done(u64, Result<(String, Values), String>),
}
pub struct Panel {
    pub from: String,
    pub to: String,
    pub mode: Mode,
    pub hide_empty: bool,
    pub partial: Values,
    stop: Arc<AtomicBool>,
    pub guide: bool,
    pub busy: bool,
    pub result: Option<Result<(String, Values), String>>,
    generation: u64,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            from: "500".into(),
            to: "524".into(),
            mode: Mode::Range,
            hide_empty: false,
            partial: vec![],
            stop: Arc::default(),
            guide: false,
            busy: false,
            result: None,
            generation: 0,
        }
    }
}
impl Panel {
    pub fn invalidate(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.partial.clear();
        self.result = None;
        self.generation = self.generation.wrapping_add(1);
        self.busy = false;
    }
    pub fn range(&self, mb: bool) -> Option<(u16, u16)> {
        match self.mode {
            Mode::All => return Some((100, if mb { 999 } else { 5325 })),
            Mode::System => return (!mb).then_some((1000, 5325)),
            Mode::Range => (),
        }
        let first = self
            .from
            .trim()
            .trim_start_matches('#')
            .parse::<u16>()
            .ok()?;
        let last = self.to.trim().trim_start_matches('#').parse::<u16>().ok()?;
        (first <= last
            && (!mb || last < 1000)
            && ids(first, last).next().is_some()
            && first >= 100
            && last <= 5325)
            .then_some((first, last))
    }
}
impl Studio {
    pub fn macro_event(&mut self, e: Event) -> Task<Msg> {
        let panel = &mut self.macros;
        match e {
            Event::Progress(id, chunk) => {
                if panel.busy && panel.generation == id {
                    panel.partial.extend(chunk);
                }
            }
            Event::Done(id, result) => {
                if panel.busy && panel.generation == id {
                    panel.busy = false;
                    if result.is_ok() {
                        panel.partial.clear();
                    }
                    panel.result = Some(result);
                }
            }
            _ if self.page != Page::Macros || self.modal != Dialog::None || self.busy.is_some() => {
                ()
            }
            Event::Guide => {
                panel.guide = !panel.guide;
                return crate::scroll("macro-table", 0.);
            }
            Event::Cancel => panel.invalidate(),
            Event::Hide(on) => {
                panel.hide_empty = on;
                return crate::scroll("macro-table", 0.);
            }
            _ if panel.busy => (),
            Event::Scope(mode) => {
                if panel.mode != mode {
                    panel.invalidate();
                    panel.mode = mode;
                }
            }
            Event::Protocol(use_mb) => {
                if self.lib.macro_modbus != use_mb {
                    panel.invalidate();
                    if use_mb && panel.mode == Mode::System {
                        panel.mode = Mode::Range;
                    }
                    self.lib.macro_modbus = use_mb;
                    self.save();
                }
            }
            Event::From(s) => {
                panel.invalidate();
                panel.from = s;
            }
            Event::To(s) => {
                panel.invalidate();
                panel.to = s;
            }
            Event::Read => {
                let Some((first, last)) = panel.range(self.lib.macro_modbus) else {
                    return Task::none();
                };
                let ip = match crate::library::config(&self.lib.net) {
                    Ok(c) => c.address,
                    Err(e) => {
                        panel.result = Some(Err(e));
                        return Task::none();
                    }
                };
                panel.invalidate();
                panel.busy = true;
                let id = panel.generation;
                let mb = self.lib.macro_modbus;
                panel.stop = Arc::default();
                let (tx, rx) = mpsc::unbounded();
                let job = Job {
                    stop: panel.stop.clone(),
                    progress: Some((id, tx.clone())),
                };
                crate::i18n::spawn_localized(move || {
                    let result = if mb {
                        modbus(ip, first, last, &job)
                    } else {
                        rm(ip, first, last, &job)
                    };
                    let result = result
                        .map(|(model, values)| {
                            (
                                format!(
                                    "{}  ·  {}",
                                    model,
                                    chrono::Local::now().format("%H:%M:%S")
                                ),
                                values,
                            )
                        })
                        .map_err(|e| e.to_string());
                    let _ = tx.unbounded_send(Msg::Macro(Event::Done(id, result)));
                });
                return Task::batch([crate::scroll("macro-table", 0.), Task::stream(rx)]);
            }
        }
        Task::none()
    }
}
fn rm(ip: Ipv4Addr, first: u16, last: u16, job: &Job) -> io::Result<(String, Values)> {
    let mut r = gskrm::Reader::connect(ip)?;
    let data = read_range(first, last, job, |n| r.variable(n))?;
    Ok((r.model, data))
}

// No pipelining: replies do not carry the variable number. Budget the time
// between request starts, so a slow reply already counts toward the interval.
fn read_range(
    first: u16,
    last: u16,
    job: &Job,
    mut read: impl FnMut(u16) -> io::Result<Option<f32>>,
) -> io::Result<Values> {
    use std::time::Instant;
    let mut data = Vec::new();
    let mut spacing = Duration::from_millis(10);
    let mut next = Instant::now();
    let mut last_update = next;
    let mut sent = 0;
    for n in ids(first, last) {
        let mut retries = 0;
        let result = loop {
            job.check()?;
            if let Some(wait) = next.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
            job.check()?;
            next = Instant::now() + spacing;
            match read(n) {
                Ok(v) => break Ok(v),
                Err(e) if e.kind() == io::ErrorKind::Unsupported => break Err(e.to_string()),
                Err(e) if e.kind() == io::ErrorKind::ResourceBusy && retries < 2 => {
                    retries += 1;
                    spacing = Duration::from_millis(80);
                    next = Instant::now() + spacing;
                }
                Err(e) => {
                    if sent < data.len() {
                        job.report(&data[sent..]);
                    }
                    return Err(io::Error::new(e.kind(), format!("#{n} · {e}")));
                }
            }
        };
        data.push(result);
        if sent == 0 || last_update.elapsed() >= Duration::from_millis(70) {
            job.report(&data[sent..]);
            sent = data.len();
            last_update = Instant::now();
        }
    }
    if sent < data.len() {
        job.report(&data[sent..]);
    }
    Ok(data)
}
fn invalid(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}

// FC03 only. Register numbers in the GSK table start at 1.
pub(crate) fn registers(s: &mut (impl Read + Write), tid: u8, address: u16, count: u8) -> io::Result<Vec<u8>> {
    let [hi, lo] = address.to_be_bytes();
    s.write_all(&[0, tid, 0, 0, 0, 6, 1, 3, hi, lo, 0, count])?;
    let mut h = [0; 9];
    s.read_exact(&mut h)?;
    if h[..5] != [0, tid, 0, 0, 0] || h[6] != 1 {
        return Err(invalid("Modbus TCP · MBAP"));
    }
    if h[5] == 3 && h[7] == 0x83 {
        return Err(invalid(format!("Modbus FC03 · 0x{:02X}", h[8])));
    }
    if h[5] != 3 + 2 * count || h[7] != 3 || h[8] != 2 * count {
        return Err(invalid("Modbus TCP · FC03"));
    }
    let mut data = vec![0; 2 * count as usize];
    s.read_exact(&mut data)?;
    Ok(data)
}
fn modbus(ip: Ipv4Addr, first: u16, last: u16, job: &Job) -> io::Result<(String, Values)> {
    let _turn=crate::device::enter(ip);
    job.check()?;
    let mut s = modbus_connection(ip)?;
    read_modbus(&mut s, first, last, job)
}
pub(crate) fn modbus_connection(ip: Ipv4Addr) -> io::Result<TcpStream> {
    let timeout = Duration::from_secs(3);
    if ip.is_multicast() || ip.is_broadcast() || ip.is_unspecified() {
        return Err(invalid("IPv4"));
    }
    let s = TcpStream::connect_timeout(&SocketAddr::from((ip, 502)), timeout)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    Ok(s)
}
fn read_modbus(
    s: &mut (impl Read + Write),
    first: u16,
    last: u16,
    job: &Job,
) -> io::Result<(String, Values)> {
    if last > 999 || first < 100 || ids(first, last).next().is_none() {
        return Err(invalid("Modbus FC03 · #100–199 / #500–999"));
    }
    let name = registers(s, 1, 63000, 9)?;
    let model = gskrm::model_name(&name)?;
    let mut values = Vec::new();
    let mut tid = 1;
    // Keep requests within the block size tested on the 980MDi. Never span the gap.
    for (lo, hi) in [(first, last.min(199)), (first.max(500), last)] {
        for start in (lo..=hi).step_by(25) {
            job.check()?;
            tid += 1;
            let count = (hi - start + 1).min(25);
            let data = registers(s, tid, 54000 + start * 2, (count * 2) as u8).map_err(|e| {
                io::Error::new(e.kind(), format!("#{start}–#{} · {e}", start + count - 1))
            })?;
            for (offset, b) in data.chunks_exact(4).enumerate() {
                let v = f32::from_be_bytes([b[2], b[3], b[0], b[1]]);
                if !v.is_finite() {
                    return Err(invalid(format!(
                        "#{} · {}",
                        start as usize + offset,
                        tr("Неизвестный формат")
                    )));
                }
                // GSK980MDi Modbus empty marker. Match the exact f32, not a threshold.
                values.push(Ok((v != 1.0e30_f32).then_some(v)));
            }
            job.report(&values[values.len() - count as usize..]);
        }
    }
    Ok((model, values))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rm_busy_retries_same_id_without_shifting_results() {
        let mut seen = Vec::new();
        let data = read_range(199, 501, &Job::default(), |id| {
            seen.push(id);
            match seen.len() {
                1 => Err(io::ErrorKind::ResourceBusy.into()),
                2 => Ok(Some(0.)),
                3 => Err(io::ErrorKind::Unsupported.into()),
                _ => Ok(None),
            }
        })
        .unwrap();
        assert_eq!(seen, [199, 199, 500, 501]);
        assert_eq!(data.len(), 3);
        assert_eq!(data[0], Ok(Some(0.)));
        assert!(data[1].is_err());
        assert_eq!(data[2], Ok(None));
    }

    #[test]
    fn rm_cancel_does_not_read_next_variable() {
        let job = Job::default();
        let err = read_range(500, 524, &job, |n| {
            assert_eq!(n, 500);
            job.stop.store(true, Ordering::Relaxed);
            Ok(None)
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    }

    #[derive(Default)]
    struct Sim {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Sim {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(2);
            self.input.read(&mut buf[..n])
        }
    }
    impl Write for Sim {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.output.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn sim() -> Sim {
        let mut data = vec![0, 1, 0, 0, 0, 21, 1, 3, 18];
        data.extend(b"GSK980MDi");
        data.resize(27, 0);
        data.extend([
            0, 2, 0, 0, 0, 15, 1, 3, 12, 0x04, 0x19, 0x40, 0x3e, 0xa9, 0xfc, 0x40, 0x3d, 0xd7,
            0x0a, 0x40, 0x3d,
        ]);
        Sim {
            input: io::Cursor::new(data),
            ..Sim::default()
        }
    }
    #[test]
    fn modbus_empty_marker_and_filters() {
        let mut s = sim();
        // 1e30, zero, and the next larger representable f32 (low register first).
        s.input.get_mut()[36..]
            .copy_from_slice(&[0xf2, 0xca, 0x71, 0x49, 0, 0, 0, 0, 0xf2, 0xcb, 0x71, 0x49]);
        let (_, v) = read_modbus(&mut s, 525, 527, &Job::default()).unwrap();
        assert_eq!(
            v,
            [Ok(None), Ok(Some(0.)), Ok(Some(f32::from_bits(0x7149f2cb)))]
        );
        assert!(!visible(None, true));
        assert!(visible(None, false));
        assert!(visible(Some(0.), true));
        assert!(visible(Some(0.), false));
        assert!(visible(Some(-1.), true));
    }
    #[test]
    fn mdi_registers() {
        let mut s = sim();
        let (model, values) = read_modbus(&mut s, 500, 502, &Job::default()).unwrap();
        assert_eq!(model, "GSK980MDi");
        assert_eq!(
            values,
            [Ok(Some(2.969)), Ok(Some(2.9635)), Ok(Some(2.96625))]
        );
        assert_eq!(
            s.output,
            [
                0, 1, 0, 0, 0, 6, 1, 3, 0xf6, 0x18, 0, 9, 0, 2, 0, 0, 0, 6, 1, 3, 0xd6, 0xd8, 0, 6
            ]
        );
    }
    #[test]
    fn reject_other_model_and_bad_replies() {
        for pos in [0, 5, 6, 7, 8, 15, 28, 32, 34, 35] {
            let mut s = sim();
            s.input.get_mut()[pos] ^= 1;
            assert!(read_modbus(&mut s, 500, 502, &Job::default()).is_err());
            if pos < 27 {
                assert_eq!(s.output.len(), 12);
            }
        }
        let mut s = sim();
        s.input.get_mut().pop();
        assert!(read_modbus(&mut s, 500, 502, &Job::default()).is_err());
        let mut s = sim();
        s.input.get_mut()[32..36].copy_from_slice(&[3, 1, 0x83, 2]);
        assert!(
            read_modbus(&mut s, 500, 502, &Job::default())
                .unwrap_err()
                .to_string()
                .contains("0x02")
        );
    }
    #[test]
    fn all_variables() {
        let p = Panel {
            mode: Mode::All,
            ..Panel::default()
        };
        assert_eq!(ids(100, 999).count(), 600);
        assert_eq!(p.range(true), Some((100, 999)));
        assert_eq!(p.range(false), Some((100, 5325)));
        let sys = ids(1000, 5325).collect::<Vec<_>>();
        assert!(sys.windows(2).all(|a| a[0] < a[1]));
        assert!(sys.contains(&3901) && sys.contains(&5021) && !sys.contains(&4004));
        let p = Panel {
            mode: Mode::System,
            ..Panel::default()
        };
        assert_eq!(p.range(true), None);
        assert_eq!(p.range(false), Some((1000, 5325)));
        assert_eq!(ids(198, 501).collect::<Vec<_>>(), [198, 199, 500, 501]);
        let mut s = sim();
        assert!(read_modbus(&mut s, 1000, 1015, &Job::default()).is_err());
        assert!(s.output.is_empty());
        let data = s.input.get_mut();
        data.truncate(27);
        for id in 2..=25 {
            data.extend([0, id, 0, 0, 0, 103, 1, 3, 100]);
            data.extend([0; 100]);
        }
        let (_, v) = read_modbus(&mut s, 100, 999, &Job::default()).unwrap();
        assert_eq!(v.len(), 600);
        let mut queried = vec![];
        for packet in s.output[12..].chunks_exact(12) {
            assert_eq!(packet[7], 3);
            let n = (u16::from_be_bytes([packet[8], packet[9]]) - 54000) / 2;
            queried.extend(n..n + packet[11] as u16 / 2);
        }
        assert_eq!(queried, ids(100, 999).collect::<Vec<_>>());
        let job = Job::default();
        job.stop.store(true, Ordering::Relaxed);
        assert!(read_modbus(&mut sim(), 100, 999, &job).is_err());
    }
    #[test]
    fn ranges_and_settings() {
        let mut p = Panel::default();
        assert_eq!(p.range(true), Some((500, 524)));
        for (a, b, ok) in [
            (0, 1, false),
            (100, 149, true),
            (100, 150, true),
            (198, 501, true),
            (500, 999, true),
            (198, 200, true),
            (500, 499, false),
            (999, 999, true),
            (999, 1000, false),
            (1000, 5325, false),
            (1016, 1031, false),
            (5326, 5326, false),
        ] {
            p.from = format!("#{a}");
            p.to = b.to_string();
            assert_eq!(p.range(true).is_some(), ok)
        }
        let json = r#"{"net":["127.0.0.1","6000","0"],"folders":[],"stars":[],"history":[]}"#;
        let mut lib: crate::library::Library = serde_json::from_str(json).unwrap();
        assert!(!lib.macro_modbus);
        lib.macro_modbus = true;
        assert!(
            serde_json::from_value::<crate::library::Library>(serde_json::to_value(lib).unwrap())
                .unwrap()
                .macro_modbus
        );
    }
}
