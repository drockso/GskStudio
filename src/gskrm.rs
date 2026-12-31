//! Native GSK RM TCP client. Non-MDi models use a separate parameter connection. Selection changes are isolated in program_selection.
//! Only one request in flight. Transport and framing errors invalidate the session.
use crate::i18n::{tr, render};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

#[path = "telemetry.rs"]
pub mod telemetry;

const TYPE: u8 = 0x0b;
const MACRO: u8 = 0x50;
const TIMEOUT: Duration = Duration::from_secs(3);

fn invalid(detail: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail.into())
}

fn stage(what: &'static str) -> impl Fn(io::Error) -> io::Error {
    move |err| io::Error::new(err.kind(), format!("{what}: {err}"))
}

fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |mut crc, &b| {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
        crc
    })
}

// GSK980MDi series user manual, ch. 5, variable table, pp. 116–118.
// Common variables followed by the documented, sparse system groups.
pub const BANKS: &[(u16, u16)] = &[
    (100, 199),
    (500, 999),
    (1000, 1015),
    (1032, 1032),
    (1100, 1115),
    (1132, 1133),
    (2001, 2032),
    (2201, 2232),
    (2401, 2432),
    (2601, 2632),
    (3003, 3004),
    (3901, 3901),
    (4001, 4003),
    (4005, 4008),
    (4010, 4012),
    (4014, 4014),
    (4016, 4017),
    (4022, 4022),
    (4107, 4107),
    (4109, 4109),
    (4111, 4111),
    (4113, 4115),
    (4119, 4120),
    (5001, 5005),
    (5021, 5025),
    (5041, 5045),
    (5061, 5065),
    (5081, 5085),
    (5201, 5205),
    (5221, 5225),
    (5241, 5245),
    (5261, 5265),
    (5281, 5285),
    (5301, 5305),
    (5321, 5325),
];
pub fn supported(id: u16) -> bool {
    BANKS.iter().any(|&(a, b)| (a..=b).contains(&id))
}
#[path = "program_selection.rs"]
pub mod program_selection;
#[path = "gskrm_data.rs"]
pub mod data;
enum Query<'a> {
    SelectProgram(&'a str),
    DataWrite(&'a data::Change),
    Observe(telemetry::Field),
    ReadAccess,
    Model,
    Variable(u16),
}
impl Query<'_> {
    fn packet(&self) -> io::Result<Vec<u8>> {
        // MiniSock TCP envelope, fixed PC 200 / controller 100, service 30.
        // 0x6f is CRC-8 over the four routing bytes. Channel 0 is the default.
        let mut b = vec![0x93, 0, 9, 0, 0x6f, 200, 30, 100, 30, 0x17, 0x10, 0x17];
        match *self {
            Self::DataWrite(change) => {
                let payload = change.payload()?;
                b[2] = (8 + payload.len()) as u8;
                b.extend(payload);
            }
            Self::Observe(field) => {
                let payload = field.payload()?;
                b[2] = (8 + payload.len()) as u8;
                b.extend(payload);
            }
            // SDK Prog_Install sends strlen bytes, without path or NUL.
            Self::SelectProgram(name) if program_selection::valid(name) => {
                b[2] = 9 + name.len() as u8;
                b.push(0xa8);
                b.extend(name.as_bytes());
            }
            Self::ReadAccess => b.push(0x0a),
            Self::Model => b.push(TYPE),
            Self::Variable(id) if supported(id) => {
                b[2] = 12;
                b.extend([MACRO, 0]);
                b.extend(id.to_le_bytes());
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "unknown 980MDi macro number",
                ));
            }
        }
        b.extend([0x55, 0xaa]);
        Ok(b)
    }
}
#[derive(Debug)]
struct ObservationError(u16);

impl std::fmt::Display for ObservationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GSKRM 0x{:04X}", self.0)
    }
}
impl std::error::Error for ObservationError {}

fn exchange(s: &mut (impl Read + Write), query: Query) -> io::Result<Vec<u8>> {
    let request = query.packet()?;
    let body = transact(s, &request)?;
    // The 980MDi returned 0 instead of a routing CRC on TCP session open (1 on UDP).
    if !matches!(body[0], 0x9c | 0 | 1)
        || body[1..9] != [100, 30, 200, 30, 0x17, 0x10, 1, request[12]]
    {
        return Err(invalid(format!(
            "unexpected GSK RM response {:02x?}",
            &body[..9]
        )));
    }
    let status = u16::from_le_bytes([body[9], body[10]]);
    // NCRM_ERR_PROCESSING: selection must still be confirmed by readback.
    if matches!(query, Query::SelectProgram(_)) && status == 0x10 {
        return Err(io::Error::new(io::ErrorKind::WouldBlock, "GSKRM 0x0010"));
    }
    // A negative reply for an optional read is still a complete frame.
    // Avoid re-requesting functions refused with 1 or 3 for this session.
    // Busy and unknown session errors end the poll.
    if matches!(query, Query::Observe(_)) && matches!(status, 1 | 3..=16) {
        return Err(io::Error::new(
            if matches!(status, 1 | 3) {
                io::ErrorKind::Unsupported
            } else {
                io::ErrorKind::InvalidInput
            },
            ObservationError(status),
        ));
    }
    if matches!(query, Query::Variable(_)) && status == 0x10 {
        return Err(io::Error::new(io::ErrorKind::ResourceBusy, "GSKRM 0x0010"));
    }
    if matches!(status, 4 | 8) && request[12] == MACRO {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("GSK RM 0x{status:04X}"),
        ));
    }
    if status != 0 {
        return Err(io::Error::other(format!(
            "GSK RM 0x{status:04X} (0x{:02X})",
            request[12]
        )));
    }
    Ok(body[11..].to_vec())
}

// CreateInstance opens the default session before the first RM query.
// Service 12, sequence 0, mount (0x3f/3), empty NUL-terminated name.
const START: &[u8] = b"\x93\0\x0e\0\x65\xc8\x0c\x64\x0c\0\0\0\x3f\x03\0\x01\0\0\x55\xaa";
fn start(s: &mut (impl Read + Write)) -> io::Result<()> {
    let b = transact(s, START)?;
    if !matches!(b[0], 0x96 | 0 | 1) || b[1..8] != [100, 12, 200, 12, 0, 0, 0] || b[9..11] != [3, 0]
    {
        return Err(invalid(format!(
            "unexpected session reply {:02x?}",
            &b[..11]
        )));
    }
    match b[8] {
        0xbf => Ok(()),
        0xff if b.len() >= 13 => Err(io::Error::other(format!(
            "session refused 0x{:04X}",
            u16::from_le_bytes([b[11], b[12]])
        ))),
        _ => Err(invalid(format!(
            "invalid session response {:02x?}",
            &b[..11]
        ))),
    }
}

fn transact(s: &mut (impl Read + Write), request: &[u8]) -> io::Result<Vec<u8>> {
    s.write_all(request).map_err(stage(tr("Отправка запроса")))?;
    let mut h = [0; 4];
    s.read_exact(&mut h).map_err(stage(tr("Чтение заголовка ответа")))?;
    let n = u16::from_le_bytes([h[2], h[3]]) as usize;
    if h[0] != 0x93 || !matches!(h[1], 0 | 0x80) || !(11..=1500).contains(&n) {
        return Err(invalid(format!("unexpected GSK RM header {h:02x?}")));
    }
    let mut frame = h.to_vec();
    frame.resize(4 + n + 2, 0);
    s.read_exact(&mut frame[4..])
        .map_err(stage(tr("Чтение ответа")))?;
    let end = 4 + n;
    let expected = if h[1] == 0x80 {
        crc16(&frame[..end])
    } else {
        0xaa55
    };
    if frame[end..] != expected.to_le_bytes() {
        return Err(invalid("invalid GSK RM trailer"));
    }
    Ok(frame[4..end].to_vec())
}

fn identify(s: &mut (impl Read + Write)) -> io::Result<String> {
    identify_for(s, "980MDi")
}
fn identify_for(s: &mut (impl Read + Write), expected: &str) -> io::Result<String> {
    let data = exchange(s, Query::Model)?;
    let Some((&n, rest)) = data.split_first() else {
        return Err(invalid("missing model"));
    };
    let text = rest
        .get(..n as usize)
        .filter(|_| (1..=32).contains(&n))
        .ok_or_else(|| invalid("invalid model length"))?;
    checked_model(text, expected)
}
pub fn model_name(text: &[u8]) -> io::Result<String> {
    checked_model(text, "980MDi")
}
fn checked_model(text: &[u8], expected: &str) -> io::Result<String> {
    let name = std::str::from_utf8(text)
        .map_err(|_| invalid("invalid model string"))?
        .trim_end_matches('\0')
        .trim();
    let upper = name.to_ascii_uppercase();
    let id = upper.strip_prefix("GSK").unwrap_or(&upper).trim_start();
    let mdi_variant = expected == "980MDi"
        && matches!(id, "980MDIH" | "980MDI-H" | "980MDI-H (8.4)" | "980MDI-H(8.4)");
    if (!id.eq_ignore_ascii_case(expected) && !mdi_variant)
        || !name.bytes().all(|v| v.is_ascii_graphic() || v == 32)
    {
        return Err(invalid(format!("{} · {expected} ≠ {name:?}", tr("Модель в настройках не совпадает с ответом ЧПУ"))));
    }
    Ok(name.to_owned())
}
fn value(data: &[u8]) -> io::Result<Option<f32>> {
    // GetMacroValue reads a float and one flag. The 980MDi can append
    // a sixth byte (observed 0x38), which the SDK does not interpret.
    let (raw, empty) = match data {
        [a, b, c, d, flag] | [a, b, c, d, flag, _] => ([*a, *b, *c, *d], *flag),
        _ => {
            return Err(invalid(format!(
                "expected 5 or 6 bytes from GetMacroValue, got {}",
                data.len()
            )));
        }
    };
    let v = f32::from_le_bytes(raw);
    match empty {
        1 => Ok(None),
        0 if v.is_finite() => Ok(Some(v)),
        _ => Err(invalid(format!(
            "invalid macro value or empty flag {data:02x?}"
        ))),
    }
}

pub struct Reader {
    ip:Ipv4Addr,
    socket: TcpStream,
    pub model: String,
    failed: bool,
}
fn session(addr: SocketAddr) -> io::Result<TcpStream> {
    let ip = match addr {
        SocketAddr::V4(v) => *v.ip(),
        _ => return Err(invalid("expected IPv4")),
    };
    if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
        return Err(invalid("expected a single CNC IPv4 address"));
    }

    let mut socket = TcpStream::connect_timeout(&addr, TIMEOUT).map_err(stage(tr("Подключение по TCP")))?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.set_write_timeout(Some(TIMEOUT))?;
    start(&mut socket).map_err(stage("CreateInstance"))?;
    Ok(socket)
}

fn rm_stage(name: &'static str) -> impl Fn(io::Error) -> io::Error {
    move |err| match err.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => io::Error::new(
            err.kind(),
            render("Истекло время ожидания {name}. Проверьте поддержку GSKRM и настройки удалённого мониторинга. Подробности — {err}", &[&name,&err]),
        ),
        _ => stage(name)(err),
    }
}

fn access(s: &mut (impl Read + Write)) -> io::Result<&'static str> {
    // Like GetRMPurview, use only byte 0 for the access level.
    // The second byte varies between otherwise identical replies.
    match exchange(s, Query::ReadAccess)?.as_slice() {
        [0] | [0, _] => Ok(tr("доступ запрещён")),
        [1] | [1, _] => Ok(tr("только чтение")),
        [2] | [2, _] => Ok(tr("чтение и запись")),
        data => Err(invalid(format!(
            "unexpected GetRMPurview result {data:02x?}"
        ))),
    }
}

pub fn check_access(ip: Ipv4Addr) -> io::Result<&'static str> {
    let mut socket = session(SocketAddr::from((ip, 6000)))?;
    std::thread::sleep(Duration::from_millis(250));
    access(&mut socket).map_err(rm_stage("GetRMPurview"))
}

impl Reader {
    pub fn connect(ip: Ipv4Addr) -> io::Result<Self> {
        Self::open(SocketAddr::from((ip, 6000)))
    }
    pub(crate) fn connect_parameters(ip: Ipv4Addr, expected: &str) -> io::Result<Self> {
        Self::open_for(SocketAddr::from((ip, 6000)), expected)
    }
    fn open(addr: SocketAddr) -> io::Result<Self> {
        Self::open_for(addr, "980MDi")
    }
    fn open_for(addr: SocketAddr, expected: &str) -> io::Result<Self> {
        let std::net::IpAddr::V4(ip)=addr.ip() else{return Err(invalid("expected IPv4"))};
        let _turn=crate::device::enter(ip);
        let mut socket = session(addr)?;
        let model = if expected == "980MDi" {
            identify(&mut socket)
        } else {
            identify_for(&mut socket, expected)
        }.map_err(rm_stage("GetCncTypeName"))?;
        Ok(Self {
            ip,
            socket,
            model,
            failed: false,
        })
    }
    pub fn common(&mut self, number: u16) -> io::Result<Option<f32>> {
        if number >= 1000 {
            return Err(invalid("expected a common variable"));
        }
        self.variable(number)
    }
    pub fn variable(&mut self, number: u16) -> io::Result<Option<f32>> {
        if self.failed {
            return Err(invalid(tr("Сеанс GSKRM завершён")));
        }
        self.failed = true;
        let _turn=crate::device::enter(self.ip);
        let data = match exchange(&mut self.socket, Query::Variable(number)) {
            Err(e) if matches!(e.kind(),io::ErrorKind::Unsupported | io::ErrorKind::ResourceBusy) => {
                self.failed = false;
                return Err(e);
            }
            other => other.map_err(stage("GetMacroValue"))?,
        };
        let v = value(&data)?;
        self.failed = false;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake {
        rx: io::Cursor<Vec<u8>>,
        tx: Vec<u8>,
    }
    impl Read for Fake {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let n = b.len().min(2);
            self.rx.read(&mut b[..n])
        }
    }
    impl Write for Fake {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.tx.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn fixture(rx: &[u8]) -> Fake {
        Fake {
            rx: io::Cursor::new(rx.to_vec()),
            tx: vec![],
        }
    }
    const MODEL: &[u8] = b"\x93\0\x13\0\x9c\x64\x1e\xc8\x1e\x17\x10\x01\x0b\0\0\x07980MDiH\x55\xaa";
    const SAMPLE: &[u8] =
        b"\x93\0\x10\0\x9c\x64\x1e\xc8\x1e\x17\x10\x01\x50\0\0\0\0\xc0\x3f\0\x55\xaa";
    #[test]
    fn expected_parameter_model_is_exact() {
        for name in ["980MDc", "980MDi", "980TDc", "980TTc", "988T", "988TA", "988TC"] {
            let response = format!("GSK {name}");
            assert!(checked_model(response.as_bytes(), name).is_ok());
            assert_eq!(model_name(response.as_bytes()).is_ok(), name == "980MDi");
        }
        assert!(checked_model(b"988TA", "988T").is_err());
        assert!(checked_model(b"980MDi-H", "980MDc").is_err());
        assert!(checked_model(b"980MDi-H", "980MDi").is_ok());
        let mut io = fixture(MODEL);
        assert!(identify_for(&mut io, "988TC").is_err());
        assert_eq!(io.tx, Query::Model.packet().unwrap());
    }
    #[test]
    fn system_reads() {
        for id in [1000u16, 1032, 1133, 2001, 3003, 4022, 5021, 5325] {
            let mut s = fixture(SAMPLE);
            let d = exchange(&mut s, Query::Variable(id)).unwrap();
            assert_eq!(value(&d).unwrap(), Some(1.5));
            assert_eq!(&s.tx[12..16], &[0x50, 0, id as u8, (id >> 8) as u8]);
        }
        let mut r = SAMPLE.to_vec();
        r[13] = 8;
        let err = exchange(&mut fixture(&r), Query::Variable(1000)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        for id in [200, 499, 1016, 2000, 5326] {
            let mut s = fixture(SAMPLE);
            assert!(exchange(&mut s, Query::Variable(id)).is_err());
            assert!(s.tx.is_empty());
        }
    }
    #[test]
    fn read_only() {
        let mut io = fixture(&[MODEL, SAMPLE].concat());
        assert_eq!(identify(&mut io).unwrap(), "980MDiH");
        assert_eq!(
            io.tx,
            b"\x93\0\x09\0\x6f\xc8\x1e\x64\x1e\x17\x10\x17\x0b\x55\xaa"
        );
        io.tx.clear();
        assert_eq!(
            value(&exchange(&mut io, Query::Variable(500)).unwrap()).unwrap(),
            Some(1.5)
        );
        assert_eq!(
            io.tx,
            b"\x93\0\x0c\0\x6f\xc8\x1e\x64\x1e\x17\x10\x17\x50\x00\xf4\x01\x55\xaa"
        );
        io.tx.clear();
        assert!(exchange(&mut io, Query::Variable(1016)).is_err());
        assert!(io.tx.is_empty());
    }
    #[test]
    fn mdi_replies() {
        let reply = b"\x93\0\x0d\0\0\x64\x1e\xc8\x1e\x17\x10\x01\x0a\0\0\x02\x04\x55\xaa";
        assert_eq!(access(&mut fixture(reply)).unwrap(), "чтение и запись");
        let sample = [0x19, 0x04, 0x3e, 0x40, 0, 0x38];
        assert_eq!(value(&sample).unwrap(), Some(2.969));
        assert_eq!(value(&[0, 0, 0, 0, 1, 0x38]).unwrap(), None);
        assert!(value(&[0; 7]).is_err());
        assert!(value(&[0, 0, 0, 0, 2, 0]).is_err());
    }
    #[test]
    fn empty_and_zero() {
        assert_eq!(value(&[0; 5]).unwrap(), Some(0.));
        assert_eq!(value(&[0, 0, 0, 0, 1]).unwrap(), None);
        assert!(value(&[0; 4]).is_err());
        assert!(value(&[0, 0, 0, 0, 2]).is_err());
        assert!(value(&[0, 0, 192, 127, 0]).is_err());
    }
    #[test]
    fn verify_crc_and_model_before_reading_macros() {
        let mut r = MODEL.to_vec();
        r[1] = 0x80;
        let end = r.len() - 2;
        let crc = crc16(&r[..end]);
        r[end..].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(identify(&mut fixture(&r)).unwrap(), "980MDiH");
        r[16] ^= 1;
        assert!(
            identify(&mut fixture(&r))
                .unwrap_err()
                .to_string()
                .contains("trailer")
        );
        let mut wrong = MODEL.to_vec();
        wrong[19] = b'T';
        let mut io = fixture(&wrong);
        assert!(identify(&mut io).is_err());
        assert_eq!(io.tx, Query::Model.packet().unwrap());
    }
    #[test]
    fn reject_bad_frames() {
        for n in 0..MODEL.len() {
            assert!(identify(&mut fixture(&MODEL[..n])).is_err())
        }
        for pos in [
            0,
            1,
            4,
            5,
            6,
            7,
            8,
            9,
            10,
            11,
            12,
            13,
            14,
            15,
            16,
            MODEL.len() - 1,
        ] {
            let mut r = MODEL.to_vec();
            r[pos] ^= 0x40;
            assert!(identify(&mut fixture(&r)).is_err());
        }
        assert_eq!(crc16(b"123456789"), 0x31c3);
    }

    const READY: &[u8] = b"\x93\0\x0b\0\0\x64\x0c\xc8\x0c\0\0\0\xbf\x03\0\x55\xaa";
    #[test]
    fn read_permissions() {
        let mut r = b"\x93\0\x0c\0\0\x64\x1e\xc8\x1e\x17\x10\x01\x0a\0\0\x01\x55\xaa".to_vec();
        let mut io = fixture(&r);
        assert_eq!(access(&mut io).unwrap(), "только чтение");
        assert_eq!(
            io.tx,
            b"\x93\0\x09\0\x6f\xc8\x1e\x64\x1e\x17\x10\x17\x0a\x55\xaa"
        );
        r[15] = 3;
        assert!(access(&mut fixture(&r)).is_err());
    }
    #[test]
    fn handshake() {
        let mut io = fixture(READY);
        start(&mut io).unwrap();
        assert_eq!(io.tx, START);
        for pos in 4..15 {
            let mut r = READY.to_vec();
            r[pos] ^= 0x40;
            assert!(start(&mut fixture(&r)).is_err());
        }
        let mut r = READY.to_vec();
        r[2] += 2;
        r[12] = 0xff;
        r.splice(15..15, [0x12, 0x80]);
        assert!(
            start(&mut fixture(&r))
                .unwrap_err()
                .to_string()
                .contains("8012")
        );
    }
    #[test]
    fn panel_loopback_only_reads() {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let cnc = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(TIMEOUT)).unwrap();
            let mut session = [0; 20];
            peer.read_exact(&mut session).unwrap();
            assert_eq!(session, START);
            peer.write_all(READY).unwrap();
            let mut model = [0; 15];
            peer.read_exact(&mut model).unwrap();
            assert_eq!(model[12], TYPE);
            peer.write_all(MODEL).unwrap();
            for expected in [
                &[0x10, 0][..],
                &[0x11, 0],
                &[0xa5, 88, 0, 0, 0, 128, 0],
                &[0xa5, 89, 0, 0, 0, 128, 0],
            ] {
                let mut request = vec![0; 14 + expected.len()];
                peer.read_exact(&mut request).unwrap();
                assert_eq!(&request[12..request.len() - 2], expected);
                let mut reply = MODEL[..15].to_vec();
                reply[12] = expected[0];
                if expected[0] == 0xa5 {
                    reply.extend(&expected[1..]);
                    let mut bank = [0; 128];
                    if expected[1] == 89 {
                        bank[0] = 1;
                        bank[22] = 2;
                        bank[127] = 128;
                    }
                    reply.extend(bank);
                } else {
                    reply.extend([expected[0] - 0x10, 0, 0, 0]);
                }
                reply.push(0x39);
                reply[2] = (reply.len() - 4) as u8;
                reply.extend([0x55, 0xaa]);
                peer.write_all(&reply).unwrap();
            }
            assert_eq!(peer.read(&mut [0]).unwrap(), 0);
        });
        let mut reader = Reader::open(addr).unwrap();
        let mut m = telemetry::Monitor::default();
        let data = m.panel(&mut reader, &|| false).unwrap();
        assert_eq!(
            (data.mode, data.state, data.y[22], data.y[127]),
            (0, 1, 2, 128)
        );
        assert_eq!(data.y[0], 1);
        assert_eq!(data.x, [0; 128]);
        assert_eq!(
            m.panel(&mut reader, &|| true).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        drop(reader);
        cnc.join().unwrap();
    }
    #[test]
    fn dashboard_partial_snapshots() {
        // Replay the 980MDi layout and refusals without contacting a CNC.
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let cnc = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(TIMEOUT)).unwrap();
            let mut session = [0; 20];
            peer.read_exact(&mut session).unwrap();
            assert_eq!(session, START);
            peer.write_all(READY).unwrap();
            let mut request = [0; 15];
            peer.read_exact(&mut request).unwrap();
            assert_eq!(request[12], TYPE);
            peer.write_all(MODEL).unwrap();
            let mut counts = [0; 256];
            loop {
                let mut header = [0; 4];
                match peer.read_exact(&mut header) {
                    Ok(()) => (),
                    Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                    Err(e) => panic!("{e}"),
                }
                let mut body = vec![0; u16::from_le_bytes([header[2], header[3]]) as usize + 2];
                peer.read_exact(&mut body).unwrap();
                let op = body[8];
                counts[op as usize] += 1;
                let (status, data): (u8, &[u8]) = match op {
                    0x10 => (0, &[0; 4]),
                    0x11 => (0, &[1, 0, 0, 0]),
                    0x81 => (0, &[0; 8]),
                    0xaa => (0, b"\x0a\0\x01\0\0\0O1006\0\0\0"),
                    0x1d => (0, &[15, 0, 0, 0]),
                    0x14 => (0, b"\x04\0XYZ\0"),
                    0x17 => (0, &[7, 0, 7, 0]),
                    0x16 => (0, &[0x1a, 3, 0, 0, 0x39]),
                    0x15 => (0, &[3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
                    0x1a => (0, &[0, 0, 0xc8, 0x42]),
                    0x1b | 0x1c => (0, &[1, 0, 30, 0]),
                    0x18 | 0x19 => (0, &[0x60, 0xea, 0, 0]),
                    0x0a => (0, &[1]),
                    0x40 => (0, &[33, 0, 0, 0]),
                    0x70 => (1, &[]),
                    0x83 => (0, &[55, 0, 0, 0]),
                    0x84 => {
                        assert_eq!(
                            u32::from_le_bytes(body[9..13].try_into().unwrap()) as usize,
                            counts[0x84] as usize - 1
                        );
                        (0, b"\x23\x01\0\0\x04\x03\x02\x01\x01\0\x04\0ABC\0")
                    }
                    0x90 => (0, &[0]), // truncated optional count
                    0x50 => {
                        let n = u16::from_le_bytes([body[10], body[11]]);
                        match n {
                            5221 => (0, &[0, 0, 0x20, 0xc0, 0]),
                            5222 => (0, &[0, 0, 0, 0, 0]),
                            5223 => (0, &[0, 0, 0, 0, 1]),
                            5323 => (3, &[]),
                            _ => panic!("unexpected variable"),
                        }
                    }
                    0x41 => {
                        let k = counts[0x41] - 1;
                        let (column, wear) = [(0, 0), (0, 1), (1, 0), (1, 1)][k as usize];
                        assert_eq!(&body[9..], &[0, 3, 0, column, wear, 0x55, 0xaa]);
                        match k {
                            0 => (0, &[0, 0, 0xc8, 0x42]),
                            1 => (0, &[0, 0, 0, 0xbe]),
                            2 => (0, &[0, 0, 0x50, 0x40, 0x7f]),
                            3 => (0, &[0x39, 0xb4, 0xc8, 0xbd]),
                            _ => panic!("unsolicited detail read"),
                        }
                    }
                    0x30 | 0xa5 => panic!("unsolicited detail read"),
                    _ => (3, &[]),
                };
                let mut reply = MODEL[..15].to_vec();
                reply[2] = 11 + data.len() as u8;
                reply[12] = op;
                reply[13] = status;
                reply.extend(data);
                reply.extend([0x55, 0xaa]);
                peer.write_all(&reply).unwrap();
            }
            counts
        });
        let mut reader = Reader::open(addr).unwrap();
        let mut monitor = telemetry::Monitor::default();
        for history in [false, false, true] {
            let start = std::time::Instant::now();
            let mut progress = Vec::new();
            let s = monitor
                .snapshot(
                    &mut reader,
                    history,
                    || false,
                    |n, total| progress.push((n, total)),
                )
                .unwrap();
            if history {
                assert_eq!(
                    progress,
                    [
                        (0, 55),
                        (10, 55),
                        (20, 55),
                        (30, 55),
                        (40, 55),
                        (50, 55),
                        (55, 55)
                    ]
                )
            } else {
                assert!(progress.is_empty())
            }
            eprintln!(
                "loopback snapshot (history={history}) {:?}",
                start.elapsed()
            );
            assert_eq!(s.coord[0], [0., 0., 0.]);
            assert_eq!(s.rates[4], Some(100.));
            assert_eq!(s.runtime, Some(60000));
            assert_eq!(s.mode, Some(0));
            assert_eq!(s.state, Some(1));
            assert_eq!(s.program.as_deref(), Some("O1006"));
            assert_eq!((s.line, s.block, s.parts), (Some(1), Some(15), Some(794)));
            assert_eq!(s.tool, Some((7, 7)));
            assert_eq!(s.alarms, Some((0, 0)));
            assert_eq!(s.log.len(), 55 * usize::from(history));
            assert!(s.files.is_none() && s.main.is_none());
            assert!(s.unavailable.iter().any(|(_, e)| e.contains("0x0003")));
        }
        monitor.next_pass(true);
        monitor
            .snapshot(&mut reader, false, || false, |_, _| {})
            .unwrap();
        let start = std::time::Instant::now();
        for _ in 0..10 {
            monitor.next_pass(true);
            let pass = std::time::Instant::now();
            let s = monitor
                .snapshot(&mut reader, false, || false, |_, _| {})
                .unwrap();
            assert_eq!(s.rates[1], Some(100.));
            assert_eq!(s.line, Some(1));
            assert_eq!(s.coord[0].len(), 3);
            std::thread::sleep(Duration::from_millis(100).saturating_sub(pass.elapsed()));
        }
        eprintln!("10 fast passes {:?}", start.elapsed());
        monitor.next_pass(false);
        monitor
            .snapshot(&mut reader, false, || false, |_, _| {})
            .unwrap();
        assert_eq!(
            monitor.work_offset(&mut reader, 0, 0, &|| false).unwrap(),
            Some(-2.5)
        );
        assert_eq!(
            monitor.work_offset(&mut reader, 0, 1, &|| false).unwrap(),
            Some(0.)
        );
        assert_eq!(
            monitor.work_offset(&mut reader, 0, 2, &|| false).unwrap(),
            None
        );
        assert_eq!(
            monitor.work_offset(&mut reader, 5, 2, &|| false).unwrap(),
            None
        );
        for (k, want) in ["100", "-0.125", "3.25", "-0.098"].into_iter().enumerate() {
            let field = telemetry::Field::Offset(3, k as u8);
            assert_eq!(monitor.detail(&mut reader, field, || false).unwrap(), want);
        }
        let stopped = monitor
            .snapshot(&mut reader, false, || true, |_, _| {})
            .unwrap_err();
        assert_eq!(stopped.kind(), io::ErrorKind::Interrupted);
        drop(reader);
        let counts = cnc.join().unwrap();
        eprintln!("loopback requests: {}", counts.iter().sum::<i32>());
        assert_eq!(counts[0x10], 6);
        assert_eq!(counts[0x81], 6);
        assert_eq!(counts[0x15], 5 * 4 + 10 + 3);
        assert_eq!(counts[0x1a], 5 * 9 + 20 + 7);
        assert_eq!(counts[0x16], 6);
        // Initial, cached live pass, then explicit history refresh.
        for op in [0x14, 0x18, 0x19, 0x40, 0x0a, 0x83] {
            assert_eq!(counts[op], 2, "cached {op:02x}");
        }
        assert_eq!(counts[0x90], 15, "never cache malformed replies");
        assert_eq!(counts[0x70], 1);
        assert_eq!(counts[0x22], 1);
        assert_eq!(counts[0x84], 55);
    }
    #[test]
    fn loopback() {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let cnc = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(TIMEOUT)).unwrap();
            let mut session = [0; 20];
            peer.read_exact(&mut session).unwrap();
            assert_eq!(session, START);
            peer.write_all(READY).unwrap();
            let mut model = [0; 15];
            peer.read_exact(&mut model).unwrap();
            assert_eq!(model[12], TYPE);
            peer.write_all(MODEL).unwrap();
            for (id, x, empty) in [
                (500u16, -1.25f32, 0u8),
                (501, 0., 0),
                (502, 3., 1),
                (508, 1., 0),
            ] {
                let mut packet = [0; 18];
                peer.read_exact(&mut packet).unwrap();
                assert_eq!(&packet[12..16], &[MACRO, 0, id as u8, (id >> 8) as u8]);
                let mut response = SAMPLE.to_vec();
                response[15..19].copy_from_slice(&x.to_le_bytes());
                response[19] = empty;
                peer.write_all(&response[..2]).unwrap();
                peer.write_all(&response[2..]).unwrap();
            }
            let mut packet = [0; 18];
            peer.read_exact(&mut packet).unwrap();
            peer.write_all(&SAMPLE[..4]).unwrap();
            peer.shutdown(std::net::Shutdown::Write).unwrap();
            assert_eq!(peer.read(&mut packet).unwrap(), 0);
        });
        let mut reader = Reader::open(addr).unwrap();
        assert_eq!(reader.common(500).unwrap(), Some(-1.25));
        assert_eq!(reader.common(501).unwrap(), Some(0.));
        assert_eq!(reader.common(502).unwrap(), None);
        assert_eq!(reader.common(508).unwrap(), Some(1.));
        assert!(
            reader
                .common(509)
                .unwrap_err()
                .to_string()
                .contains(tr("Чтение ответа"))
        );
        assert!(reader.common(510).is_err());
        drop(reader);
        cnc.join().unwrap();
    }
}
