use super::*;
use std::io::{self, Read, Write};
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bank {
    #[default]
    K,
    D,
    T,
    C,
}

impl Bank {
    pub const ALL: [Self; 4] = [Self::K, Self::D, Self::T, Self::C];
    pub fn code(self) -> &'static str {
        match self {
            Self::K => "K",
            Self::D => "D",
            Self::T => "T",
            Self::C => "C",
        }
    }
    // Limit this view to the 980MDi parameter screen's index ranges.
    // The Modbus table names T and C, without guaranteeing DT/DC presets.
    pub fn last(self) -> u16 {
        match self {
            Self::K => 79,
            Self::D => 999,
            Self::T | Self::C => 199,
        }
    }
    pub fn source(self) -> &'static str {
        if self == Self::K {
            "GSKRM"
        } else {
            "Modbus TCP"
        }
    }
    pub fn address(self, n: u16) -> String {
        let width = if matches!(self, Self::T | Self::C) {
            3
        } else {
            4
        };
        format!("{}{n:0width$}", self.code())
    }
    pub fn read(
        self,
        ip: Ipv4Addr,
        model: Model,
        first: u16,
        last: u16,
        cancel: impl Fn() -> bool,
    ) -> Result<Vec<i32>, String> {
        if model != Model::Mdi {
            return Err(format!("PLC · {model} · GSK980MDi"));
        }
        if first > last || last > self.last() {
            return Err(format!(
                "PLC · {}–{}",
                self.address(0),
                self.address(self.last())
            ));
        }
        if cancel() {
            return Err(tr("Операция отменена").into());
        }
        if self == Self::K {
            let mut reader = gskrm::Reader::connect(ip).map_err(|e| e.to_string())?;
            let data = gskrm::telemetry::Monitor::default()
                .plc_k(&mut reader, &cancel)
                .map_err(|e| e.to_string())?;
            return Ok(data[first as usize..=last as usize]
                .iter()
                .copied()
                .map(i32::from)
                .collect());
        }
        let _turn = crate::device::enter(ip);
        if cancel() {
            return Err(tr("Операция отменена").into());
        }
        let mut stream = macros::modbus_connection(ip).map_err(|e| format!("{ip}:502 · {e}"))?;
        self.read_words(&mut stream, first, last, &cancel)
            .map_err(|e| e.to_string())
    }
    fn read_words(
        self,
        s: &mut (impl Read + Write),
        first: u16,
        last: u16,
        cancel: &impl Fn() -> bool,
    ) -> io::Result<Vec<i32>> {
        let base = match self {
            Self::D => 0,
            Self::T => 20000,
            Self::C => 21000,
            Self::K => return Err(io::ErrorKind::InvalidInput.into()),
        };
        gskrm::model_name(&macros::registers(s, 1, 63000, 9)?)?;
        let mut result = Vec::new();
        for (i, n) in (first..=last).step_by(25).enumerate() {
            if cancel() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let count = (last - n + 1).min(25);
            let block = macros::registers(s, 2 + i as u8, base + 2 * n, (count * 2) as u8)
                .map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!("{}–{} · {e}", self.address(n), self.address(n + count - 1)),
                    )
                })?;
            // Each pair uses the same low-word-first layout as the macro table.
            result.extend(
                block
                    .chunks_exact(4)
                    .map(|p| i32::from_be_bytes([p[2], p[3], p[0], p[1]])),
            );
        }
        Ok(result)
    }
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub values: Vec<i32>,
    pub at: String,
    pub ladder: Option<Result<crate::ld2::Ladder, String>>,
}

impl Bank {
    pub fn sample(
        self,
        cfg: gsk::client::Config,
        model: Model,
        first: u16,
        last: u16,
        cancel: impl Fn() -> bool,
    ) -> Result<Sample, String> {
        let values = self.read(cfg.address, model, first, last, &cancel)?;
        let at = library::now();
        if cancel() {
            return Err(tr("Операция отменена").into());
        }
        // A missing file service must never turn valid GSKRM data into zeros
        // or silently reuse annotations from an earlier read.
        let ladder = (self == Self::K).then(|| crate::ld2::active(cfg));
        if cancel() {
            return Err(tr("Операция отменена").into());
        }
        Ok(Sample { values, at, ladder })
    }
}

#[derive(Default)]
pub struct Panel {
    pub bank: Bank,
    pub samples: [Option<Sample>; 4],
    pub expanded: HashMap<u16, bool>,
    pub error: Option<String>,
    pub query: String,
    pub nonzero: bool,
    pub page: usize,
}

#[derive(Clone, Debug)]
pub enum Event {
    Bank(Bank),
    Query(String),
    Expand(u16, bool),
    Edit(u16, u8),
    Confirm,
    Written(Result<changes::Entry, String>),
    Nonzero,
    Page(usize),
    Read,
    Done(Bank, Result<Sample, String>),
}
impl Studio {
    pub fn plc_event(&mut self, e: Event) -> Task<Msg> {
        let p = &mut self.workspace.plc;
        match e {
            Event::Confirm
                if self.page == Page::Plc
                    && self.busy.is_none()
                    && !self.headless
                    && p.bank == Bank::K =>
            {
                let Dialog::PlcWrite(n, bit, old, opened) = self.modal else {
                    return Task::none();
                };
                let model = self.lib.model;
                let Ok(cfg) = config(&self.lib.net) else {
                    return Task::none();
                };
                let flag = cfg.cancelled;
                self.modal = Dialog::None;
                self.busy = Some((
                    Action::Stat,
                    flag.clone(),
                    format!("{} · K{n:04}.{bit}", tr("Записать")),
                ));
                return progress::worker(move || {
                    use gskrm::data::{Kind, Scalar, Target};
                    let result = (|| {
                        let target = Target {
                            kind: Kind::SetPlcData,
                            index: n,
                            axis: None,
                            bit: Some(bit),
                        };
                        let sample = changes::inspect(cfg.address, model, target)?;
                        if sample.raw != Scalar::Integer(i32::from(old)) {
                            return Err(changes::describe("GSKRM · stale"));
                        }
                        let plan = sample.review(if old & (1 << bit) == 0 { "1" } else { "0" })?;
                        changes::commit(plan, model, changes::Origin::GUI, || {
                            !flag.load(Ordering::SeqCst)
                                && opened.elapsed().as_secs() < changes::TTL
                        })
                    })();
                    Msg::Workspace(Route::Plc(Event::Written(result)))
                });
            }
            Event::Confirm => return Task::none(),
            Event::Written(result) => {
                self.busy = None;
                self.cancelling = false;
                self.changes.refresh(true);
                let mut ok = false;
                let detail = match result {
                    Ok(row) => {
                        ok = row.status == changes::Status::Verified;
                        let outcome = row
                            .error
                            .as_deref()
                            .map(changes::describe)
                            .or_else(|| {
                                row.raw_observed
                                    .map(|b| format!("K{:04} = {b}", row.target.index))
                            })
                            .unwrap_or_default();
                        format!(
                            "{} · {} → {} · {}\n{}",
                            row.target.address(),
                            row.before,
                            row.requested,
                            row.status.title(),
                            outcome
                        )
                    }
                    Err(e) => e,
                };
                if ok {
                    self.notice = detail.replace('\n', " · ");
                    return self.plc_event(Event::Read);
                }
                p.samples[Bank::K as usize] = None;
                self.modal = Dialog::Result(false, tr("Бит PLC").into(), detail);
                return Task::none();
            }
            Event::Done(bank, result) => {
                self.busy = None;
                self.cancelling = false;
                match result {
                    Ok(sample) => p.samples[bank as usize] = Some(sample),
                    Err(err) => {
                        p.samples[bank as usize] = None;
                        p.error = Some(err);
                    }
                }
                return Task::none();
            }
            _ if self.page != Page::Plc || self.busy.is_some() || self.modal != Dialog::None => {
                return Task::none();
            }
            Event::Edit(n, bit) => {
                if !self.headless
                    && p.bank == Bank::K
                    && self.lib.model == Model::Mdi
                    && (10..=79).contains(&n)
                    && bit < 8
                    && let Some(s) = &p.samples[Bank::K as usize]
                    && let Some(&v) = s.values.get(n as usize)
                    && let Ok(old) = u8::try_from(v)
                {
                    return self.modal(Dialog::PlcWrite(n, bit, old, std::time::Instant::now()));
                }
                return Task::none();
            }
            Event::Bank(b) => {
                p.bank = b;
                p.query.clear();
                p.expanded.clear();
                p.error = None;
            }
            Event::Expand(n, open) => {
                p.expanded.insert(n, open);
                return Task::none();
            }
            Event::Query(s) => {
                p.expanded.clear();
                p.query = s;
            }
            Event::Nonzero => p.nonzero = !p.nonzero,
            Event::Page(n) => {
                p.page = n;
                return scroll("plc-table", 0.);
            }
            Event::Read => {
                let bank = p.bank;
                // Preserve the live list behind the busy overlay.
                p.error = None;
                let cfg = match config(&self.lib.net) {
                    Ok(c) => c,
                    Err(e) => {
                        p.error = Some(e);
                        return Task::none();
                    }
                };
                let model = self.lib.model;
                let flag = cfg.cancelled.clone();
                self.busy = Some((
                    Action::Stat,
                    flag.clone(),
                    format!(
                        "{} · {} · {}",
                        tr("Параметры PLC"),
                        bank.code(),
                        bank.source()
                    ),
                ));
                return progress::worker(move || {
                    let data =
                        bank.sample(cfg, model, 0, bank.last(), || flag.load(Ordering::Relaxed));
                    Msg::Workspace(Route::Plc(Event::Done(bank, data)))
                });
            }
        }
        p.page = 0;
        scroll("plc-table", 0.)
    }
}

impl Panel {
    // Match a whole byte by number, or show only matching children when
    // searching for a bit, mnemonic or comment. There are always eight bits.
    pub fn visible_bits(&self, n: u16, value: i32, ld: Option<&crate::ld2::Ladder>) -> u8 {
        let q = self.query.trim().to_lowercase();
        let address = q.strip_prefix('k').unwrap_or(&q);
        let available = if self.nonzero { value as u8 } else { u8::MAX };
        if address.is_empty() {
            return available;
        }
        if let Ok(number) = address.parse::<u16>() {
            return if number == n { available } else { 0 };
        }
        if let Some((number, bit)) = address.split_once('.')
            && let Ok(number) = number.parse::<u16>()
        {
            return match bit.parse::<u8>() {
                Ok(b @ 0..=7) if number == n => available & (1 << b),
                _ => 0,
            };
        }
        let matches = |s: &crate::ld2::Symbol| {
            s.code.to_lowercase().contains(&q) || s.description.to_lowercase().contains(&q)
        };
        if ld.and_then(|l| l.bytes.get(&n)).is_some_and(matches) {
            return available;
        }
        let mut mask = 0;
        for bit in 0..8 {
            if ld.and_then(|l| l.bits.get(&(n, bit))).is_some_and(matches) {
                mask |= 1 << bit;
            }
        }
        mask & available
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run python tests/mcp_smoke.py"]
    fn plc_gui_loopback() {
        use iced::futures::{StreamExt, executor::block_on};
        use iced_runtime::{Action as Effect, task::into_stream};
        let base = PathBuf::from(std::env::var("GSK_TEST_HOME").unwrap());
        assert!(
            base.join("mcp-smoke").is_file() && library::save_path().unwrap().starts_with(&base)
        );
        let mut app = Studio::default();
        app.page = Page::Plc;
        app.lib.model = Model::Mdi;
        app.lib.net = [
            "127.0.0.1".into(),
            std::env::var("GSK_TEST_CNC").unwrap(),
            "0".into(),
        ];
        fn step(app: &mut Studio, msg: Msg) {
            if let Some(mut actions) = into_stream(app.update(msg)) {
                while let Some(action) = block_on(actions.next()) {
                    if let Effect::Output(next) = action {
                        step(app, next);
                    }
                }
            }
        }
        let plc = |e| Msg::Workspace(Route::Plc(e));
        step(&mut app, plc(Event::Read));
        step(&mut app, plc(Event::Edit(9, 0)));
        assert_eq!(app.modal, Dialog::None);
        step(&mut app, plc(Event::Edit(11, 5)));
        assert!(matches!(app.modal, Dialog::PlcWrite(11, 5, 96, _)));
        step(&mut app, Msg::Back);
        step(&mut app, plc(Event::Confirm));
        assert!(app.busy.is_none());
        step(&mut app, plc(Event::Edit(11, 5)));
        step(&mut app, plc(Event::Confirm));
        assert_eq!(app.modal, Dialog::None);
        assert_eq!(
            app.workspace.plc.samples[0].as_ref().unwrap().values[11],
            64
        );
        let row = &app.changes.rows[0];
        assert_eq!(row.source, changes::Origin::GUI);
        assert_eq!(row.target.address(), "K0011.5");
        assert_eq!(row.status, changes::Status::Verified);
    }

    #[derive(Default)]
    struct Mock {
        input: io::Cursor<Vec<u8>>,
        requests: Vec<u8>,
    }
    impl Read for Mock {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.input.read(b)
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.requests.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn mock() -> Mock {
        let mut d = vec![0, 1, 0, 0, 0, 21, 1, 3, 18];
        d.extend(b"GSK980MDi");
        d.resize(27, 0);
        d.extend([0, 2, 0, 0, 0, 103, 1, 3, 100]);
        d.extend([0x56, 0x78, 0x12, 0x34]);
        d.extend([0; 96]);
        d.extend([0, 3, 0, 0, 0, 7, 1, 3, 4, 0xff, 0xfe, 0xff, 0xff]);
        Mock {
            input: io::Cursor::new(d),
            ..Default::default()
        }
    }

    #[test]
    fn register_addresses_and_block_boundary() {
        for (bank, base) in [(Bank::D, 0u16), (Bank::T, 20000), (Bank::C, 21000)] {
            let mut s = mock();
            let rows = bank.read_words(&mut s, 16, 41, &|| false).unwrap();
            assert_eq!(rows.len(), 26);
            assert_eq!((rows[0], rows[24], rows[25]), (0x12345678, 0, -2));
            assert_eq!(s.requests.len(), 36);
            for (packet, address, count) in [(12, base + 32, 50), (24, base + 82, 2)] {
                let [hi, lo] = address.to_be_bytes();
                assert_eq!(
                    &s.requests[packet + 6..packet + 12],
                    &[1, 3, hi, lo, 0, count]
                );
            }
        }
    }

    #[test]
    fn invalid_or_cancelled_read_does_not_return_partial_table() {
        let mut s = mock();
        s.input.get_mut().pop();
        assert!(Bank::D.read_words(&mut s, 0, 25, &|| false).is_err());
        let mut s = mock();
        assert!(Bank::D.read_words(&mut s, 0, 25, &|| true).is_err());
        assert_eq!(s.requests.len(), 12);
        let mut s = mock();
        s.input.get_mut()[12] = b'8';
        assert!(Bank::T.read_words(&mut s, 0, 25, &|| false).is_err());
        assert_eq!(s.requests.len(), 12);
    }
}
