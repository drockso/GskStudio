//! Byte counts for one operation, including the read-back of each uploaded file.
use crate::{Msg, Task, tr};
use iced::futures::channel::mpsc;
use std::{
    io::{self, Read, Write},
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Phase {
    #[default]
    Preparing,
    Upload,
    Download,
    Verify,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Progress {
    pub phase: Phase,
    pub done: u64,
    pub size: u64,
    pub completed: u64,
    pub total: u64,
}
impl Progress {
    pub fn label(self) -> &'static str {
        match self.phase {
            Phase::Preparing => tr("Подготовка передачи…"),
            Phase::Upload => tr("Отправка на станок"),
            Phase::Download => tr("Скачивание со станка"),
            Phase::Verify => tr("Обратное чтение и проверка"),
        }
    }
    pub fn fraction(self) -> f32 {
        if self.total == 0 {
            return 0.;
        }
        ((self.completed + self.done) as f64 / self.total as f64).min(1.) as f32
    }
}
#[derive(Default)]
pub struct Meter {
    pub state: Progress,
    shared:Option<Arc<std::sync::Mutex<Progress>>>,
    sender: Option<mpsc::UnboundedSender<Progress>>,
    last: Option<Instant>,
}
// Blocking UDP calls must run outside the executor polling the progress stream.
pub fn worker(run: impl FnOnce() -> Msg + Send + 'static) -> Task<Msg> {
    let (tx, rx) = mpsc::unbounded();
    crate::i18n::spawn_localized(move || {
        let _ = tx.unbounded_send(run());
    });
    Task::stream(rx)
}
impl Meter {
    pub fn shared(state:Arc<std::sync::Mutex<Progress>>)->Self{
        Self{shared:Some(state),..Self::default()}
    }
    pub fn start(flag: Arc<AtomicBool>) -> (Self, Task<Msg>) {
        let (tx, rx) = mpsc::unbounded();
        (
            Self {
                sender: Some(tx),
                ..Self::default()
            },
            Task::run(rx, move |p| Msg::Bytes(flag.clone(), p)),
        )
    }
    pub fn begin(&mut self, phase: Phase, size: u32) {
        self.state.completed += self.state.done;
        self.state.phase = phase;
        self.state.size = size as u64;
        self.state.done = 0;
        self.publish()
    }
    fn publish(&mut self) {
        if let Some(state)=&self.shared && let Ok(mut p)=state.lock(){*p=self.state;}
        if let Some(tx) = &self.sender {
            let _ = tx.unbounded_send(self.state);
        }
        self.last = Some(Instant::now())
    }
    fn add(&mut self, n: usize) {
        self.state.done += n as u64;
        if self.state.done >= self.state.size
            || self
                .last
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(55))
        {
            self.publish()
        }
    }
    pub fn wrap<'a, T>(&'a mut self, stream: &'a mut T) -> Counted<'a, T> {
        Counted {
            meter: self,
            stream,
            previous: 0,
        }
    }
    pub fn uploaded(&mut self) {
        self.state.done = self.state.size;
        self.publish()
    }
}
pub struct Counted<'a, T> {
    meter: &'a mut Meter,
    stream: &'a mut T,
    previous: usize,
}
impl<T: Read> Read for Counted<'_, T> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        // Client requests the next block only after the previous write was acknowledged.
        self.meter.add(self.previous);
        let n = self.stream.read(b)?;
        self.previous = n;
        Ok(n)
    }
}
impl<T: Write> Write for Counted<'_, T> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.stream.write(b)?;
        self.meter.add(n);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}
#[test]
fn counts_confirmed_blocks_and_readback() {
    let mut m = Meter::default();
    m.state.total = 20;
    m.begin(Phase::Upload, 6);
    let mut src = &b"abcdef"[..];
    let mut r = m.wrap(&mut src);
    let mut buffer = [0; 3];
    r.read_exact(&mut buffer).unwrap();
    assert_eq!(r.meter.state.done, 0);
    r.read_exact(&mut buffer).unwrap();
    assert_eq!(m.state.done, 3);
    m.uploaded();
    m.begin(Phase::Verify, 6);
    m.wrap(&mut vec![]).write_all(b"abcd").unwrap();
    assert_eq!(m.state.fraction(), 0.5);
    m.wrap(&mut vec![]).write_all(b"ef").unwrap();
    m.begin(Phase::Upload, 4);
    assert_eq!(m.state.completed, 12);
    assert_eq!(m.state.done, 0);
    m.uploaded();
    m.begin(Phase::Verify, 4);
    m.wrap(&mut vec![]).write_all(b"abcd").unwrap();
    assert_eq!(m.state.fraction(), 1.);
}
