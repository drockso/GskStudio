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
    Folder,
    Select(String),
    Kind(usize),
    Compare(Option<String>),
    Query(String),
    Raw(bool),
    Page(usize),
    Done(Result<String, String>),
}
#[derive(Default)]
pub struct Data {
    profile: Model,
    pub history: Vec<String>,
    pub selected: Option<String>,
    pub compare: Option<String>,
    pub kind: usize,
    pub query: String,
    pub page: usize,
    pub raw: bool,
    pub local: Option<PathBuf>,
    pub current: Vec<u8>,
    pub previous: Vec<u8>,
    offsets: Vec<usize>,
    pub rows: Vec<Entry>,
    pub warning: String,
    pub availability: [bool; 4],
}
pub struct Entry {
    pub id: String,
    pub label: String,
    pub value: String,
    pub old: String,
}
type Values = BTreeMap<String, (String, String)>;

fn root(net: &[String; 3], profile: Model) -> Result<PathBuf, String> {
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
    match e {
        gsk::Error::Cancelled => tr("Операция отменена").into(),
        gsk::Error::Timeout { .. } => {
            tr("Станок не ответил вовремя. Проверьте адрес, порт и подключение к сети.").into()
        }
        _ => e.to_string(),
    }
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
fn capture(cfg: Config, dir: &Path, profile: Model) -> Result<String, String> {
    profile.check_network()?;
    let cancel = cfg.cancelled.clone();
    let mut client = Client::connect(cfg).map_err(error)?;
    let listing = client.list(DIR_NC).map_err(error)?;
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
        let mut bytes = Buffer::default();
        let size = client
            .receive(&format!("{DIR_NC}/{}", f.name), &mut bytes)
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
        || !b.starts_with(b"PRMV\x01\0\x04\0\x30\0\0\0\x06\0\x03\0\x10\x27")
        || b[18..30] != [244, 1].repeat(6)
    {
        return Err(tr("Неизвестный формат"));
    }
    let body = &b[48..];
    if crc32fast::hash(body).to_le_bytes() != b[44..48] {
        return Err(tr("Ошибка CRC32"));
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
fn decode(kind: usize, b: &[u8]) -> Result<Values, &'static str> {
    match kind {
        0 => params(b),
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
    fn load(&mut self, net: &[String; 3], first: bool) -> Result<(), String> {
        self.offsets.clear();
        self.current.clear();
        self.previous.clear();
        self.rows.clear();
        self.warning.clear();
        self.page = 0;
        self.query.clear();
        self.raw = false;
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
        let mut add = |entry: Entry| {
            if !q.is_empty()
                && !format!("{} {} {} {}", entry.id, entry.label, entry.value, entry.old)
                    .to_lowercase()
                    .contains(&q)
            {
                return;
            }
            if count / PAGE == self.page {
                page.push(entry)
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
                add(Entry {
                    id: e.id.clone(),
                    label: e.label.clone(),
                    value: e.value.clone(),
                    old: e.old.clone(),
                })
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
                return Task::perform(async move { capture(cfg, &dir, profile) }, |r| {
                    Msg::Nc(Event::Done(r))
                });
            }
            Event::Done(result) => {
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
                        date: library::now(),
                        target: format!("{} · {}:{}", self.lib.model, net[0], net[1]),
                        title: title.clone(),
                        detail,
                        ok: result.is_ok(),
                    },
                );
                self.lib.history.truncate(150);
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
                Event::Open => {
                    let Some(path) = rfd::FileDialog::new()
                        .add_filter("GSK", &["par", "cmp", "wmp", "mco", "tmpl"])
                        .pick_file()
                    else {
                        return Ok(());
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
            return self.fail(tr("Данные ЧПУ"), e);
        }
        scroll("nc-table", 0.)
    }
}

fn description(id: usize, code: String) -> String {
    let (ru, en) = match id {
        15 => ("Множитель команды", "Command multiplier"),
        16 => ("Делитель команды", "Command divisor"),
        21 => ("Напряжение шпинделя", "Spindle voltage"),
        22 => (
            "Максимальная скорость быстрого хода",
            "Rapid traverse limit",
        ),
        23 => (
            "Постоянная времени быстрого хода",
            "Rapid traverse time constant",
        ),
        24 => ("Начальная рабочая подача", "Initial cutting feed"),
        25 => ("Подача холостого прогона", "Dry run feed"),
        27 => ("Предельная рабочая подача", "Cutting feed limit"),
        28 => ("Начальная подача резьбонарезания", "Initial threading feed"),
        29 => ("Разгон и торможение", "Acceleration and deceleration"),
        30 => ("Начальная скорость подачи", "Initial feed speed"),
        32 => ("Скорость позиционирования", "Positioning speed"),
        33 => ("Медленный выход в ноль", "Low reference return speed"),
        34 => ("Компенсация люфта", "Backlash compensation"),
        36 => (
            "Компенсация напряжения шпинделя",
            "Spindle voltage compensation",
        ),
        37..=40 => (
            "Предельные обороты шпинделя по диапазону",
            "Spindle speed limit by gear",
        ),
        41 => ("Начальная ручная подача", "Initial jog feed"),
        42 => ("Постоянная времени ручной подачи", "Jog time constant"),
        43 => ("Шаг нумерации кадров", "Sequence number increment"),
        44 => ("Скорость последовательного порта", "Serial baud rate"),
        45 => ("Верхний предел координаты", "Upper coordinate limit"),
        46 => ("Нижний предел координаты", "Lower coordinate limit"),
        47 => ("Предел скорости маховика", "Handwheel speed limit"),
        48 => ("Подача винтовой интерполяции", "Helical interpolation feed"),
        49 => ("Отвод инструмента", "Tool retraction"),
        50..=51 => ("Параметр постоянного цикла", "Canned cycle setting"),
        52 => (
            "Ориентация шпинделя G76 / G87",
            "Spindle orientation G76 / G87",
        ),
        60..=65 => (
            "Скорость двигателя и переключение диапазонов",
            "Motor speed and gear selection",
        ),
        70 => ("Импульсы энкодера шпинделя", "Spindle encoder pulses"),
        71 => ("Длительность сигнала сброса", "Reset signal duration"),
        72 => ("Задержка сигнала SAR", "SAR delay"),
        83 => ("Начальный номер инструмента", "Initial tool number"),
        84 => ("Максимальный номер инструмента", "Maximum tool number"),
        90..=93 => ("Масштабирование", "Scaling"),
        96 => (
            "Первая точка компенсации шага",
            "First pitch compensation point",
        ),
        97 => (
            "Последняя точка компенсации шага",
            "Last pitch compensation point",
        ),
        98 => (
            "Опорная точка компенсации шага",
            "Pitch compensation origin",
        ),
        99 => ("Интервал компенсации шага", "Pitch compensation interval"),
        106 => ("Допуск скорости шпинделя", "Spindle speed tolerance"),
        110..=111 => ("Передаточное отношение энкодера", "Encoder gearing"),
        113 => (
            "Скорость возврата в референтную точку",
            "Reference return speed",
        ),
        114 => ("Смещение машинного нуля", "Machine zero offset"),
        115 => ("Задержка переключения диапазона", "Gear shift delay"),
        120..=123 => ("Координата референтной точки", "Reference point coordinate"),
        150..=152 => ("Вызов подпрограмм через M-коды", "M-code subprograms"),
        154..=155 => ("Допуск коррекции радиуса", "Radius compensation tolerance"),
        160..=161 | 165..=170 => ("Жёсткое резьбонарезание", "Rigid tapping"),
        162..=163 => (
            "Разгон и торможение оси Cs",
            "Cs axis acceleration and deceleration",
        ),
        179 => ("Угол поворота", "Rotation angle"),
        216 => ("Приращение за оборот", "Increment per revolution"),
        219 => ("Группа сигналов оси ПЛК", "PLC axis signal group"),
        224 => ("Число осей", "Axis count"),
        225 => ("Коды имён осей", "Axis name codes"),
        226 => ("Номер сервооси", "Servo axis number"),
        230 => ("Атрибут оси", "Axis attribute"),
        _ => return code,
    };
    format!(
        "{} · {code}",
        if Language::active() == Language::Russian {
            ru
        } else {
            en
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn read_only_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::new(std::net::Ipv4Addr::LOCALHOST);
        cfg.port = std::env::var("GSK_DATA_PORT").unwrap().parse().unwrap();
        cfg.local_port = 0;
        let files = Model::Mdi.files();
        let name = capture(cfg, dir.path(), Model::Mdi).unwrap();
        assert!(chrono::NaiveDateTime::parse_from_str(&name, "%Y-%m-%d %H-%M-%S%.3f").is_ok());
        let p = dir.path().join(name);
        assert_eq!(fs::read_dir(&p).unwrap().count(), 3);
        assert_eq!(read(&p.join(files[0])).unwrap().len(), 1804);
        assert_eq!(read(&p.join(files[1])).unwrap(), b"offsets");
        assert_eq!(read(&p.join(files[2])).unwrap(), b"pitch");
        assert!(!p.join(files[3]).exists());
    }
}
