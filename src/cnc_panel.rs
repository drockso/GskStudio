//! Passive operator panel. No remote ownership or output commands.
use super::*;
use crate::gskrm::{
    Reader,
    telemetry::{Monitor, PanelData},
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub enum Event {
    Read,
    Watch,
    Stop,
    Raw(bool),
    Range(usize),
    Guide,
    Standard(bool),
    Frame(u64, Arc<Sample>),
    Failed(u64, String),
}
#[derive(Clone, Debug)]
pub struct Sample {
    pub data: PanelData,
    pub at: String,
    pub received: Instant,
    pub interval: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bit(u8, u8);
impl Bit {
    pub fn address(self, bank: char) -> String {
        format!("{bank}{}.{}", self.0, self.1)
    }
    pub fn on(self, data: &[u8; 128]) -> bool {
        data[self.0 as usize] & (1 << self.1) != 0
    }
}
#[derive(Clone, Copy)]
pub struct Signal {
    pub name: &'static str,
    pub x: Option<Bit>,
    pub y: Option<Bit>,
}
const fn lamp(name: &'static str, byte: u8, bit: u8) -> Signal {
    Signal {
        name,
        x: None,
        y: Some(Bit(byte, bit)),
    }
}
const fn key(name: &'static str, byte: u8, bit: u8) -> Signal {
    Signal {
        name,
        x: Some(Bit(byte, bit)),
        y: None,
    }
}
const fn pair(name: &'static str, x: u8, i: u8, y: u8, j: u8) -> Signal {
    Signal {
        name,
        x: Some(Bit(x, i)),
        y: Some(Bit(y, j)),
    }
}
// GSK980MDi manual, Appendix 6 and TZB980MDi-A P0200/P0201.
// X is the sampled electrical input, Y the lamp driven by the ladder.
pub const STATUS: [Signal; 3] = [lamp("RUN", 22, 0), lamp("READY", 22, 1), lamp("ALM", 22, 2)];
pub const MODES: [Signal; 7] = [
    pair("EDIT", 18, 0, 23, 7),
    pair("AUTO", 18, 1, 23, 6),
    pair("MDI", 18, 2, 23, 5),
    pair("DNC", 26, 3, 26, 3),
    pair("JOG", 18, 5, 23, 2),
    pair("HANDLE", 18, 4, 23, 3),
    pair("REF", 18, 3, 23, 4),
];
pub const REFS: [Signal; 5] = [
    lamp("X", 22, 7),
    lamp("Y", 22, 6),
    lamp("Z", 22, 5),
    lamp("4", 22, 4),
    lamp("5", 22, 3),
];
pub const STEP: [Signal; 4] = [
    pair("×1 / F0", 24, 1, 24, 1),
    pair("×10 / 25%", 24, 2, 24, 2),
    pair("×100 / 50%", 26, 0, 26, 0),
    pair("×1000 / 100%", 19, 4, 19, 7),
];
pub const OPTIONS: [Signal; 6] = [
    pair("Один кадр", 18, 6, 18, 7),
    pair("Пропуск кадра", 18, 7, 18, 6),
    pair("Останов M01", 20, 0, 21, 7),
    pair("Пробный ход", 19, 2, 18, 3),
    pair("Блокировка осей", 19, 0, 18, 5),
    pair("Блокировка MST", 19, 1, 18, 4),
];
pub const SPINDLE: [Signal; 4] = [
    pair("CW", 21, 7, 19, 1),
    pair("STOP", 21, 5, 18, 0),
    pair("CCW", 21, 3, 23, 1),
    pair("ORIENT", 25, 7, 21, 3),
];
pub const OVERRIDES: [Signal; 6] = [
    pair("F −", 22, 6, 20, 1),
    pair("F 100%", 26, 7, 26, 7),
    pair("F +", 22, 3, 20, 4),
    pair("S −", 22, 4, 20, 3),
    pair("S 100%", 25, 5, 21, 1),
    pair("S +", 22, 1, 20, 6),
];
pub const AUX: [Signal; 6] = [
    pair("СОЖ", 26, 6, 26, 6),
    pair("Смазка", 26, 5, 26, 5),
    pair("Свет", 19, 5, 19, 6),
    pair("Стружка", 19, 6, 19, 5),
    lamp("Конвейер выкл.", 26, 1),
    pair("Реверс", 24, 5, 27, 5),
];
pub const JOG: [Signal; 10] = [
    pair("X ←", 20, 5, 19, 2),
    pair("Y ↙", 21, 0, 21, 4),
    pair("Z ↑", 20, 3, 19, 4),
    pair("4 ↖", 20, 2, 19, 3),
    pair("5 ←", 20, 1, 21, 6),
    key("X →", 20, 7),
    key("Y ↗", 20, 4),
    key("Z ↓", 21, 1),
    key("4 ↘", 21, 2),
    key("5 →", 25, 6),
];
pub fn cycle(standard: bool) -> [Signal; 3] {
    [
        if standard {
            pair("START", 23, 0, 20, 0)
        } else {
            pair("START", 22, 5, 20, 0)
        },
        pair("HOLD", 22, 7, 21, 0),
        key("RESET", 24, 0),
    ]
}
#[derive(Default)]
pub struct Panel {
    pub sample: Option<Arc<Sample>>,
    pub watch: bool,
    pub busy: bool,
    pub raw: bool,
    pub first: usize,
    pub standard: bool,
    pub guide: bool,
    pub error: Option<String>,
    pub changes: VecDeque<(String, String, bool)>,
    generation: u64,
    stop: Arc<AtomicBool>,
}
impl Panel {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.generation = self.generation.wrapping_add(1);
        self.busy = false;
        self.watch = false;
    }
    pub fn reset(&mut self) {
        self.stop();
        *self = Self {
            generation: self.generation,
            ..Self::default()
        };
    }
    pub fn stale(&self) -> bool {
        self.sample
            .as_ref()
            .is_some_and(|s| self.error.is_some() || s.received.elapsed() >= dashboard::STALE_AFTER)
    }
    pub fn layout(&self) -> &'static str {
        if self.standard { "980MDi" } else { "980MDi-H" }
    }
    pub fn mapped(&self) -> Vec<Signal> {
        [
            STATUS.as_slice(),
            &MODES,
            &REFS,
            &cycle(self.standard),
            &STEP,
            &OPTIONS,
            &SPINDLE,
            &OVERRIDES,
            self.aux(),
            &JOG,
        ]
        .concat()
    }
    pub fn aux(&self) -> &'static [Signal] {
        if self.standard { &AUX[..4] } else { &AUX }
    }
    fn accept(&mut self, id: u64, s: Arc<Sample>) {
        if id != self.generation {
            return;
        }
        if let Some(old) = &self.sample {
            for (bank, before, after) in [('X', old.data.x, s.data.x), ('Y', old.data.y, s.data.y)]
            {
                for (idx, (a, b)) in before.into_iter().zip(after).enumerate() {
                    for bit in 0..8 {
                        let mask = 1 << bit;
                        if (a ^ b) & mask != 0 {
                            self.changes.push_front((
                                s.at.clone(),
                                Bit(idx as u8, bit).address(bank),
                                b & mask != 0,
                            ));
                        }
                    }
                }
            }
            self.changes.truncate(32);
        }
        self.sample = Some(s);
        self.busy = false;
    }
}
impl Studio {
    pub fn panel_event(&mut self, event: Event) -> Task<Msg> {
        let p = &mut self.cnc_panel;
        match event {
            Event::Frame(id, s) => {
                p.accept(id, s);
                return Task::none();
            }
            Event::Failed(id, e) => {
                if id == p.generation {
                    p.stop();
                    p.error = Some(e);
                }
                return Task::none();
            }
            _ if self.lib.model != Model::Mdi || self.page != Page::Panel
                || self.editor.active
                || self.modal != Dialog::None
                || self.busy.is_some() =>
            {
                return Task::none();
            }
            Event::Stop => {
                p.stop();
                return Task::none();
            }
            Event::Range(first) => {
                if first < 128 && first % 16 == 0 {
                    p.first = first;
                }
                return Task::none();
            }
            Event::Raw(raw) => {
                p.raw = raw;
                return scroll("panel-list", 0.);
            }
            Event::Guide => {
                p.guide = !p.guide;
                return scroll("panel-list", 0.);
            }
            Event::Standard(v) => {
                p.standard = v;
                if self.lib.panel_standard != v {
                    self.lib.panel_standard = v;
                    self.save();
                }
                return Task::none();
            }
            Event::Read | Event::Watch if p.busy || p.watch => return Task::none(),
            _ => {}
        }
        if self.macros.busy {
            p.error = Some(tr("Дождитесь чтения макропеременных").into());
            return Task::none();
        }
        if !matches!(self.lib.model, Model::Mdi | Model::Mdc) {
            p.error = Some(tr("Для панели требуется GSK980MDi.").into());
            return Task::none();
        }
        let ip = match config(&self.lib.net) {
            Ok(c) => c.address,
            Err(e) => {
                p.error = Some(e);
                return Task::none();
            }
        };
        let retry = !self.headless && matches!(event, Event::Read) && p.error.is_some();
        p.stop();
        p.stop = Arc::default();
        p.error = None;
        p.busy = true;
        p.watch = retry || matches!(event, Event::Watch);
        let id = p.generation;
        let watch = p.watch;
        let stop = p.stop.clone();
        let (tx, rx) = iced::futures::channel::mpsc::unbounded();
        crate::i18n::spawn_localized(move || {
            let cancelled = || stop.load(Ordering::Relaxed) || tx.is_closed();
            let send = |event| {
                let _ = tx.unbounded_send(Msg::Panel(event));
            };
            let run = || -> std::io::Result<()> {
                if cancelled() {
                    return Ok(());
                }
                let mut reader = Reader::connect(ip)?;
                let mut monitor = Monitor::default();
                let mut prev = None;
                while !cancelled() {
                    let begin = Instant::now();
                    let data = monitor.panel(&mut reader, &cancelled)?;
                    let now = Instant::now();
                    if cancelled() {
                        break;
                    }
                    let interval = prev.map(|last| now.duration_since(last));
                    prev = Some(now);
                    send(Event::Frame(
                        id,
                        Arc::new(Sample {
                            data,
                            interval,
                            received: now,
                            at: chrono::Local::now().format("%H:%M:%S%.3f").to_string(),
                        }),
                    ));
                    if !watch {
                        break;
                    }
                    let wait = dashboard::poll_delay(begin.elapsed());
                    let until = Instant::now() + wait;
                    while !cancelled() && Instant::now() < until {
                        std::thread::sleep(
                            until
                                .saturating_duration_since(Instant::now())
                                .min(Duration::from_millis(25)),
                        );
                    }
                }
                Ok(())
            };
            if let Err(e) = run()
                && !cancelled()
            {
                send(Event::Failed(id, e.to_string()))
            }
        });
        Task::stream(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Sample {
        Sample {
            at: "12:01:02.321".into(),
            received: Instant::now(),
            interval: None,
            data: PanelData {
                mode: 0,
                state: 1,
                x: [0; 128],
                y: { let mut y = [0; 128]; y[18..30].copy_from_slice(&[1, 0, 10, 0, 2, 128, 0, 7, 2, 0, 0, 0]); y },
            },
        }
    }
    #[test]
    fn raw_panel_changes_include_both_ends() {
        let mut panel = Panel::default();
        let mut s = sample();
        panel.accept(0, Arc::new(s.clone()));
        s.data.x[0] = 1;
        s.data.y[2] = 2;
        s.data.y[127] = 128;
        panel.accept(0, Arc::new(s));
        let addresses: Vec<_> = panel.changes.iter().map(|c| c.1.as_str()).collect();
        assert_eq!(addresses, ["Y127.7", "Y2.1", "X0.0"]);
    }
    #[test]
    fn panel_press_is_independent_from_lamp() {
        let mut app = Studio {
            page: Page::Panel,
            ..Default::default()
        };
        let mut s = sample();
        app.cnc_panel.accept(0, Arc::new(s.clone()));
        assert!(app.cnc_panel.changes.is_empty());
        assert!(STATUS[1].y.unwrap().on(&s.data.y));
        assert!(MODES[0].y.unwrap().on(&s.data.y));
        s.data.x[22] = 32;
        assert!(cycle(false)[0].x.unwrap().on(&s.data.x));
        assert!(!cycle(true)[0].x.unwrap().on(&s.data.x));
        assert!(!cycle(false)[0].y.unwrap().on(&s.data.y));
        app.cnc_panel.accept(0, Arc::new(s));
        assert_eq!(app.cnc_panel.changes[0].1, "X22.5");
    }
    #[test]
    fn panel_is_mdi_only_and_restores_layout() {
        let mut app = Studio::default();
        app.lib.net = ["invalid".into(), "3333".into(), "0".into()];
        app.read_only = true;
        for model in Model::ALL.into_iter().filter(|m| *m != Model::Mdi) {
            app.lib.model = model;
            let _ = app.update(Msg::Page(Page::Panel));
            assert_ne!(app.page, Page::Panel);
            assert!(!app.cnc_panel.watch);
        }
        app.lib.model = Model::Mdi;
        let _ = app.update(Msg::Page(Page::Panel));
        assert_eq!(app.cnc_panel.layout(), "980MDi-H");
        for standard in [true, false] {
            let _ = app.update(Msg::Panel(Event::Standard(standard)));
            let json = serde_json::to_string(&app.lib).unwrap();
            app.lib = serde_json::from_str(&json).unwrap();
            let _ = app.update(Msg::Page(Page::All));
            app.cnc_panel.reset();
            let _ = app.update(Msg::Page(Page::Panel));
            assert_eq!(app.cnc_panel.standard, standard);
        }
    }
    #[test]
    fn switching_monitor_tabs_transfers_watch() {
        let mut app = Studio::default();
        app.lib.model = Model::Mdi;
        app.lib.net = ["127.0.0.1".into(), "3333".into(), "0".into()];
        let _ = app.update(Msg::Page(Page::Panel));
        assert!(app.cnc_panel.watch && app.cnc_panel.busy);
        let cancel = app.cnc_panel.stop.clone();
        let _ = app.update(Msg::Page(Page::Status));
        assert!(cancel.load(Ordering::Relaxed) && !app.cnc_panel.watch);
        assert!(app.dashboard.watch && app.dashboard.busy);
        let _ = app.update(Msg::Page(Page::Panel));
        assert!(app.cnc_panel.watch && !app.dashboard.watch);
        let _ = app.update(Msg::Page(Page::All));
        assert!(!app.cnc_panel.watch && !app.dashboard.watch);
    }

    #[test]
    fn leaving_stops_and_rejects_late_replies() {
        let mut app = Studio {
            page: Page::Panel,
            ..Default::default()
        };
        app.cnc_panel.watch = true;
        let cancel = app.cnc_panel.stop.clone();
        let _ = app.update(Msg::Page(Page::All));
        assert!(cancel.load(Ordering::Relaxed));
        let _ = app.update(Msg::Panel(Event::Frame(0, Arc::new(sample()))));
        assert!(!app.cnc_panel.watch && app.cnc_panel.sample.is_none());
        let mut s = sample();
        s.received -= Duration::from_secs(5);
        app.cnc_panel.accept(app.cnc_panel.generation, Arc::new(s));
        assert!(app.cnc_panel.stale());
        app.cnc_panel.reset();
        assert!(app.cnc_panel.sample.is_none());
    }
}
