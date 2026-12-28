//! Program selection for interactive overwrite only. No cycle or panel commands.
use super::{Query, Reader, exchange, invalid, telemetry::Field};
use std::{
    io::{self, Read, Write},
    net::Ipv4Addr,
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) fn valid(name: &str) -> bool {
    name.len() == 9
        && name.starts_with('O')
        && name.ends_with(".CNC")
        && name.as_bytes()[1..5].iter().all(u8::is_ascii_digit)
}

fn number(bytes: &[u8]) -> io::Result<u32> {
    Ok(u32::from_le_bytes(
        bytes
            .get(..4)
            .ok_or_else(|| invalid("GSKRM · u32"))?
            .try_into()
            .unwrap(),
    ))
}

fn selected(bytes: &[u8], skip: usize, file: &str, previous: Option<&str>) -> io::Result<bool> {
    let len = u16::from_le_bytes(
        bytes
            .get(..2)
            .ok_or_else(|| invalid("GSKRM · name"))?
            .try_into()
            .unwrap(),
    ) as usize;
    let raw = bytes
        .get(2 + skip..2 + len)
        .ok_or_else(|| invalid("GSKRM · name"))?;
    let name = std::str::from_utf8(raw)
        .map_err(|_| invalid("GSKRM · name"))?
        .trim_end_matches('\0');
    let name = name.strip_prefix("/user/NCPROG/").unwrap_or(name);
    let matches = |f: &str| name.eq_ignore_ascii_case(f) || name.eq_ignore_ascii_case(&f[..5]);
    if matches(file) {
        return Ok(true);
    }
    if previous.is_some_and(matches) {
        return Ok(false);
    }
    Err(invalid(format!("GSKRM · {:?} ≠ {:?}", name, file)))
}

fn guard(
    socket: &mut (impl Read + Write),
    file: &str,
    previous: Option<&str>,
    cancel: &AtomicBool,
) -> io::Result<bool> {
    let mut read = |f| {
        if cancel.load(Ordering::Acquire) {
            return Err(io::Error::other("Cancelled"));
        }
        exchange(socket, Query::Observe(f))
    };
    if !matches!(read(Field::Access)?.as_slice(), [2] | [2, _]) {
        return Err(invalid("GSKRM · GetRMPurview ≠ 2"));
    }
    // 980MDi rejects Main and Emergency with 0x0003. Cross-check
    // the current file against the program + line record on this firmware.
    let main = match read(Field::Main) {
        Ok(b) => selected(&b, 0, file, previous)?,
        Err(e) if e.kind() == io::ErrorKind::Unsupported => {
            selected(&read(Field::Program)?, 4, file, previous)?
        }
        Err(e) => return Err(e),
    };
    let running = selected(&read(Field::Running)?, 0, file, previous)?;
    let emergency = match read(Field::Emergency) {
        Ok(b) => number(&b)? != 0,
        Err(e) if e.kind() == io::ErrorKind::Unsupported => false,
        Err(e) => return Err(e),
    };
    if emergency || number(&read(Field::Alarms)?)? != 0 {
        return Err(invalid("GSKRM · EMG / ALM"));
    }
    if number(&read(Field::State)?)? != 1 {
        return Err(invalid("GSKRM · STOP"));
    }
    if cancel.load(Ordering::Acquire) {
        return Err(io::Error::other("Cancelled"));
    }
    Ok(main && running)
}

fn change(
    socket: &mut (impl Read + Write),
    from: &str,
    to: &str,
    cancel: &AtomicBool,
) -> io::Result<()> {
    if !valid(from) || !valid(to) || from == to {
        return Err(invalid("GSKRM · Oxxxx.CNC"));
    }
    guard(socket, from, None, cancel)?;
    let pending = match exchange(socket, Query::SelectProgram(to)) {
        Ok(_) => None,
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Some(e),
        Err(e) => return Err(e),
    };
    // Firmware ACK precedes the visible selection by several hundred ms.
    // Retry reads only. Abort on any third selection or loss of STOP.
    for _ in 0..15 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if guard(socket, to, Some(from), cancel)? {
            return Ok(());
        }
    }
    Err(pending.unwrap_or_else(|| invalid(format!("GSKRM · {from} → {to} · timeout"))))
}

/// Select an existing program only. No cycle command.
pub fn select(ip: Ipv4Addr, name: &str, cancel: &AtomicBool) -> io::Result<()> {
    if !valid(name) || name == "O0000.CNC" {
        return Err(invalid("GSKRM · Oxxxx.CNC (O0000 · MDI)"));
    }
    let mut reader = Reader::connect(ip)?;
    let socket = &mut reader.socket;
    let bytes = exchange(socket, Query::Observe(Field::Running))?;
    let len = u16::from_le_bytes(
        bytes
            .get(..2)
            .ok_or_else(|| invalid("GSKRM · name"))?
            .try_into()
            .unwrap(),
    ) as usize;
    let raw = std::str::from_utf8(
        bytes
            .get(2..2 + len)
            .ok_or_else(|| invalid("GSKRM · name"))?,
    )
    .map_err(|_| invalid("GSKRM · name"))?
    .trim_end_matches('\0');
    let from = raw
        .strip_prefix("/user/NCPROG/")
        .unwrap_or(raw)
        .to_ascii_uppercase();
    let from = if from.len() == 5 {
        format!("{from}.CNC")
    } else {
        from
    };
    if !valid(&from) {
        return Err(invalid("GSKRM · name"));
    }
    if from == name {
        guard(socket, name, None, cancel)?;
        return Ok(());
    }
    change(socket, &from, name, cancel)
}

pub struct Switched {
    reader: Reader,
    name: String,
    pub temporary: String,
}
impl Switched {
    pub fn begin(
        ip: Ipv4Addr,
        name: &str,
        temporary: &str,
        cancel: &AtomicBool,
        prepare: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Self> {
        if !valid(name) || name == "O0000.CNC" || name == temporary || temporary != "O8999.CNC" {
            return Err(invalid("GSKRM · O8999.CNC"));
        }
        let mut reader = Reader::connect(ip)?;
        guard(&mut reader.socket, name, None, cancel)?;
        prepare()?;
        change(&mut reader.socket, name, temporary, cancel)?;
        Ok(Self {
            reader,
            name: name.into(),
            temporary: temporary.into(),
        })
    }
    pub fn restore(mut self, cancel: &AtomicBool) -> io::Result<()> {
        change(&mut self.reader.socket, &self.temporary, &self.name, cancel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[derive(Default)]
    struct Mock {
        rx: Cursor<Vec<u8>>,
        tx: Vec<u8>,
    }
    impl Read for Mock {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.rx.read(b)
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.tx.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Mock {
        fn reply(&mut self, op: u8, data: &[u8]) {
            let rx = self.rx.get_mut();
            rx.extend([
                0x93,
                0,
                11 + data.len() as u8,
                0,
                0x9c,
                100,
                30,
                200,
                30,
                0x17,
                0x10,
                1,
                op,
                0,
                0,
            ]);
            rx.extend(data);
            rx.extend([0x55, 0xaa]);
        }
        fn status(&mut self, name: &str, state: u8) {
            self.reply(10, &[2]);
            for op in [0x20, 0x12] {
                self.reply(op, &[&[name.len() as u8, 0][..], name.as_bytes()].concat())
            }
            for (op, val) in [(0x22, 0), (0x81, 0), (0x11, state)] {
                self.reply(op, &[val, 0, 0, 0])
            }
        }
    }
    #[test]
    fn wait_for_real_selection_before_returning() {
        let mut s = Mock::default();
        for (from, to) in [("O1006.CNC", "O8999.CNC"), ("O8999.CNC", "O1006.CNC")] {
            s.status(from, 1);
            s.reply(0xa8, &[]);
            s.status(from, 1);
            s.status(to, 1);
            change(&mut s, from, to, &AtomicBool::new(false)).unwrap();
            assert!(
                s.tx.windows(10)
                    .any(|w| w[0] == 0xa8 && &w[1..] == to.as_bytes())
            );
        }
        assert_eq!(s.tx.iter().filter(|&&b| b == 0xa8).count(), 2);
    }
    #[test]
    fn stop_if_operator_changes_selection() {
        let mut s = Mock::default();
        s.status("O1006", 1);
        s.reply(0xa8, &[]);
        s.status("O1008", 1);
        assert!(change(&mut s, "O1006.CNC", "O8999.CNC", &AtomicBool::new(false)).is_err());
    }
    #[test]
    fn refuse_unknown_or_busy_selection() {
        for (name, state) in [("O0001", 1), ("O1006", 2), ("O1006", 3), ("O1006", 0)] {
            let mut s = Mock::default();
            s.status(name, state);
            assert!(change(&mut s, "O1006.CNC", "O8999.CNC", &AtomicBool::new(false)).is_err());
            assert!(!s.tx.contains(&0xa8));
        }
    }
}
