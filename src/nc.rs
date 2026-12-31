use super::*;
use gsk::client::{Client, Config};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
};

const DIR_NC: &str = "/user/NCDATA";

const MAX: usize = 4 * 1024 * 1024;
pub const PAGE: usize = 40;

#[derive(Debug, Clone)]
pub enum Event {
    Capture,
    Open,
    OpenPath(PathBuf),
    Folder,
    Select(String),
    Kind(usize),
    Compare(Option<String>),
    Query(String),
    Raw(bool),
    Nonzero(bool),
    Group(usize),
    Labelled(bool),
    Page(usize),
    Done(Result<String, String>),
}
#[derive(Default)]
pub struct Data {
    overrides: BTreeMap<String, String>,
    profile: Model,
    pub history: Vec<String>,
    pub selected: Option<String>,
    pub compare: Option<String>,
    pub kind: usize,
    pub query: String,
    pub page: usize,
    pub raw: bool,
    pub nonzero: bool,
    pub group: usize,
    pub labelled: bool,
    pub local: Option<PathBuf>,
    pub current: Vec<u8>,
    pub previous: Vec<u8>,
    offsets: Vec<usize>,
    pub rows: Vec<Entry>,
    pub warning: String,
    pub availability: [bool; 4],
}
pub const GROUPS: [&str; 7] = ["", "AW", "AB", "W", "B", "SW", "SB"];
#[derive(Clone)]
pub struct Entry {
    pub id: String,
    pub label: String,
    pub value: String,
    pub old: String,
}
type Values = BTreeMap<String, (String, String)>;

pub(crate) fn root(net: &[String; 3], profile: Model) -> Result<PathBuf, String> {
    profile.check_network()?;
    let cfg = config(net)?;
    let dir = library::save_path()
        .map_err(|e| e.to_string())?
        .with_file_name("snapshots")
        .join(format!("{}-{}", cfg.address, cfg.port));
    Ok(if profile == Model::Mdc {
        dir
    } else {
        dir.join(profile.name())
    })
}
fn error(e: gsk::Error) -> String {
    transfer::read_error(DIR_NC, e)
}
#[derive(Default)]
struct Buffer(Vec<u8>);
impl Write for Buffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.0.len() + buf.len() > MAX {
            return Err(io::Error::other(tr("Файл больше 4 МБ")));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn capture(cfg: Config, dir: &Path, profile: Model, mut meter: Meter) -> Result<String, String> {
    profile.check_network()?;
    let cancel = cfg.cancelled.clone();
    let _turn=crate::device::enter(cfg.address);
    let mut client = Client::connect(cfg).map_err(error)?;
    let listing = client.list(DIR_NC).map_err(error)?;
    meter.state.total = listing
        .iter()
        .filter(|f| {
            !f.is_directory()
                && profile
                    .files()
                    .iter()
                    .any(|n| f.name.eq_ignore_ascii_case(n))
        })
        .map(|f| u64::from(f.size))
        .sum();
    let mut files = Vec::new();
    for &name in profile.files() {
        let Some(f) = listing
            .iter()
            .find(|f| !f.is_directory() && f.name.eq_ignore_ascii_case(name))
        else {
            continue;
        };
        if cancel.load(Ordering::Relaxed) {
            return Err(tr("Операция отменена").into());
        }
        meter.begin(Phase::Download, f.size);
        let mut bytes = Buffer::default();
        let size = client
            .receive(&format!("{DIR_NC}/{}", f.name), &mut meter.wrap(&mut bytes))
            .map_err(|e| format!("{name} · {}", error(e)))?;
        if size == 0 || size != f.size || size as usize != bytes.0.len() {
            return Err(format!(
                "{name} · {}",
                tr("Пустой файл или размер изменился")
            ));
        }
        files.push((name, bytes.0));
    }
    if files.is_empty() {
        return Err(tr("В /user/NCDATA нет поддерживаемых файлов").into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(tr("Операция отменена").into());
    }
    store(dir, &files).map_err(|e| e.to_string())
}
fn store(dir: &Path, files: &[(&str, Vec<u8>)]) -> io::Result<String> {
    fs::create_dir_all(dir)?;
    let tmp = tempfile::tempdir_in(dir)?;
    for (name, data) in files {
        let mut f = fs::File::create(tmp.path().join(name))?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    let stamp = chrono::Local::now()
        .format("%Y-%m-%d %H-%M-%S%.3f")
        .to_string();
    fs::rename(tmp.path(), dir.join(&stamp))?;
    Ok(stamp)
}
fn read(path: &Path) -> Result<Vec<u8>, String> {
    let mut b = Buffer::default();
    fs::File::open(path)
        .and_then(|mut f| io::copy(&mut f, &mut b))
        .map_err(|e| e.to_string())?;
    if b.0.is_empty() {
        return Err(tr("Пустой файл или размер изменился").into());
    }
    Ok(b.0)
}

// 980MDc PRMV v1, type 4. The template reserves six axes and three spindles.
// Values are unscaled controller integers, never inferred engineering units.
fn params(b: &[u8]) -> Result<Values, &'static str> {
    if b.len() != 25048
        || !b.starts_with(b"PRMV\x01\0")
        || !matches!(b[6], 4 | 6)
        || !b[7..].starts_with(b"\0\x30\0\0\0\x06\0\x03\0\x10\x27")
        || b[18..30] != [244, 1].repeat(6)
    {
        return Err(tr("Неизвестный формат"));
    }
    let body = &b[48..];
    if crc32fast::hash(body).to_le_bytes() != b[44..48] {
        return Err(tr("Ошибка CRC32"));
    }
    if b[6] == 6 {
        // Type 6 uses a different parameter dictionary. Never reuse type 4 IDs.
        let mut out = Values::new();
        let labels = mdi_labels();
        for (bank, base, count, size, title) in [
            ("B", 0, 1, 1, tr("Биты")),
            ("W", 500, 1, 4, tr("Числа")),
            ("AB", 2500, 6, 1, tr("Оси")),
            ("AW", 5500, 6, 4, tr("Оси")),
            ("SB", 17500, 3, 1, tr("Шпиндели")),
            ("SW", 19000, 3, 4, tr("Шпиндели")),
        ] {
            for slot in 0..500 {
                let mut values = Vec::new();
                for j in 0..count {
                    let i = base + (slot * count + j) * size;
                    values.push(if size == 1 {
                        format!("{:08b}", body[i])
                    } else {
                        int(body, i).to_string()
                    });
                }
                let id = format!("{bank}{slot:03}");
                let label = labels.get(&id).cloned().unwrap_or_else(|| title.to_owned());
                out.insert(id, (label, values.join("  ")));
            }
        }
        return Ok(out);
    }
    let word = |i| i32::from_le_bytes(body[i..i + 4].try_into().unwrap());
    let mut out = Values::new();
    for line in include_str!("980mdc.map").lines() {
        let mut fields = line.splitn(4, ' ');
        let number = fields.next().unwrap().parse::<usize>().unwrap();
        let kind = fields.next().unwrap().parse::<usize>().unwrap();
        let addr = fields.next().unwrap().parse::<usize>().unwrap();
        let code = fields
            .next()
            .unwrap()
            .trim_end_matches('\\')
            .replace("***", "·");
        let (base, n) = match kind {
            1 => (0, 1),
            2 => (500, 1),
            3 => (2500, 6),
            4 => (5500, 6),
            6 => (19000, 3),
            _ => unreachable!(),
        };
        let mut values = Vec::new();
        for j in 0..n {
            let i = addr * n + j;
            let value = if kind % 2 == 1 {
                format!("{:08b}", body[base + i])
            } else {
                word(base + 4 * i).to_string()
            };
            values.push(value);
        }
        let label = match n {
            6 => format!("{code} · A1–A6"),
            3 => format!("{code} · S1–S3"),
            _ => code,
        };
        let label = description(number, label);
        out.insert(format!("{number:03}"), (label, values.join("  ")));
    }
    Ok(out)
}

fn macros(b: &[u8]) -> Option<Values> {
    let mut out = Values::new();
    for line in std::str::from_utf8(b)
        .ok()?
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (key, v) = line.strip_prefix('#')?.split_once('=')?;
        let n = key.trim().parse::<u32>().ok()?;
        let value = v.trim().trim_end_matches(';').trim();
        if !value.parse::<f64>().ok()?.is_finite() || out.len() >= 10000 {
            return None;
        }
        if out
            .insert(format!("#{n:05}"), (String::new(), value.into()))
            .is_some()
        {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}

// Only decode delimited corrections when the file supplies column names.
// Binary layouts and undocumented scales must not be interpreted as tool values.
fn corrections(kind: usize, b: &[u8]) -> Option<Values> {
    let mut lines = std::str::from_utf8(b)
        .ok()?
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let header = lines.next()?;
    let sep = ['\t', ';', ','].into_iter().find(|&c| header.contains(c))?;
    let names = header.split(sep).map(str::trim).collect::<Vec<_>>();
    if !(2..=16).contains(&names.len())
        || names
            .iter()
            .any(|s| s.is_empty() || s.len() > 32 || s.chars().any(char::is_control))
    {
        return None;
    }
    match (kind, names[0].to_ascii_lowercase().as_str()) {
        (1, "tool" | "t" | "tool_id" | "инструмент")
        | (2, "point" | "position" | "точка" | "index") => {}
        _ => return None,
    }
    let mut values = Values::new();
    for line in lines {
        let fields = line.split(sep).map(str::trim).collect::<Vec<_>>();
        if fields.len() != names.len() || values.len() >= 10000 {
            return None;
        }
        let num = fields[0].trim_start_matches('T').parse::<u16>().ok()?;
        let mut cells = Vec::new();
        for (&key, &value) in names[1..].iter().zip(&fields[1..]) {
            if value.len() > 32 || !value.parse::<f64>().ok()?.is_finite() {
                return None;
            }
            cells.push(format!("{key} {value}"));
        }
        let id = if kind == 1 {
            format!("T{num:03}")
        } else {
            format!("{num:05}")
        };
        if values
            .insert(id, (String::new(), cells.join("   ")))
            .is_some()
        {
            return None;
        }
    }
    (!values.is_empty()).then_some(values)
}
fn int(b: &[u8], i: usize) -> i32 {
    i32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn table(b: &[u8], tool: bool) -> Result<Values, &'static str> {
    let (header, stride) = if tool { (28, 16) } else { (24, 4) };
    let prefix: &[u8] = if tool {
        b"TSET\0\0\x02\0\x1c\0\0\0M\x02"
    } else {
        b"WRM1\0\0\x01\0\x18\0\0\0T\x01"
    };
    if b.len() < header || !b.starts_with(prefix) {
        return Err(tr("Неизвестный формат"));
    }
    let n = u16::from_le_bytes([b[14], b[15]]) as usize;
    if n == 0 || n > 10000 || b.len() != header + n * stride {
        return Err(tr("Неизвестный формат"));
    }
    let data = &b[header..];
    if crc32fast::hash(data).to_le_bytes() != b[header - 4..header] {
        return Err(tr("Ошибка CRC32"));
    }
    let mut out = Values::new();
    if tool {
        let scale = int(b, 16);
        let digits = match scale {
            100 => 2,
            1000 => 3,
            10000 => 4,
            100000 => 5,
            1000000 => 6,
            _ => return Err(tr("Неизвестный формат")),
        };
        for i in 0..n {
            // NcData displays H,D pairs in separate offset and wear planes.
            let cells = [i * 8, i * 8 + 4, (n + i) * 8, (n + i) * 8 + 4]
                .map(|p| format!("{:.*}", digits, int(data, p) as f64 / scale as f64));
            out.insert(format!("T{:03}", i + 1), (String::new(), cells.join("\t")));
        }
    } else {
        for i in 0..n {
            out.insert(
                format!("{i:04}"),
                (String::new(), int(data, i * 4).to_string()),
            );
        }
    }
    Ok(out)
}

fn decode(kind: usize, b: &[u8]) -> Result<Values, &'static str> {
    match kind {
        0 => params(b),
        1 if b.starts_with(b"TSET") => table(b, true),
        2 if b.starts_with(b"WRM1") => table(b, false),
        3 if b.len() == 4000 && b.iter().all(|&x| x == 0) => Ok(Values::new()),
        1 | 2 => corrections(kind, b).ok_or(tr("Неизвестный формат")),
        3 => macros(b).ok_or(tr("Неизвестный формат")),
        _ => Err(tr("Неизвестный формат")),
    }
}
fn chunk(b: &[u8], i: usize) -> &[u8] {
    b.get(i..(i + 8).min(b.len())).unwrap_or_default()
}
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Data {
    pub fn new(model: Model) -> Self {
        Self {
            profile: model.profile(),
            ..Self::default()
        }
    }
    fn values(&self, b: &[u8]) -> Result<Values, &'static str> {
        if self.local.is_none() {
            if self.kind == 0 && self.profile != Model::Mdc {
                return Err(tr("Неизвестный формат"));
            }
            if self.kind == 3 && self.profile == Model::Ttc {
                return decode(1, b);
            }
        }
        decode(self.kind, b)
    }

    pub fn relabel(&mut self) {
        if !self.warning.is_empty() {
            self.raw = false
        }
        self.build()
    }
    pub fn history(&mut self, net: &[String; 3]) -> Result<(), String> {
        let dir = root(net, self.profile)?;
        self.history.clear();
        if dir.exists() {
            for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type().is_ok_and(|t| t.is_dir())
                    && chrono::NaiveDateTime::parse_from_str(&name, "%Y-%m-%d %H-%M-%S%.3f").is_ok()
                {
                    self.history.push(name)
                }
            }
        }
        self.history.sort_unstable_by(|a, b| b.cmp(a));
        if self.selected.is_none() && self.local.is_none() && !self.history.is_empty() {
            self.selected = Some(self.history[0].clone());
            self.load(net, true)?;
        }
        Ok(())
    }
    pub fn mdi(&self) -> bool {
        self.current.starts_with(b"PRMV\x01\0\x06\0")
    }
    fn load(&mut self, net: &[String; 3], first: bool) -> Result<(), String> {
        self.overrides.clear();
        self.offsets.clear();
        self.current.clear();
        self.previous.clear();
        self.rows.clear();
        self.warning.clear();
        self.page = 0;
        self.query.clear();
        self.raw = false;
        self.nonzero = false;
        self.group = 0;
        self.labelled = false;
        if let Some(path) = &self.local {
            self.availability = std::array::from_fn(|i| i == self.kind);
            self.current = read(path)?;
        } else if let Some(stamp) = &self.selected {
            let dir = root(net, self.profile)?.join(stamp);
            self.availability = std::array::from_fn(|i| {
                self.profile
                    .files()
                    .get(i)
                    .is_some_and(|s| dir.join(s).is_file())
            });
            if first && !self.availability[self.kind] {
                self.kind = self.availability.iter().position(|v| *v).unwrap_or(0)
            }
            if !self.availability[self.kind] {
                return Ok(());
            }
            self.current = read(&dir.join(self.profile.files()[self.kind]))?;
            if self.mdi() {
                self.overrides =
                    read_labels(&root(net, self.profile)?).map_err(|e| e.to_string())?;
            }
        }
        if let Some(stamp) = &self.compare {
            let p = root(net, self.profile)?
                .join(stamp)
                .join(self.profile.files()[self.kind]);
            if !p.is_file() {
                return Err(tr("В выбранной копии нет этого файла").into());
            }
            self.previous = read(&p)?;
        }
        self.build();
        self.nonzero = self.current.starts_with(b"PRMV\x01\0\x06\0")
            || self.current.starts_with(b"WRM1")
            || self.current.starts_with(b"TSET");
        self.nonzero &= self.rows.iter().any(|e| {
            e.value
                .contains(['1', '2', '3', '4', '5', '6', '7', '8', '9'])
        });
        Ok(())
    }
    fn build(&mut self) {
        self.rows.clear();
        self.warning.clear();
        self.page = 0;
        if self.current.is_empty() {
            return;
        }
        let comparing = !self.previous.is_empty();
        if !self.raw {
            let decoded = self.values(&self.current).and_then(|now| {
                let old = if comparing {
                    self.values(&self.previous)?
                } else {
                    Values::new()
                };
                Ok((now, old))
            });
            match decoded {
                Ok((mut now, mut old)) => {
                    if comparing
                        && self.current.starts_with(b"PRMV")
                        && self.current[6] != self.previous[6]
                    {
                        self.warning = tr("Разные типы параметров. Сравнение недоступно.").into();
                        return;
                    }
                    let keys = now
                        .keys()
                        .chain(old.keys())
                        .cloned()
                        .collect::<std::collections::BTreeSet<_>>();
                    for id in keys {
                        let (mut label, value) = now.remove(&id).unwrap_or_default();
                        let (prev_label, prev) = old.remove(&id).unwrap_or_default();
                        if comparing && prev == value {
                            continue;
                        }
                        if label.is_empty() {
                            label = prev_label
                        }
                        if self.mdi()
                            && let Some(number) = self.overrides.get(&id)
                            && let Some(n) = mdi_notes().find(|n| n.number == number)
                        {
                            label = mdi_label(&n, false);
                        }
                        self.rows.push(Entry {
                            id,
                            label,
                            value,
                            old: prev,
                        });
                    }
                    if comparing && self.current != self.previous && self.rows.is_empty() {
                        self.warning = tr("Различия вне таблицы. Откройте HEX").into()
                    }
                }
                Err(reason) => {
                    self.warning = reason.into();
                    self.raw = true;
                }
            }
        }

        self.index_hex();
    }
    fn index_hex(&mut self) {
        self.offsets.clear();
        if !self.raw {
            return;
        }
        let q = self.query.trim().to_ascii_uppercase();
        for i in (0..self.current.len().max(self.previous.len())).step_by(8) {
            let now = chunk(&self.current, i);
            let old = chunk(&self.previous, i);
            if now != old
                && (q.is_empty() || format!("{i:06X} {} {}", hex(now), hex(old)).contains(&q))
            {
                self.offsets.push(i)
            }
        }
    }
    pub fn filtered(&self) -> (usize, Vec<Entry>) {
        let q = self.query.trim().to_lowercase();
        let mut count = 0;
        let mut page = Vec::new();
        let mut add = |entry: &Entry| {
            if (self.labelled && !entry.label.contains('№'))
                || !entry.id.starts_with(GROUPS[self.group])
            {
                return;
            }
            if self.nonzero
                && !self.raw
                && self.previous.is_empty()
                && entry
                    .value
                    .split_whitespace()
                    .all(|v| v.parse::<f64>() == Ok(0.))
            {
                return;
            }
            if !q.is_empty()
                && !format!("{} {} {} {}", entry.id, entry.label, entry.value, entry.old)
                    .to_lowercase()
                    .contains(&q)
            {
                return;
            }
            if count / PAGE == self.page {
                page.push(entry.clone())
            }
            count += 1;
        };
        if self.raw {
            let entries = self
                .offsets
                .iter()
                .skip(self.page * PAGE)
                .take(PAGE)
                .map(|&i| Entry {
                    id: format!("{i:06X}"),
                    label: String::new(),
                    value: hex(chunk(&self.current, i)),
                    old: hex(chunk(&self.previous, i)),
                })
                .collect();
            return (self.offsets.len(), entries);
        } else {
            for e in &self.rows {
                add(e);
            }
        }
        (count, page)
    }
}
impl Studio {
    pub fn nc_event(&mut self, event: Event) -> Task<Msg> {
        let net = &self.lib.net;
        let d = &mut self.nc;
        let profile = d.profile;
        match event {
            Event::Capture => {
                let (cfg, dir) = match config(net).and_then(|c| Ok((c, root(net, profile)?))) {
                    Ok(v) => v,
                    Err(e) => return self.fail(tr("Проверьте настройки связи"), e),
                };
                self.busy = Some((
                    Action::List,
                    cfg.cancelled.clone(),
                    tr("Снимок данных ЧПУ").into(),
                ));
                self.cancelling = false;
                let (meter, updates) = Meter::start(cfg.cancelled.clone());
                self.progress = Some(Progress::default());
                return Task::batch([
                    updates,
                    progress::worker(move || {
                        Msg::Nc(Event::Done(capture(cfg, &dir, profile, meter)))
                    }),
                ]);
            }
            Event::Done(result) => {
                self.progress = None;
                self.busy = None;
                self.cancelling = false;
                let title = tr("Снимок данных ЧПУ").to_owned();
                let detail = match &result {
                    Ok(stamp) => stamp.clone(),
                    Err(e) => e.clone(),
                };
                self.lib.history.insert(
                    0,
                    Record {
                        mcp:self.headless, transfer:true,
                        date: library::now(),
                        target: format!("{} · {}:{}", self.lib.model, net[0], net[1]),
                        title: title.clone(),
                        detail,
                        ok: result.is_ok(),
                    },
                );
                self.operation_logged();
                self.save();
                match result {
                    Err(e) => return self.fail(&title, e),
                    Ok(stamp) => {
                        self.nc.selected = Some(stamp.clone());
                        if let Err(e) = self.nc.history(&self.lib.net) {
                            return self.fail(&title, e);
                        }
                        return self.nc_event(Event::Select(stamp));
                    }
                }
            }
            _ => {}
        }
        let result = (|| -> Result<(), String> {
            match event {
                Event::Folder => {
                    let mut dir = root(net, profile)?;
                    if let Some(name) = &d.selected {
                        dir.push(name)
                    }
                    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    std::process::Command::new("explorer.exe")
                        .arg(dir)
                        .spawn()
                        .map_err(|e| e.to_string())?;
                }
                e @ (Event::Open | Event::OpenPath(_)) => {
                    let path=if let Event::OpenPath(path)=e {path} else {
                        let Some(path)=rfd::FileDialog::new()
                            .add_filter("GSK", &["par", "cmp", "wmp", "mco", "tmpl"])
                            .pick_file() else { return Ok(()); };
                        path
                    };
                    let ext = path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_uppercase();
                    d.kind = match ext.as_str() {
                        "PAR" | "TMPL" => 0,
                        "CMP" => 1,
                        "WMP" => 2,
                        "MCO" => 3,
                        _ => return Err(tr("Неизвестный формат").into()),
                    };
                    d.local = Some(path);
                    d.selected = None;
                    d.compare = None;
                    d.load(net, true)?;
                }
                Event::Select(name) => {
                    if !d.history.contains(&name) {
                        return Ok(());
                    }
                    d.selected = Some(name);
                    d.local = None;
                    d.compare = None;
                    d.load(net, true)?;
                }
                Event::Kind(i) if d.local.is_none() && i < profile.files().len() => {
                    d.kind = i;
                    d.compare = None;
                    d.load(net, false)?;
                }
                Event::Compare(name) => {
                    if name.as_ref().is_some_and(|s| !d.history.contains(s)) {
                        return Ok(());
                    }
                    d.compare = name;
                    if let Err(e) = d.load(net, false) {
                        d.compare = None;
                        d.previous.clear();
                        d.build();
                        return Err(e);
                    }
                }
                Event::Query(q) => {
                    d.query = q;
                    d.page = 0;
                    d.index_hex()
                }
                Event::Labelled(v) => {
                    d.labelled = v;
                    d.page = 0;
                }
                Event::Group(g) => {
                    d.group = g;
                    d.page = 0;
                }
                Event::Nonzero(v) => {
                    d.nonzero = v;
                    d.page = 0;
                }
                Event::Page(p) => d.page = p,
                Event::Raw(raw) => {
                    d.raw = raw;
                    d.query.clear();
                    d.build()
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(e) = result {
            return self.fail(tr("Снимки"), e);
        }
        scroll("nc-table", 0.)
    }
}

// The supplied 980MDc dictionary describes PRMV 1/4 only. Never index
// the independent type 6 banks by a panel parameter number.
pub struct Note {
    pub scope: &'static str,
    pub address: &'static str,
    pub number: &'static str,
    pub bit: Option<usize>,
    pub code: &'static str,
    pub text: &'static str,
}
fn mdc_scope(number: &str) -> &'static str {
    static SCOPES: std::sync::LazyLock<BTreeMap<u16, &'static str>> = std::sync::LazyLock::new(|| {
        include_str!("980mdc.map").lines().filter_map(|line| {
            let mut fields = line.split_whitespace();
            let id = fields.next()?.parse().ok()?;
            let scope = match fields.next()? {
                "1" | "2" => "common",
                "3" | "4" => "axis",
                "5" | "6" => "spindle",
                _ => return None,
            };
            Some((id, scope))
        }).collect()
    });
    number.parse::<u16>().ok().and_then(|n| SCOPES.get(&n).copied()).unwrap_or("")
}
pub fn notes() -> impl Iterator<Item = Note> {
    let lang = Language::active();
    include_str!("980mdc.tsv").lines().map(move |line| {
        let mut f = line.split('\t');
        let number = f.next().unwrap();
        let bit = f.next().unwrap().parse().ok();
        let code = f.next().unwrap();
        let text = f.nth(lang as usize).unwrap();
        Note {
            scope: mdc_scope(number),
            address: "",
            number,
            bit,
            code,
            text,
        }
    })
}

pub fn mdi_notes() -> impl Iterator<Item = Note> {
    let lang = Language::active();
    include_str!("980mdi.tsv").lines().map(move |line| {
        let mut f = line.split('\t');
        let number = f.next().unwrap();
        let address = f.next().unwrap();
        let code = f.next().unwrap();
        let text = f.nth(lang as usize).unwrap();
        Note {
            scope: "",
            number,
            address,
            code,
            text,
            bit: None,
        }
    })
}
impl Note {
    pub fn scope_label(&self) -> &'static str {
        match self.scope {
            "common" => tr("Общий"),
            "axis" => tr("Ось"),
            "spindle" => tr("Шпиндель"),
            "channel" => tr("Канал"),
            "machine" => tr("Станок"),
            _ => "",
        }
    }
}

// Per-bit rows describe panel numbers only. Keep the 980MDi snapshot address
// table independent: several bits share one panel number and no PRMV offset.
pub fn bit_notes(model: Model, number: u16) -> [Option<Note>; 8] {
    let mut bits = std::array::from_fn(|_| None);
    for note in guide_notes(model) {
        if note.number.parse::<u16>() == Ok(number)
            && let Some(b @ 0..=7) = note.bit
        {
            bits[b] = Some(note);
        }
    }
    bits
}

pub fn guide_notes(model: Model) -> Box<dyn Iterator<Item = Note>> {
    let source = match model {
        Model::Mdc => return Box::new(notes()),
        Model::Mdi => include_str!("980mdi-bits.tsv"),
        Model::Unselected => return Box::new(std::iter::empty()),
        Model::Tdc => include_str!("980tdc.tsv"),
        Model::Ttc => include_str!("980ttc.tsv"),
        Model::T => include_str!("988t.tsv"),
        Model::Ta => include_str!("988ta.tsv"),
        Model::Tc => include_str!("988tc.tsv"),
    };
    let lang = Language::active();
    let rows = source.lines().map(move |line| {
        let mut f = line.split('\t');
        Note {
            address: "",
            number: f.next().unwrap(),
            bit: f.next().unwrap().parse().ok(),
            code: f.next().unwrap(),
            scope: f.next().unwrap(),
            text: f.nth(lang as usize).unwrap(),
        }
    });
    if model == Model::Mdi {
        Box::new(mdi_notes().chain(rows))
    } else {
        Box::new(rows)
    }
}

pub fn guide_search(model: Model, query: &str) -> Vec<Note> {
    search_notes(model, query, true)
}

pub fn search_notes(model: Model, query: &str, include_address: bool) -> Vec<Note> {
    let q = query.trim().trim_start_matches(['№', '#']).trim().to_lowercase();
    let raw = q.strip_prefix('p').unwrap_or(&q).trim_start();
    let (digits, bit) = raw.split_once('.').map_or((raw, None), |(n, b)| (n, Some(b)));
    let number = digits.parse::<u16>().ok();
    let mut found: Vec<_> = guide_notes(model)
        .filter(|n| {
            if let Some(id) = number {
                let exact = n.number.parse::<u16>() == Ok(id);
                if let Some(b) = bit {
                    return exact && (b.is_empty() || b.parse::<usize>().is_ok_and(|v| n.bit == Some(v)));
                }
                return exact || n.number.contains(digits);
            }
            q.is_empty()
                || n.code.to_lowercase().contains(&q)
                || n.text.to_lowercase().contains(&q)
                || (include_address && n.address.to_lowercase().contains(&q))
                || n.scope_label().to_lowercase().contains(&q)
                || n.bit.is_some_and(|b| {
                    format!("b{b}") == q || format!("{} b{b}", n.number).contains(&q)
                })
        })
        .collect();
    if model == Model::Mdi {
        // Put the bit rows directly under the corresponding byte description.
        found.sort_by_key(|n| n.number);
    }
    if let Some(id) = number {
        found.sort_by_key(|n| n.number.parse::<u16>() != Ok(id));
    }
    found
}

fn mdi_label(n: &Note, estimated: bool) -> String {
    let mark = if estimated { "≈ " } else { "" };
    let code = if n.code == "-" {
        String::new()
    } else {
        format!(" · {}", n.code)
    };
    format!("{mark}№{}{code}   {}", n.number, n.text)
}
fn mdi_labels() -> BTreeMap<String, String> {
    // Manual numbers are documented, PRMV offsets are inferred. Never use these
    // display hints to modify data or translate addresses during transfer.
    mdi_notes()
        .filter(|n| n.address != "-")
        .map(|n| (n.address.to_owned(), mdi_label(&n, true)))
        .collect()
}
const LABEL_FILE: &str = "labels-prmv-1-6.json";
fn read_labels(dir: &Path) -> io::Result<BTreeMap<String, String>> {
    match fs::read(dir.join(LABEL_FILE)) {
        Ok(b) => serde_json::from_slice(&b).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e),
    }
}
fn description(id: usize, code: String) -> String {
    let number = format!("{id:03}");
    let mut lines = Vec::new();
    for n in notes().filter(|n| n.number == number) {
        if let Some(bit) = n.bit {
            lines.push(format!("b{bit}  ·  {}   {}", n.code, n.text));
        } else {
            return format!("{}  ·  {}", n.code, n.text);
        }
    }
    if lines.is_empty() {
        code
    } else {
        lines.join("\n")
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_labels_follow_model_language_and_wire_bit_order() {
        for language in Language::ALL {
            language.activate_local();
            for (model, expected) in Model::ALL.into_iter().zip([139, 135, 132, 159, 187, 212, 268]) {
                let bits = guide_notes(model).filter(|n| n.bit.is_some()).collect::<Vec<_>>();
                assert_eq!(bits.len(), expected, "{model}");
                assert!(bits.iter().all(|n| !n.text.trim().is_empty() && n.text != "-"));
            }
            let rows = guide_search(Model::Mdi, "P701.3");
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].code, "MODBUS");
            assert!(rows[0].text.contains("Modbus TCP"));
            assert_eq!(bit_notes(Model::Mdi, 780)[4].as_ref().unwrap().code, "GLINK");
            assert!(bit_notes(Model::Mdi, 701)[7].is_none());
            assert!(bit_notes(Model::Mdc, 701)[3].is_none());
            assert_eq!(bit_notes(Model::Mdi, 187)[7].as_ref().unwrap().scope, "axis");
            assert_eq!(bit_notes(Model::Tdc, 1)[0].as_ref().unwrap().code, "INI");
            assert!(bit_notes(Model::Mdi, 1)[0].is_none());
        }
        Language::Russian.activate_local();
        let alarm = bit_notes(Model::Mdi, 172);
        assert!(alarm[3].as_ref().unwrap().text.contains("0 — вкл., 1 — выкл."));
        let freq = bit_notes(Model::Mdi, 10);
        for (i, note) in freq.iter().enumerate() {
            assert!(note.as_ref().unwrap().text.ends_with(&format!("1 — {} kpps", 1 << i)));
        }
        assert!(guide_search(Model::Mdi, "P0800.2")[0].text.contains("110 RU"));
    }

    #[test]
    fn guides_are_model_specific() {
        for (model, expected) in Model::ALL.into_iter().zip([223, 294, 224, 271, 305, 372, 439]) {
            let rows = guide_search(model, "");
            assert_eq!(rows.len(), expected, "{model}");
            let mut seen = std::collections::BTreeSet::new();
            for n in rows {
                let id = n.number.parse::<u16>().unwrap();
                assert!(seen.insert((id, n.bit)), "{model} {id}");
                assert!(n.bit.is_none_or(|b| b < 8));
                if !matches!(model, Model::Mdi | Model::Mdc) {
                    assert!(!n.scope_label().is_empty() && n.address.is_empty());
                }
            }
        }
        assert_eq!(guide_search(Model::Tdc, "№1.0")[0].scope, "common");
        assert_eq!(guide_search(Model::Ttc, "P0001.0")[0].scope, "channel");
        assert_eq!(guide_search(Model::Ta, "P930.2")[0].code, "MODBUS");
        assert_eq!(guide_search(Model::Ta, "0930 b2")[0].code, "MODBUS");
        assert!(guide_search(Model::Tc, "P930.2").is_empty());
        assert_eq!(guide_search(Model::Ta, "labtune")[0].bit, Some(3));
        assert_eq!(guide_search(Model::Mdi, "#701")[0].number, "0701");
    }

    #[test]
    fn ncdata_hint_is_specific() {
        let denied = || gsk::Error::Remote {
            operation: 6,
            code: 0x801A,
        };
        assert!(transfer::read_error("/user/NCDATA/PARAM.PAR", denied()).contains("EDIT"));
        assert!(!transfer::read_error("/user/NCPROG/O1.CNC", denied()).contains("EDIT"));
        assert!(
            !transfer::read_error(
                DIR_NC,
                gsk::Error::Remote {
                    operation: 6,
                    code: 0x8018
                }
            )
            .contains("EDIT")
        );
    }
    #[test]
    fn tables_and_reset() {
        let mut b = b"TSET\0\0\x02\0\x1c\0\0\0M\x02\x02\0\x10\x27\0\0".to_vec();
        b.resize(60, 0);
        b[28..32].copy_from_slice(&(-12345i32).to_le_bytes());
        b[56..60].copy_from_slice(&(-980i32).to_le_bytes());
        let crc = crc32fast::hash(&b[28..]);
        b[24..28].copy_from_slice(&crc.to_le_bytes());
        let t = decode(1, &b).unwrap();
        assert_eq!(t["T001"].1, "-1.2345\t0.0000\t0.0000\t0.0000");
        assert_eq!(t["T002"].1, "0.0000\t0.0000\t0.0000\t-0.0980");
        for end in 0..b.len() {
            assert!(decode(1, &b[..end]).is_err());
        }
        let old = b.clone();
        b[56..60].fill(0);
        assert!(decode(1, &b).is_err());
        let crc = crc32fast::hash(&b[28..]);
        b[24..28].copy_from_slice(&crc.to_le_bytes());
        let mut d = Data {
            kind: 1,
            current: b,
            previous: old,
            nonzero: true,
            ..Default::default()
        };
        d.build();
        assert_eq!(d.filtered().1[0].id, "T002");
        let mut pitch = b"WRM1\0\0\x01\0\x18\0\0\0T\x01\x01\0".to_vec();
        pitch.resize(24, 0);
        pitch.extend((-7i32).to_le_bytes());
        let crc = crc32fast::hash(&pitch[24..]);
        pitch[20..24].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(decode(2, &pitch).unwrap()["0000"].1, "-7");
        pitch[24] = 0;
        assert!(decode(2, &pitch).is_err());
    }
    #[test]
    fn local_snapshot_tables() {
        let Some(root) = std::env::var_os("GSK_TEST_SNAPSHOTS") else {
            return;
        };
        let mut checked = 0;
        for dir in fs::read_dir(root).unwrap().flatten() {
            if !dir.path().is_dir() {
                continue;
            }
            for (kind, name) in Model::Mdc.files().iter().enumerate() {
                let file = dir.path().join(name);
                if !file.is_file() {
                    continue;
                }
                let mut d = Data::new(Model::Mdc);
                d.kind = kind;
                d.local = Some(file);
                d.load(&Default::default(), false).unwrap();
                assert!(!d.raw, "{name} {}", d.warning);
                eprintln!("{name} {} rows, {} visible", d.rows.len(), d.filtered().0);
                if kind == 0 && d.current[6] == 6 {
                    assert_eq!(d.rows.len(), 3000);
                    assert!(
                        d.rows
                            .iter()
                            .any(|e| e.id == "AW038" && e.label.contains("AX_NAMEx"))
                    );
                    assert!(d.rows.iter().any(|e| e.id == "B002"
                        && e.label.contains("≈ №0003")
                        && e.label.contains("PCOMP")));
                    eprintln!(
                        "{} nonzero labelled",
                        d.rows
                            .iter()
                            .filter(|e| e.label.starts_with('≈')
                                && e.value.bytes().any(|b| matches!(b, b'1'..=b'9')))
                            .count()
                    );
                    d.nonzero = false;
                    d.query = "pecmin".into();
                    assert_eq!(d.filtered().1[0].id, "AW052");
                    d.query.clear();
                }
                checked += 1;
            }
        }
        assert!(checked > 0);
        eprintln!("checked {checked} files");
    }

    #[test]
    fn mdi_dictionary_and_local_labels() {
        let mut numbers = std::collections::BTreeSet::new();
        let mut addresses = std::collections::BTreeSet::new();
        for n in mdi_notes() {
            assert!(numbers.insert(n.number));
            assert!(n.number.len() == 4 && n.number.parse::<usize>().is_ok());
            if n.address != "-" {
                assert!(addresses.insert(n.address));
            }
            assert!(!n.text.is_empty());
        }
        assert_eq!(numbers.len(), 159);
        assert_eq!(addresses.len(), 44);
        let mut b = vec![0; 25048];
        b[..18].copy_from_slice(b"PRMV\x01\0\x06\0\x30\0\0\0\x06\0\x03\0\x10\x27");
        b[18..30].copy_from_slice(&[244, 1].repeat(6));
        let crc = crc32fast::hash(&b[48..]);
        b[44..48].copy_from_slice(&crc.to_le_bytes());
        let mut d = Data {
            current: b.clone(),
            ..Data::new(Model::Mdc)
        };
        d.build();
        let get = |d: &Data, id: &str| d.rows.iter().find(|e| e.id == id).unwrap().label.clone();
        for (id, num) in [
            ("AW011", "0045"),
            ("W004", "0029"),
            ("AW039", "1022"),
            ("AW057", "0044"),
        ] {
            assert!(get(&d, id).starts_with(&format!("≈ №{num}")));
        }
        d.labelled = true;
        assert_eq!(d.filtered().0, 44);
        d.query = "№0045".into();
        assert_eq!(d.filtered().1[0].id, "AW011");
        d.query.clear();
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(LABEL_FILE), r#"{"AW011":"0045"}"#).unwrap();
        d.overrides = read_labels(dir.path()).unwrap();
        d.build();
        assert!(get(&d, "AW011").starts_with("№0045"));
        assert_eq!(d.current, b);
        d.overrides.clear();
        d.build();
        assert!(get(&d, "AW011").starts_with("≈ №0045"));
        assert_eq!(read_labels(dir.path()).unwrap()["AW011"], "0045");
    }
    #[test]
    fn parameter_dictionary() {
        let mut seen = std::collections::BTreeSet::new();
        for n in notes() {
            assert!(seen.insert((n.number, n.bit)));
            assert!(!n.code.is_empty() && !n.text.is_empty());
            assert!(n.bit.is_none_or(|b| b < 8));
        }
        assert_eq!(seen.len(), 223);
        for line in include_str!("980mdc.map").lines().filter(|l| !l.is_empty()) {
            let mut f = line.split_whitespace();
            let id = f.next().unwrap().parse::<usize>().unwrap();
            let key = format!("{id:03}");
            let bits = matches!(f.next(), Some("1" | "3"));
            assert!(
                notes().any(|n| n.number == key && n.bit.is_some() == bits),
                "{key}"
            );
        }
        assert!(description(3, String::new()).contains("b5  ·  PCOMP"));
        assert!(description(164, String::new()).contains("M29RTSPD"));
        for line in include_str!("980mdc.tsv")
            .lines()
            .chain(include_str!("980mdi.tsv").lines())
        {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 3 + Language::ALL.len());
            for lang in Language::ALL {
                let desc = fields[3 + lang as usize];
                assert!(!desc.trim().is_empty() && !desc.contains("PDF"), "{line}");
            }
        }
    }
    #[test]
    fn template_and_crc() {
        let path = Path::new(r"C:\Program Files (x86)\GSKComm-M\Support\980MDc\param.tmpl");
        let mut b = vec![0; 25048];
        b[..18].copy_from_slice(b"PRMV\x01\0\x04\0\x30\0\0\0\x06\0\x03\0\x10\x27");
        b[18..30].copy_from_slice(&[244, 1].repeat(6));
        b[48 + 504] = 100;
        let crc = crc32fast::hash(&b[48..]);
        b[44..48].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(params(&b).unwrap()["024"].1, "100");
        if path.is_file() {
            b = fs::read(path).unwrap();
            let rows = params(&b).unwrap();
            assert_eq!(rows.len(), 119);
            assert_eq!(rows["001"].1, "00010000");
            assert_eq!(rows["024"].1, "100");
            assert_eq!(rows["224"].1, "3");
            assert!(rows["022"].1.starts_with("7600  7600"));
            assert!(rows["225"].1.starts_with("88  89  90"));
            assert_eq!(rows["037"].1, "9999  9999  9999");
        }
        let mut data = Data {
            current: b.clone(),
            previous: b,
            ..Default::default()
        };
        data.current[48 + 504] = 90;
        assert!(params(&data.current).is_err());
        let crc = crc32fast::hash(&data.current[48..]);
        data.current[44..48].copy_from_slice(&crc.to_le_bytes());
        data.build();
        assert_eq!(data.rows.len(), 1);
        assert_eq!(data.rows[0].id, "024");
        assert_eq!(data.rows[0].old, "100");
        assert_eq!(data.rows[0].value, "90");
    }
    #[test]
    fn variables_and_binary_changes() {
        let tools = decode(1, b"Tool;Length;Wear\nT3;14.5;-0.05").unwrap();
        assert_eq!(tools["T003"].1, "Length 14.5   Wear -0.05");
        assert_eq!(
            decode(2, b"Point,X,Y\n0,1,-1").unwrap()["00000"].1,
            "X 1   Y -1"
        );
        assert!(decode(1, b"\x00\x01").is_err());
        let mut d = Data {
            kind: 3,
            current: b"#100=1.5\n#500=-2;".to_vec(),
            previous: b"#100=1.5\n#200=0".to_vec(),
            ..Default::default()
        };
        d.build();
        assert_eq!(d.rows.len(), 2);
        d.current = vec![0; 17];
        d.previous = vec![0; 16];
        d.build();
        assert!(d.raw);
        assert_eq!(d.filtered().1[0].id, "000010");
        d.query = "FF".into();
        d.index_hex();
        assert_eq!(d.filtered().0, 0);
    }
    #[test]
    #[ignore = "run with python test_gui.py"]
    fn denied_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::new(std::net::Ipv4Addr::LOCALHOST);
        cfg.port = std::env::var("GSK_DENIED_PORT").unwrap().parse().unwrap();
        cfg.local_port = 0;
        let msg = capture(cfg, dir.path(), Model::Mdi, Meter::default()).unwrap_err();
        assert!(
            msg.contains("PARAM.PAR")
                && msg.contains("0x801A")
                && msg.contains("0x06")
                && msg.contains("EDIT"),
            "{msg}"
        );
        assert!(msg.contains(tr("ЧПУ запрещает передачу файла в текущем режиме или состоянии. Повторите после завершения обработки.")));
        assert!(!msg.contains("controller rejected"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
    #[test]
    #[ignore = "run with python test_gui.py"]
    fn read_only_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::new(std::net::Ipv4Addr::LOCALHOST);
        cfg.port = std::env::var("GSK_DATA_PORT").unwrap().parse().unwrap();
        cfg.local_port = 0;
        let files = Model::Mdi.files();
        let name = capture(cfg, dir.path(), Model::Mdi, Meter::default()).unwrap();
        assert!(chrono::NaiveDateTime::parse_from_str(&name, "%Y-%m-%d %H-%M-%S%.3f").is_ok());
        let p = dir.path().join(name);
        assert_eq!(fs::read_dir(&p).unwrap().count(), 3);
        assert_eq!(read(&p.join(files[0])).unwrap().len(), 1804);
        assert_eq!(read(&p.join(files[1])).unwrap(), b"offsets");
        assert_eq!(read(&p.join(files[2])).unwrap(), b"pitch");
        assert!(!p.join(files[3]).exists());
    }
}
