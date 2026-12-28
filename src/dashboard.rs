use crate::{
    Dialog, Msg, Page, Studio, config,
    gskrm::{
        Reader,
        telemetry::{Field, Monitor, Snapshot},
    },
    tr,
};
use iced::{Task, futures::channel::mpsc};
use std::{
    collections::VecDeque,
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub fn mode_label(n: u32) -> Option<&'static str> {
    ["EDIT", "AUTO", "MDI", "DNC", "JOG", "HANDLE", "REF"]
        .get(n as usize)
        .copied()
}
pub fn state_label(n: u32) -> Option<&'static str> {
    ["RESET", "STOP", "RUN", "HOLD"].get(n as usize).copied()
}

const REFRESH: Duration = Duration::from_secs(1);
pub const STALE_AFTER: Duration = Duration::from_secs(3);

// No catch-up bursts after a slow read. Always leave the CNC an idle interval.
pub(crate) fn poll_delay(elapsed: Duration, fast: bool) -> Duration {
    let target = if fast {
        Duration::from_millis(100)
    } else {
        REFRESH
    };
    target.saturating_sub(elapsed).max(target / 10)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Overview,
    Alarms,
    Details,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Probe {
    #[default]
    Parameter,
    Diagnostic,
    Plc,
    Length,
    LengthWear,
    Radius,
    RadiusWear,
    Pitch,
    Life,
    Used,
    ToolState,
}
impl Probe {
    pub const ALL: [Self; 11] = [
        Self::Parameter,
        Self::Diagnostic,
        Self::Plc,
        Self::Length,
        Self::LengthWear,
        Self::Radius,
        Self::RadiusWear,
        Self::Pitch,
        Self::Life,
        Self::Used,
        Self::ToolState,
    ];
    pub fn extra(self) -> Option<&'static str> {
        match self {
            Self::Parameter | Self::Diagnostic => Some(tr("Ось / шпиндель")),
            Self::Plc => Some(tr("Тип PLC")),
            Self::Used | Self::ToolState => Some(tr("Индекс инструмента")),
            _ => None,
        }
    }
    fn field(self, n: u16, extra: u16) -> Option<Field> {
        Some(match self {
            Self::Parameter => Field::Param(n, extra.try_into().ok()?),
            Self::Diagnostic => Field::Diagnostic(n, extra.try_into().ok()?),
            Self::Plc if n <= 32767 && extra <= 32767 => Field::Plc(extra, n),
            Self::Plc => return None,
            Self::Length => Field::Offset(n, 0),
            Self::LengthWear => Field::Offset(n, 1),
            Self::Radius => Field::Offset(n, 2),
            Self::RadiusWear => Field::Offset(n, 3),
            Self::Pitch => Field::Pitch(n),
            Self::Life => Field::GroupLife(n),
            Self::Used => Field::Used(n, extra),
            Self::ToolState => Field::ToolState(n, extra),
        })
    }
}
impl std::fmt::Display for Probe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Parameter => tr("Параметр ЧПУ"),
            Self::Diagnostic => tr("Диагностический номер"),
            Self::Plc => tr("Регистр PLC"),
            Self::Length => tr("Длина инструмента"),
            Self::LengthWear => tr("Износ по длине"),
            Self::Radius => tr("Радиус инструмента"),
            Self::RadiusWear => tr("Износ по радиусу"),
            Self::Pitch => tr("Компенсация шага"),
            Self::Life => tr("Ресурс группы"),
            Self::Used => tr("Использованный ресурс"),
            Self::ToolState => tr("Состояние инструмента"),
        })
    }
}
#[derive(Clone, Debug)]
pub enum Event {
    Guide,
    Section(Section),
    LogPage(usize),
    LogProgress(u64, u32, u32),
    Read,
    Watch,
    Stop,
    History,
    Select(Probe),
    Index(String),
    Extra(String),
    Inspect,
    Scale(bool),
    Fast(bool),
    Sample(u64, Arc<Sample>),
    Work(u64, Arc<WorkOffsets>),
    ReloadWork,
    Answer(u64, String),
    Failed(u64, String),
}
#[derive(Debug)]
pub struct Sample {
    pub data: Snapshot,
    pub at: String,
    pub elapsed: Duration,
    pub interval: Option<Duration>,
    pub received: Instant,
}
#[derive(Default, Debug, serde::Serialize)]
pub struct WorkOffsets {
    pub axes: Vec<char>,
    pub values: [Vec<Option<f32>>; 6],
    pub at: String,
}
impl WorkOffsets {
    fn new(axes: &[(u8, char)]) -> Self {
        Self {
            axes: axes.iter().map(|x| x.1).collect(),
            ..Self::default()
        }
    }
}
#[derive(Default)]
pub struct Dashboard {
    pub work: Option<Arc<WorkOffsets>>,
    reload_work: Arc<AtomicBool>,
    pub sample: Option<Arc<Sample>>,
    pub log_sample: Option<Arc<Sample>>,
    pub log_page: usize,
    pub log_progress: Option<(u32, u32)>,
    pub points: VecDeque<[Option<f32>; 2]>,
    pub busy: bool,
    pub watch: bool,
    pub fast: Arc<AtomicBool>,
    pub guide: bool,
    pub section: Section,
    pub error: Option<String>,
    pub probe: Probe,
    pub index: String,
    pub extra: String,
    pub answer: Option<String>,
    pub raw_seconds: bool,
    stop: Arc<AtomicBool>,
    generation: u64,
}
impl Dashboard {
    pub fn stop(&mut self) {
        self.log_progress = None;
        self.stop.store(true, Ordering::Relaxed);
        self.generation = self.generation.wrapping_add(1);
        self.watch = false;
        self.busy = false;
    }
    pub fn reset(&mut self) {
        self.stop();
        *self = Self {
            generation: self.generation,
            ..Self::default()
        };
    }
    pub fn field(&self) -> Option<Field> {
        let index = self.index.trim().parse().ok()?;
        let extra = if self.probe.extra().is_none()
            || (matches!(self.probe, Probe::Parameter | Probe::Diagnostic)
                && self.extra.trim().is_empty())
        {
            0
        } else {
            self.extra.trim().parse().ok()?
        };
        self.probe.field(index, extra)
    }
    fn accept(&mut self, id: u64, event: Event) {
        if id != self.generation {
            return;
        }
        if let Event::LogProgress(_, n, total) = event {
            self.log_progress = Some((n, total));
            return;
        }
        self.busy = matches!(event, Event::Sample(..)) && !self.watch;
        match event {
            Event::Sample(_, sample) => {
                if self.log_progress.take().is_some() {
                    self.log_sample = Some(sample.clone());
                    self.log_page = 0;
                }
                if self.points.len() >= 40 {
                    self.points.pop_front();
                }
                self.points
                    .push_back([sample.data.rates[1], sample.data.rates[4]]);
                if self.work.as_ref().is_some_and(|w| {
                    !w.axes.iter().copied().eq(sample
                        .data
                        .axes
                        .iter()
                        .take(5)
                        .filter(|x| x.is_ascii_alphabetic())
                        .map(|x| *x as char))
                }) {
                    self.work = None;
                }
                self.sample = Some(sample);
            }
            Event::Work(_, work) => self.work = Some(work),
            Event::Answer(_, text) => self.answer = Some(text),
            Event::Failed(_, why) => {
                self.stop();
                self.error = Some(why);
            }
            _ => (),
        }
    }
}
impl Studio {
    pub fn dashboard_event(&mut self, event: Event) -> Task<Msg> {
        let d = &mut self.dashboard;
        let mut detail = None;
        match event {
            Event::LogProgress(id, _, _)
            | Event::Work(id, _)
            | Event::Sample(id, _)
            | Event::Failed(id, _)
            | Event::Answer(id, _) => {
                d.accept(id, event);
                return Task::none();
            }
            _ if self.page != Page::Status
                || self.editor.active
                || self.modal != Dialog::None
                || self.busy.is_some() =>
            {
                return Task::none();
            }
            Event::Guide => {
                d.guide = !d.guide;
                return crate::scroll("status-list", 0.);
            }
            Event::LogPage(n) => {
                d.log_page = n;
                return crate::scroll("status-list", 0.);
            }
            Event::Section(section) => {
                d.section = section;
                d.guide = false;
                return crate::scroll("status-list", 0.);
            }
            Event::Stop => {
                d.stop();
                return Task::none();
            }
            Event::ReloadWork => {
                if d.watch {
                    d.reload_work.store(true, Ordering::Relaxed);
                    return Task::none();
                }
                return self.dashboard_event(Event::Read);
            }
            Event::Fast(fast) => {
                d.fast.store(fast, Ordering::Relaxed);
                d.points.clear();
                return Task::none();
            }
            Event::Scale(seconds) => {
                d.raw_seconds = seconds;
                return Task::none();
            }
            Event::Select(_) | Event::Index(_) | Event::Extra(_) if d.busy => return Task::none(),
            Event::Select(_) | Event::Index(_) | Event::Extra(_) => {
                match event {
                    Event::Select(v) => {
                        d.probe = v;
                        d.index.clear();
                        d.extra = if matches!(v, Probe::Parameter | Probe::Diagnostic) {
                            "0".into()
                        } else {
                            String::new()
                        };
                    }
                    Event::Index(v) => d.index = v,
                    Event::Extra(v) => d.extra = v,
                    _ => unreachable!(),
                }
                d.answer = None;
                return Task::none();
            }
            _ if d.busy || d.watch => return Task::none(),
            Event::Inspect => {
                let Some(f) = d.field() else {
                    return Task::none();
                };
                detail = Some(f);
            }
            Event::Watch | Event::History | Event::Read => (),
        }
        if self.macros.busy {
            d.error = Some(tr("Дождитесь чтения макропеременных").into());
            return Task::none();
        }
        let ip = match config(&self.lib.net) {
            Ok(c) => c.address,
            Err(e) => {
                d.error = Some(e);
                return Task::none();
            }
        };
        d.stop();
        d.answer = None;
        d.error = None;
        d.busy = true;
        d.watch = matches!(event, Event::Watch);
        if d.watch {
            d.points.clear();
        }
        d.stop = Arc::default();
        let stop = d.stop.clone();
        let id = d.generation;
        let live = d.watch;
        let fast = d.fast.clone();
        d.reload_work = Arc::default();
        let reload = d.reload_work.clone();
        let history = matches!(event, Event::History);
        let (tx, rx) = mpsc::unbounded();
        crate::i18n::spawn_localized(move || {
            let cancelled = || stop.load(Ordering::Relaxed) || tx.is_closed();
            let send = |e| {
                let _ = tx.unbounded_send(Msg::Dashboard(e));
            };
            let run = || -> io::Result<()> {
                if cancelled() {
                    return Ok(());
                }
                let mut reader = Reader::connect(ip)?;
                let mut monitor = Monitor::default();
                if let Some(q) = detail {
                    let result = monitor.detail(&mut reader, q, cancelled)?;
                    send(Event::Answer(
                        id,
                        format!(
                            "{}   ·   {}",
                            result,
                            chrono::Local::now().format("%H:%M:%S")
                        ),
                    ));
                    return Ok(());
                }
                let mut previous = None;
                let mut pending = None;
                let mut due = Instant::now();
                let mut axes = Vec::new();
                let mut cursor = 0;

                while !cancelled() {
                    let start = Instant::now();
                    let quick = live && fast.load(Ordering::Relaxed);
                    monitor.next_pass(quick);
                    let data = monitor.snapshot(&mut reader, history, cancelled, |n, total| {
                        send(Event::LogProgress(id, n, total))
                    })?;
                    let received = Instant::now();
                    let sample = Sample {
                        data,
                        at: chrono::Local::now()
                            .format(if quick { "%H:%M:%S%.3f" } else { "%H:%M:%S" })
                            .to_string(),
                        elapsed: received.duration_since(start),
                        interval: previous
                            .replace(received)
                            .map(|p| received.duration_since(p)),
                        received,
                    };
                    let current = sample
                        .data
                        .axes
                        .iter()
                        .take(5)
                        .enumerate()
                        .filter(|(_, name)| name.is_ascii_alphabetic())
                        .map(|(i, name)| (i as u8, *name as char))
                        .collect::<Vec<_>>();
                    send(Event::Sample(id, Arc::new(sample)));
                    // Fill an independent table without blocking delivery of motion samples.
                    if axes != current
                        || reload.swap(false, Ordering::Relaxed)
                        || (pending.is_none() && received >= due)
                    {
                        axes = current;
                        cursor = 0;
                        pending = Some(WorkOffsets::new(&axes));
                    }
                    if let Some(table) = pending.as_mut() {
                        let total = 6 * axes.len();
                        let limit = if !live {
                            total
                        } else if quick {
                            1
                        } else {
                            6
                        };
                        for _ in 0..limit {
                            if cursor == total {
                                break;
                            }
                            let row = cursor / axes.len();
                            let axis = axes[cursor % axes.len()].0;
                            let value =
                                monitor.work_offset(&mut reader, row as u8, axis, &cancelled)?;
                            table.values[row].push(value);
                            cursor += 1;
                        }
                        if cursor == total {
                            table.at = chrono::Local::now().format("%H:%M:%S").to_string();
                            send(Event::Work(id, Arc::new(pending.take().unwrap())));
                            due = Instant::now() + Duration::from_secs(30);
                        }
                    }
                    if !live {
                        break;
                    }
                    while !cancelled() {
                        let next = received
                            + poll_delay(
                                received.duration_since(start),
                                fast.load(Ordering::Relaxed),
                            );
                        let remaining = next.saturating_duration_since(Instant::now());
                        if remaining.is_zero() {
                            break;
                        }
                        std::thread::sleep(remaining.min(Duration::from_millis(50)));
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
    #[test]
    fn polling_counts_read_time_and_never_catches_up() {
        assert_eq!(
            poll_delay(Duration::from_millis(76), true),
            Duration::from_millis(24)
        );
        assert_eq!(
            poll_delay(Duration::from_millis(122), true),
            Duration::from_millis(10)
        );
        assert_eq!(
            poll_delay(Duration::from_millis(350), false),
            Duration::from_millis(650)
        );
        assert_eq!(
            poll_delay(Duration::from_secs(2), false),
            Duration::from_millis(100)
        );
    }

    #[test]
    fn late_reply_never_crosses_sessions() {
        let mut d = Dashboard {
            busy: true,
            watch: true,
            ..Default::default()
        };
        d.reset();
        d.accept(0, Event::Failed(0, "late".into()));
        assert!(d.error.is_none() && !d.busy && !d.watch);
        d.index = "780".into();
        assert_eq!(d.field(), Some(Field::Param(780, 0)));
        d.probe = Probe::Plc;
        assert_eq!(d.field(), None);
        assert!(Probe::Parameter.field(4, 256).is_none());
        assert_eq!(Probe::Diagnostic.field(7, 1), Some(Field::Diagnostic(7, 1)));
    }
}
