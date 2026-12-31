use super::*;
use crate::nc_text::{Action as Input, Content, Cursor, Position};
#[path = "remote_edit.rs"]
pub mod remote_edit;
use std::{
    fs,
    io::{self, Write},
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub enum Event {
    Show,
    Selected,
    Open,
    New,
    Tab(usize),
    CloseTab(usize),
    ToggleOutline,
    ShowComments(bool),
    Leave,
    Go(usize),
    Close,
    Discard,
    Cancel,
    Back,
    Edit(Input),
    Save(bool),
    History(bool),
    Zoom(i8),
    Tool(Tool),
    Query(String),
    Replacement(String),
    Next(bool),
    Replace(bool),
    Number(bool),
    Send,
    CopyPath,
    Exit,
    Check,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tool {
    #[default]
    None,
    Find,
    Replace,
    Line,
    Blocks,
    Cam,
}

#[derive(Default)]
pub struct Workspace {
    pub active: bool,
    checking: bool,
    pub docs: Vec<Document>,
    pub index: usize,
    pub tool: Tool,
    pub query: String,
    pub replacement: String,
    pub message: String,
    pub zoom: i8,
    pub hide_outline: bool,
    pub closing: bool,
    exiting: bool,
    pub waiting: Vec<PathBuf>,
    pub inbox: Option<Arc<cam::Inbox>>,
}

#[derive(Default, Debug, Clone, Copy)]
enum Encoding {
    #[default]
    Utf8,
    Bom,
    Win1251,
}

#[derive(Default)]
struct Format {
    encoding: Encoding,
    eol: &'static str,
}
impl Format {
    fn decode(bytes: &[u8]) -> io::Result<(Self, String)> {
        if bytes.contains(&0) {
            return Err(io::Error::other(tr("Нужен текстовый файл G-кода")));
        }
        let (encoding, text) = if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
            (
                Encoding::Bom,
                std::str::from_utf8(rest)
                    .map_err(io::Error::other)?
                    .to_string(),
            )
        } else if let Ok(s) = std::str::from_utf8(bytes) {
            (Encoding::Utf8, s.to_owned())
        } else {
            let (s, errors) = encoding_rs::WINDOWS_1251.decode_without_bom_handling(bytes);
            if errors {
                return Err(io::Error::other(tr("Нужен текстовый файл G-кода")));
            }
            (Encoding::Win1251, s.into_owned())
        };
        let eol = if text.contains("\r\n") || !text.contains(['\r', '\n']) {
            "\r\n"
        } else if text.contains('\n') {
            "\n"
        } else {
            "\r"
        };
        Ok((Self { encoding, eol }, lf(&text)))
    }
    fn encode(&self, text: &str) -> io::Result<Vec<u8>> {
        let s = lf(text).replace('\n', self.eol);
        Ok(match self.encoding {
            Encoding::Utf8 => s.into_bytes(),
            Encoding::Bom => [b"\xef\xbb\xbf".as_slice(), s.as_bytes()].concat(),
            Encoding::Win1251 => {
                let (data, _, errors) = encoding_rs::WINDOWS_1251.encode(&s);
                if errors {
                    return Err(io::Error::other(tr("Есть символы вне Windows-1251")));
                }
                data.into_owned()
            }
        })
    }
}
fn lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

struct Snapshot {
    text: String,
    cursor: Cursor,
}
fn remember(stack: &mut Vec<Snapshot>, s: Snapshot) {
    stack.push(s);
    while stack.len() > 1
        && (stack.len() > 100
            || stack.iter().map(|s| s.text.len()).sum::<usize>() > 32 * 1024 * 1024)
    {
        stack.remove(0);
    }
}

pub struct Document {
    pub remote: Option<remote_edit::Source>,
    pub path: Option<PathBuf>,
    draft_of: Option<PathBuf>,
    generation: u64,
    pub content: Content,
    pub conflict: bool,
    original: Vec<u8>,
    format: Format,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    typing: Option<Instant>,
    pub dirty: bool,
    pub outline: Vec<(usize, String, String)>,
    outline_stale: bool,
    stamp: Option<Stamp>,
}

type Stamp = (u64, std::time::SystemTime);
fn generation() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct Change {
    generation: u64,
    result: Result<(Vec<u8>, Option<Stamp>), String>,
}

// Check metadata off the UI thread, then wait for a writer to finish before reading.
fn read_changes(files: Vec<(u64, PathBuf, Option<Stamp>)>, force: bool) -> Vec<Change> {
    let pending: Vec<_> = files
        .into_iter()
        .filter_map(|(id, path, old)| {
            let now = stamp(&path);
            (force || now != old || now.is_none()).then_some((id, path, now))
        })
        .collect();
    if !pending.is_empty() {
        std::thread::sleep(Duration::from_millis(120))
    }
    pending
        .into_iter()
        .filter_map(|(generation, path, before)| {
            if stamp(&path) != before {
                return None;
            }
            let result = Document::read(&path).map_err(|e| format!("{} · {e}", basename(&path)));
            if stamp(&path) != before {
                return None;
            }
            Some(Change { generation, result })
        })
        .collect()
}

fn stamp(p: &Path) -> Option<Stamp> {
    let m = fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}
fn same(a: &Path, b: &Path) -> bool {
    a == b
        || (cfg!(windows)
            && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
        || fs::canonicalize(a).is_ok_and(|p| fs::canonicalize(b).ok() == Some(p))
}

impl Document {
    pub(crate) fn new() -> Self {
        Self {
            remote: None,
            path: None,
            draft_of: None,
            generation: generation(),
            content: Content::new(),
            conflict: false,
            original: vec![],
            format: Format {
                encoding: Encoding::Utf8,
                eol: "\r\n",
            },
            undo: vec![],
            redo: vec![],
            typing: None,
            dirty: false,
            outline: vec![],
            outline_stale: false,
            stamp: None,
        }
    }
    fn read(path: &Path) -> io::Result<(Vec<u8>, Option<Stamp>)> {
        let meta = fs::metadata(path)?;
        if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
            return Err(io::Error::other(tr("Нужен текстовый файл G-кода до 16 МБ")));
        }
        let bytes = fs::read(path)?;
        let version = meta.modified().ok().map(|t| (meta.len(), t));
        if bytes.len() as u64 != meta.len() || stamp(path) != version {
            return Err(io::Error::other(tr("Файл изменился во время чтения")));
        }
        Ok((bytes, version))
    }
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let (bytes, version) = Self::read(path)?;
        Self::from_disk(path, bytes, version)
    }
    fn from_disk(path: &Path, original: Vec<u8>, version: Option<Stamp>) -> io::Result<Self> {
        let (format, text) = Format::decode(&original)?;
        Ok(Self {
            content: Content::with_text(&text),
            outline: outline(&text),
            format,
            original,
            path: Some(path.to_owned()),
            stamp: version,
            ..Self::new()
        })
    }
    pub fn outline_items(
        &self,
        hide_comments: bool,
    ) -> impl Iterator<Item = &(usize, String, String)> {
        self.outline
            .iter()
            .filter(move |(_, name, _)| !hide_comments || !name.is_empty())
            .take(500)
    }
    pub fn name(&self) -> String {
        if let Some(src)=&self.remote {return src.name.clone()}
        if let Some(path) = &self.draft_of {
            return format!("{} · {}", tr("Черновик"), basename(path));
        }
        self.path
            .as_deref()
            .map(basename)
            .unwrap_or_else(|| tr("Без имени").into())
    }
    pub fn saved_hash(&self) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(&self.original))
    }
    pub fn encoding(&self) -> String {
        let enc = match self.format.encoding {
            Encoding::Utf8 => "UTF-8",
            Encoding::Bom => "UTF-8 BOM",
            Encoding::Win1251 => "Windows-1251",
        };
        let end = match self.format.eol {
            "\n" => "LF",
            "\r" => "CR",
            _ => "CRLF",
        };
        format!("{enc}   ·   {end}")
    }
    fn unchanged(&self) -> bool {
        self.path
            .as_ref()
            .is_some_and(|p| fs::read(p).is_ok_and(|v| v == self.original))
    }
    fn save(&mut self, path: &Path) -> io::Result<()> {
        self.persist_document(path, false)
    }
    pub(crate) fn mark_uploaded(&mut self) {
        if let Ok(bytes)=self.export_bytes(){
            self.original=bytes;
            self.dirty=false;
            self.conflict=false;
        }
    }
    pub(crate) fn export_bytes(&self)->io::Result<Vec<u8>> {
        if !self.dirty && self.path.is_some() {Ok(self.original.clone())} else {self.format.encode(&self.content.text())}
    }
    pub(crate) fn persist_document(&mut self, path: &Path, new_file: bool) -> io::Result<()> {
        let bytes=self.export_bytes()?;
        let current = self.path.as_ref().is_some_and(|p| same(p, path));
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        if current && !self.unchanged() {
            self.conflict = true;
            return Err(io::Error::other(tr(
                "Файл изменён на диске. Сохраните копию.",
            )));
        }
        if new_file {
            tmp.persist_noclobber(path)?;
        } else {
            tmp.persist(path)?;
        }
        self.original = bytes;
        self.generation = generation();
        self.draft_of = None;
        self.stamp = stamp(path);
        self.remote = None;
        self.path = Some(path.to_owned());
        self.dirty = false;
        self.conflict = false;
        self.typing = None;
        Ok(())
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: lf(&self.content.text()),
            cursor: self.content.cursor(),
        }
    }
    fn edit(&mut self, a: Input) {
        let typing = matches!(a, Input::Edit(iced::widget::text_editor::Edit::Insert(_)));
        if a.is_edit() {
            if !typing
                || !self
                    .typing
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(750))
            {
                let s = self.snapshot();
                remember(&mut self.undo, s);
                self.typing = typing.then(Instant::now)
            }
            self.redo.clear();
            self.dirty = true;
            self.outline_stale = true;
        }
        if !typing {
            self.typing = None
        }
        self.content.perform(a);
    }
    fn restore(&mut self, s: Snapshot) {
        self.typing = None;
        self.dirty = self.draft_of.is_some()
            || self
                .format
                .encode(&s.text)
                .map_or(true, |v| v != self.original);
        self.outline = outline(&s.text);
        self.outline_stale = false;
        self.content = Content::with_text(&s.text);
        self.content.move_to(s.cursor);
    }
    pub(crate) fn history(&mut self, redo: bool) {
        let stack = if redo { &mut self.redo } else { &mut self.undo };
        if let Some(s) = stack.pop() {
            let now = self.snapshot();
            remember(if redo { &mut self.undo } else { &mut self.redo }, now);
            self.restore(s)
        }
    }
    pub(crate) fn transform(&mut self, text: String) {
        let old = self.snapshot();
        if old.text == text {
            return;
        }
        let line = old.cursor.position.line.min(text.matches('\n').count());
        remember(&mut self.undo, old);
        self.redo.clear();
        self.restore(Snapshot {
            text,
            cursor: Cursor {
                position: Position { line, column: 0 },
                selection: None,
            },
        })
    }
    fn goto(&mut self, line: usize) {
        if line < self.content.line_count() {
            self.typing = None;
            if self.content.cursor().selection.is_some() {
                self.content
                    .perform(Input::Move(iced::widget::text_editor::Motion::Home));
            }
            self.content.move_to(Cursor {
                position: Position { line, column: 0 },
                selection: None,
            });
        }
    }
    fn find(&mut self, term: &str, back: bool) -> bool {
        if term.is_empty() {
            return false;
        }
        let cur = self.content.cursor();
        let pos = cur.position;
        let mut first = None;
        let mut target = None;
        for (line, l) in self.content.lines().enumerate() {
            for (column, _) in l.text.match_indices(term) {
                let a = Position { line, column };
                let b = Position {
                    line,
                    column: column + term.len(),
                };
                let range = Cursor {
                    position: b,
                    selection: Some(a),
                };
                if first.is_none() || back {
                    first = Some(range)
                }
                if back {
                    let before = cur.selection.unwrap_or(pos);
                    if (line, b.column) <= (before.line, before.column) {
                        target = Some(range)
                    }
                } else if (line, column) >= (pos.line, pos.column) {
                    target = Some(range);
                    break;
                }
            }
            if !back && target.is_some() {
                break;
            }
        }
        if let Some(c) = target.or(first) {
            self.content.move_to(c);
            self.typing = None;
            true
        } else {
            false
        }
    }
}

// Index real NC words, ignoring tool lists and other comments.
fn words(line: &str) -> String {
    let mut depth = 0usize;
    let mut s = String::new();
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => break,
            _ if depth == 0 && !c.is_whitespace() => s.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    s
}
fn outline(text: &str) -> Vec<(usize, String, String)> {
    let mut list: Vec<(usize, String, String)> = vec![];
    let mut previous = false;
    let mut markers = 0;
    let mut depth = 0usize;
    for (i, line) in text.lines().enumerate() {
        if depth == 0
            && !line
                .bytes()
                .any(|c| matches!(c.to_ascii_uppercase(), b'(' | b';' | b'O' | b'T' | b'M'))
        {
            previous = false;
            continue;
        }
        let mut code = String::new();
        let mut note = String::new();
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match c {
                '(' => {
                    depth += 1;
                    if !note.is_empty() {
                        note.push(' ')
                    }
                }
                ')' if depth > 0 => depth -= 1,
                ';' if depth == 0 => {
                    note.push(' ');
                    note.push_str(chars.as_str());
                    break;
                }
                _ if depth > 0 => note.push(c),
                _ if !c.is_whitespace() => code.push(c.to_ascii_uppercase()),
                _ => {}
            }
        }
        let note = note.trim();
        let b = code.as_bytes();
        let marker = b.iter().enumerate().find_map(|(j, &word)| {
            if !matches!(word, b'T' | b'O' | b'M') || j > 0 && b[j - 1].is_ascii_alphabetic() {
                return None;
            }
            let end = j + 1 + b[j + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            if end == j + 1
                || (word == b'M' && !matches!(&code[j + 1..end], "0" | "00" | "1" | "01" | "30"))
            {
                return None;
            }
            Some(code[j..end].chars().take(12).collect::<String>())
        });
        let only = code.is_empty()
            || code
                .strip_prefix('N')
                .is_some_and(|s| s.bytes().all(|c| c.is_ascii_digit()));
        if !note.is_empty() && only && previous {
            let last = &mut list.last_mut().unwrap().2;
            if last.len() < 2048 {
                last.push_str(" · ");
                last.push_str(note)
            }
        } else if marker.is_some() || !note.is_empty() {
            // Keep indexing program/tool markers beyond the visible comment limit.
            if markers >= 500 {
                break;
            }
            if marker.is_some() {
                markers += 1
            } else if list.len() >= 500 {
                previous = false;
                continue;
            }
            list.push((
                i,
                marker.unwrap_or_default(),
                note.chars().take(2048).collect(),
            ))
        }
        previous = only && (!note.is_empty() || previous && (depth > 0 || line.contains('(')));
    }
    list
}

// Operate on leading block numbers only. Comments, program headers and
// block-delete prefixes must remain intact. Never rewrite jump targets.
pub(crate) fn blocks(text: &str, add: bool) -> Result<String, &'static str> {
    let mut n = 0;
    let mut result = Vec::new();
    for line in text.split('\n') {
        let mut body = line.trim_start();
        if let Some(rest) = body.strip_prefix('/') {
            body = rest
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start()
        }
        let prefix = &line[..line.len() - body.len()];
        if body.starts_with(['N', 'n']) && body.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
            body = body[1..]
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start()
        }
        let code = words(body);
        if [
            "GOTO", "G70", "G71", "G72", "G73", "M97", "M99P", "M198", "*",
        ]
        .iter()
        .any(|s| code.contains(s))
        {
            return Err(tr(
                "Обнаружены переходы или циклы. Нумерация заблокирована.",
            ));
        }
        if add && !body.is_empty() && !body.starts_with(['%', 'O', 'o', '(', ';', ':']) {
            n += 10;
            if n > 99999 {
                return Err(tr("Слишком много кадров"));
            }
            result.push(format!("{prefix}N{n} {body}"))
        } else {
            result.push(format!("{prefix}{body}"))
        }
    }
    Ok(result.join("\n"))
}

impl Workspace {
    pub fn current(&self) -> Option<&Document> {
        self.docs.get(self.index)
    }
    fn open(&mut self, path: &Path) -> io::Result<()> {
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path.as_ref().is_some_and(|p| same(p, path)))
        {
            self.index = i;
            let (bytes, version) = Document::read(path)?;
            self.reload(i, bytes, version)?;
        } else {
            self.docs.push(Document::open(path)?);
            self.index = self.docs.len() - 1
        }
        Ok(())
    }
    fn check(&mut self) {
        if let Some(d) = self.docs.get_mut(self.index)
            && d.outline_stale
        {
            d.outline = outline(&d.content.text());
            d.outline_stale = false
        }
    }
    fn reload(&mut self, i: usize, bytes: Vec<u8>, version: Option<Stamp>) -> io::Result<()> {
        let doc = &mut self.docs[i];
        if bytes == doc.original {
            if doc.conflict && self.index == i {
                self.message.clear()
            }
            doc.generation = generation();
            doc.conflict = false;
            doc.stamp = version;
            return Ok(());
        }
        let path = doc.path.as_ref().unwrap();
        let mut next = Document::from_disk(path, bytes, version)?;
        let mut pos = doc.content.cursor().position;
        pos.line = pos.line.min(next.content.line_count().saturating_sub(1));
        if let Some(l) = next.content.line(pos.line) {
            pos.column = pos.column.min(l.text.len());
            while !l.text.is_char_boundary(pos.column) {
                pos.column -= 1
            }
        }
        next.content.move_to(Cursor {
            position: pos,
            selection: None,
        });
        let mut old = std::mem::replace(doc, next);
        if old.dirty
            && old
                .format
                .encode(&old.content.text())
                .map_or(true, |v| v != doc.original)
        {
            old.draft_of = old.path.take();
            old.conflict = false;
            old.stamp = None;
            old.generation = generation();
            old.typing = None;
            self.message = format!(
                "{} · {}",
                tr("Правки сохранены в отдельной вкладке"),
                old.name()
            );
            self.docs.push(old);
        } else if i == self.index {
            self.message = format!("{} · {}", tr("Обновлено с диска"), doc.name())
        }
        Ok(())
    }
    fn watched(&self) -> Vec<(u64, PathBuf, Option<Stamp>)> {
        self.docs
            .iter()
            .filter_map(|d| Some((d.generation, d.path.clone()?, d.stamp)))
            .collect()
    }
    pub fn poll(&mut self, force: bool) -> Task<Msg> {
        self.check();
        if self.checking {
            return Task::none();
        }
        let files = self.watched();
        if files.is_empty() {
            return Task::none();
        }
        self.checking = true;
        Task::perform(async move { read_changes(files, force) }, |updates| {
            Msg::DiskChanges(Arc::new(updates))
        })
    }
    pub fn apply_changes(&mut self, changes: Vec<Change>) {
        for change in changes {
            // A close, Save As, or another reload invalidates the background result.
            let Some(i) = self
                .docs
                .iter()
                .position(|d| d.generation == change.generation)
            else {
                continue;
            };
            let result = change.result.and_then(|(bytes, version)| {
                self.reload(i, bytes, version).map_err(|e| e.to_string())
            });
            if let Err(e) = result {
                self.docs[i].conflict = true;
                self.docs[i].stamp = None;
                if self.index == i {
                    self.message = e
                }
            }
        }
    }
    pub fn finish_poll(&mut self, changes: Arc<Vec<Change>>, free: bool) {
        self.checking = false;
        if free && !self.closing {
            self.apply_changes(Arc::unwrap_or_clone(changes))
        }
    }
    pub fn sendable(&self, path: &Path) -> bool {
        self.current()
            .is_some_and(|d| !d.dirty && d.path.as_deref() == Some(path) && d.unchanged())
    }
    pub(crate) fn save_to(&mut self, path: &Path, overwrite: bool) -> io::Result<()> {
        if self
            .docs
            .iter()
            .enumerate()
            .any(|(i, d)| i != self.index && d.path.as_ref().is_some_and(|p| same(p, path)))
        {
            return Err(io::Error::other(tr("Файл открыт в другой вкладке")));
        }
        let doc = self
            .docs
            .get_mut(self.index)
            .ok_or_else(|| io::Error::other("No document"))?;
        doc.persist_document(path, !overwrite)
    }
    fn save(&mut self, as_copy: bool) -> io::Result<bool> {
        let Some(doc) = self.current() else {
            return Ok(false);
        };
        let path = if !as_copy && let Some(p) = doc.path.clone() {
            p
        } else {
            let mut dialog = rfd::FileDialog::new()
                .set_title(tr("Сохранить как…"))
                .set_file_name(doc.remote.as_ref().map_or("O0001.CNC",|s|s.name.as_str()));
            if let Some(p) = &doc.draft_of {
                dialog = dialog.set_file_name(format!("{} - {}", tr("Черновик"), basename(p)));
                if let Some(dir) = p.parent() {
                    dialog = dialog.set_directory(dir)
                }
            }
            if let Some(p) = &doc.path {
                dialog = dialog.set_file_name(basename(p));
                if let Some(dir) = p.parent() {
                    dialog = dialog.set_directory(dir)
                }
            }
            let Some(p) = dialog.save_file() else {
                return Ok(false);
            };
            if self
                .docs
                .iter()
                .enumerate()
                .any(|(i, d)| i != self.index && d.path.as_ref().is_some_and(|q| same(q, &p)))
            {
                return Err(io::Error::other(tr("Файл открыт в другой вкладке")));
            }
            p
        };
        self.docs[self.index].save(&path)?;
        Ok(true)
    }
}

impl Studio {
    pub fn incoming(&mut self, files: Vec<PathBuf>) -> Task<Msg> {
        let w = &mut self.editor;
        w.waiting.extend(files);
        if w.waiting.is_empty() || w.closing || self.modal != Dialog::None || self.busy.is_some() {
            return Task::none();
        }
        w.message.clear();
        let mut errors = vec![];
        for path in std::mem::take(&mut w.waiting) {
            if let Err(e) = w.open(&path) {
                errors.push(format!("{} · {e}", basename(&path)))
            } else {
                w.active = true;
                w.tool = crate::editor::Tool::None;
            }
        }
        if !errors.is_empty() {
            self.modal = Dialog::Result(false, tr("Открыть файл").into(), errors.join("\n"))
        }
        if self.headless {return Task::none();}
        Task::batch([operation::focus("nc-edit"), Self::bring_forward()])
    }
    pub fn bring_forward() -> Task<Msg> {
        window::oldest().then(|id| match id {
            Some(id) => window::is_minimized(id).then(move |minimized| {
                if minimized == Some(true) {
                    window::minimize(id, false).chain(window::gain_focus(id))
                } else {
                    window::gain_focus(id)
                }
            }),
            None => Task::none(),
        })
    }
    pub fn editor_event(&mut self, event: Event) -> Task<Msg> {
        use Event::*;
        let w = &mut self.editor;
        if w.closing && !matches!(event, Save(_) | Discard | Cancel | Back) {
            return Task::none();
        }
        if !matches!(event, Edit(_) | Check) {
            w.message.clear()
        }
        match event {
            Selected => {
                let Some(path) = self.selected().map(|f| f.path.clone()) else {
                    return Task::none();
                };
                self.modal = Dialog::None;
                return self.incoming(vec![path]);
            }
            Show if !w.docs.is_empty() => {
                w.active = true;
                w.check()
            }
            New | Show => {
                w.active = true;
                w.docs.push(Document::new());
                w.index = w.docs.len() - 1;
                w.tool = crate::editor::Tool::None
            }
            Open => {
                if let Some(files) = rfd::FileDialog::new()
                    .set_title(tr("Открыть файл"))
                    .pick_files()
                {
                    return self.incoming(files);
                }
            }
            Tab(i) if i < w.docs.len() => {
                w.index = i;
                w.check()
            }
            Cancel | Back if w.closing => {
                w.closing = false;
                w.exiting = false
            }
            Back if w.tool != crate::editor::Tool::None => w.tool = crate::editor::Tool::None,
            ShowComments(show) => {
                self.panels.hide_comments = !show;
                if !self.headless && let Err(e) = self.panels.save() {
                    w.message = e.to_string()
                }
                return scroll("nc-outline", 0.);
            }
            Back | Leave => {
                w.tool = crate::editor::Tool::None;
                w.active = false;
                return Task::none();
            }
            Exit => {
                if let Some(i) = w.docs.iter().position(|d| d.dirty) {
                    w.index = i;
                    w.closing = true;
                    w.exiting = true;
                    w.active = true;
                    self.modal = Dialog::None;
                } else {
                    let _ = self.panels.save();
                    return iced::exit();
                }
            }
            CloseTab(i) if i < w.docs.len() => {
                if i == w.index || w.docs[i].dirty {
                    w.index = i;
                    return self.editor_event(Close);
                }
                w.docs.remove(i);
                if i < w.index {
                    w.index -= 1
                }
            }
            Close | Discard if w.current().is_some() => {
                if matches!(event, Close) && w.docs[w.index].dirty {
                    w.closing = true;
                    return Task::none();
                }
                w.docs.remove(w.index);
                w.index = w.index.min(w.docs.len().saturating_sub(1));
                w.closing = false;
                if w.exiting {
                    return self.editor_event(Exit);
                }
                w.active = !w.docs.is_empty();
                w.check()
            }
            Save(false) if w.current().is_some_and(|doc|doc.remote.is_some()) => return self.save_remote(),
            Send if w.current().is_some_and(|doc|doc.remote.is_some()) => return Task::none(),
            Save(copy) => match w.save(copy) {
                Ok(true) => {
                    w.message = tr("Сохранено").into();
                    let t = if w.closing {
                        self.editor_event(Discard)
                    } else {
                        operation::focus("nc-edit")
                    };
                    return Task::batch([t, self.refresh_meta()]);
                }
                Ok(false) => return Task::none(),
                Err(e) => {
                    w.message = e.to_string();
                    return Task::none();
                }
            },
            Check => return w.poll(true),
            Tool(tool) => {
                if tool == crate::editor::Tool::Line || w.tool == crate::editor::Tool::Line {
                    w.query.clear()
                }
                if matches!(
                    tool,
                    crate::editor::Tool::Find | crate::editor::Tool::Replace
                ) && let Some(s) = w.current().and_then(|d| d.content.selection())
                    && !s.contains(['\n', '\r'])
                {
                    w.query = s
                }
                w.tool = tool;
                if matches!(
                    tool,
                    crate::editor::Tool::Find
                        | crate::editor::Tool::Replace
                        | crate::editor::Tool::Line
                ) {
                    return Task::batch([
                        operation::focus("nc-find"),
                        operation::select_all("nc-find"),
                    ]);
                }
            }
            CopyPath => {
                if let Ok(p) = std::env::current_exe() {
                    w.message = tr("Путь скопирован").into();
                    return iced::clipboard::write(p.display().to_string());
                }
            }
            Query(s) => {
                w.query = s;
                return Task::none();
            }
            Replacement(s) => {
                w.replacement = s;
                return Task::none();
            }
            Zoom(step) => w.zoom = (w.zoom + step).clamp(-4, 14),
            Send => {
                if let Some(path) = w.current().and_then(|d| d.path.clone())
                    && w.sendable(&path)
                    && !path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("ncp"))
                {
                    let open = self.open_path(path.clone());
                    if self.selected().is_some_and(|i| i.path == path) {
                        return Task::batch([open, self.modal(Dialog::Transfer(Action::Send))]);
                    }
                    return open;
                }
                w.message = tr("Сначала сохраните актуальную версию файла").into()
            }
            e => {
                let Some(doc) = w.docs.get_mut(w.index) else {
                    return Task::none();
                };
                match e {
                    Edit(a) => {
                        if a.is_edit() {
                            w.message.clear()
                        }
                        doc.edit(a);
                        return Task::none();
                    }
                    ToggleOutline => w.hide_outline = !w.hide_outline,
                    Go(line) => doc.goto(line),
                    History(redo) => doc.history(redo),
                    Number(add) => match blocks(&lf(&doc.content.text()), add) {
                        Ok(text) => {
                            doc.transform(text);
                            w.tool = crate::editor::Tool::None
                        }
                        Err(e) => w.message = e.into(),
                    },
                    Next(_) if w.tool == crate::editor::Tool::Line => {
                        if let Ok(n) = w.query.trim().parse::<usize>()
                            && (1..=doc.content.line_count()).contains(&n)
                        {
                            doc.goto(n - 1);
                            w.tool = crate::editor::Tool::None
                        } else {
                            w.message = tr("Строка не найдена").into();
                            return Task::none();
                        }
                    }
                    Next(back) => {
                        if !doc.find(&w.query, back) {
                            w.message = tr("Нет совпадений").into()
                        }
                        return Task::none();
                    }
                    Replace(all) if !w.query.is_empty() => {
                        if all {
                            let text = lf(&doc.content.text());
                            let count = text.matches(&w.query).count();
                            doc.transform(text.replace(&w.query, &w.replacement));
                            w.message = format!("{} · {count}", tr("Заменено"))
                        } else {
                            if doc.content.selection().as_deref() == Some(w.query.as_str()) {
                                doc.edit(Input::Edit(iced::widget::text_editor::Edit::Paste(
                                    Arc::new(w.replacement.clone()),
                                )));
                            }
                            if !doc.find(&w.query, false) {
                                w.message = tr("Нет совпадений").into()
                            }
                        }
                        return Task::none();
                    }
                    _ => {}
                }
            }
        }
        operation::focus("nc-edit")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::text_editor::Edit;
    #[test]
    fn exact_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Новая деталь.tap");
        for bytes in [
            b"%\r\nO0123\r\nG0X5\r\n%\r\n".to_vec(),
            b"\xef\xbb\xbfG00\nM30".to_vec(),
            b"G0\rM30\r".to_vec(),
            encoding_rs::WINDOWS_1251
                .encode("(Фреза)\r\nM30\r\n")
                .0
                .into_owned(),
            Vec::new(),
        ] {
            fs::write(&file, &bytes).unwrap();
            let mut d = Document::open(&file).unwrap();
            assert_eq!(d.format.encode(&d.content.text()).unwrap(), bytes);
            d.save(&file).unwrap();
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
        assert!(Format::decode(b"%\0G0").is_err());
    }
    #[test]
    fn solidcam_regeneration() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("УП 1.tap");
        let copy = dir.path().join("O0001.CNC");
        let mut w = Workspace::default();
        fs::write(&file, "G0").unwrap();
        w.open(&file).unwrap();
        fs::write(&file, "G1").unwrap();
        w.open(&file).unwrap();
        assert_eq!(w.docs.len(), 1);
        assert_eq!(w.docs[0].content.text(), "G1");
        assert!(w.sendable(&file));
        let hash = w.docs[0].saved_hash();
        assert!(transfer::snapshot(&file, Some(&hash)).is_ok());
        w.docs[0].transform("G2".into());
        assert!(!w.sendable(&file));
        fs::write(&file, "G3").unwrap();
        assert!(transfer::snapshot(&file, Some(&hash)).is_err());
        w.open(&file).unwrap();
        assert_eq!(w.docs[0].content.text(), "G3");
        assert!(w.docs[1].dirty && w.docs[1].path.is_none());
        assert_eq!(w.docs[1].content.text(), "G2");
        w.index = 1;
        w.docs[1].save(&copy).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "G3");
        assert_eq!(fs::read_to_string(&copy).unwrap(), "G2");
        assert!(w.sendable(&copy));
    }
    #[test]
    fn reload_after_file_returns() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.tap");
        let tmp = dir.path().join("moved.tap");
        fs::write(&file, "M30").unwrap();
        let mut w = Workspace::default();
        w.open(&file).unwrap();
        fs::rename(&file, &tmp).unwrap();
        w.apply_changes(read_changes(w.watched(), false));
        assert!(w.docs[0].conflict);
        assert_eq!(w.docs[0].content.text(), "M30");
        fs::rename(tmp, &file).unwrap();
        w.apply_changes(read_changes(w.watched(), false));
        assert!(!w.docs[0].conflict);
        assert!(w.message.is_empty());
    }
    #[test]
    fn poll_all_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("А.tap");
        let b = dir.path().join("Б.tap");
        let mut w = Workspace::default();
        for p in [&a, &b] {
            fs::write(p, "G0\nX10").unwrap();
            w.open(p).unwrap()
        }
        w.docs[1].goto(1);
        fs::write(&a, "T03 M6\nM30").unwrap();
        let tmp = dir.path().join("tmp");
        fs::write(&tmp, "G01\nX123\nM30").unwrap();
        fs::rename(tmp, &b).unwrap();
        let changes = read_changes(w.watched(), false);
        w.docs[0].transform("G02".into());
        w.apply_changes(changes);
        assert_eq!(w.index, 1);
        assert_eq!(w.docs[0].outline[0].1, "T03");
        assert_eq!(w.docs[1].content.cursor().position.line, 1);
        assert_eq!(lf(&w.docs[1].content.text()), "G01\nX123\nM30");
        assert_eq!(w.docs[2].content.text(), "G02");
        assert!(w.docs[2].dirty);
        assert_eq!(w.watched().len(), 2);
        assert!(read_changes(w.watched(), false).is_empty());
        fs::write(&b, "G3").unwrap();
        let late = read_changes(w.watched(), false);
        w.open(&b).unwrap();
        w.docs[1].transform("G4".into());
        w.docs[1].save(&b).unwrap();
        w.apply_changes(late);
        assert_eq!(w.docs[1].content.text(), "G4");
    }
    #[test]
    fn tab_close() {
        let mut a = Studio::default();
        for _ in 0..3 {
            let _ = a.editor_event(Event::New);
        }
        let _ = a.editor_event(Event::CloseTab(0));
        assert_eq!(a.editor.index, 1);
        a.editor.docs[0].transform("G0".into());
        let _ = a.editor_event(Event::CloseTab(0));
        assert!(a.editor.closing);
        assert_eq!(a.editor.index, 0);
        let _ = a.editor_event(Event::Cancel);
        assert_eq!(a.editor.docs.len(), 2);
        let _ = a.editor_event(Event::CloseTab(0));
        let _ = a.editor_event(Event::Discard);
        assert_eq!(a.editor.docs.len(), 1);
    }
    #[test]
    fn keyboard_and_close() {
        let mut app = Studio::default();
        let _ = app.update(Msg::Ed(Event::New));
        let _ = app.update(Msg::Ed(Event::Edit(Input::Edit(Edit::Insert('G')))));
        let _ = app.update(Msg::DialogKey {
            uncaptured_enter: true,
        });
        let _ = app.update(Msg::SendSelected);
        assert_eq!(app.modal, Dialog::None);
        assert!(app.busy.is_none());
        let _ = app.update(Msg::Ed(Event::Back));
        assert!(!app.editor.active);
        let _ = app.update(Msg::Close);
        assert!(app.editor.closing && app.editor.active);
        let _ = app.update(Msg::Escape);
        assert!(!app.editor.closing);
        assert_eq!(app.editor.docs[0].content.text(), "G");
    }
    #[test]
    fn outline_filter_and_leave() {
        let mut app = Studio::default();
        let _ = app.editor_event(Event::New);
        let mut text = "(header)\n(second)\nT3 M6 (mill)\n".to_string();
        text.push_str(&"(note)\nG1 X5\n".repeat(510));
        text.push_str("M30");
        let d = &mut app.editor.docs[0];
        d.transform(text);
        assert_eq!(d.outline_items(false).count(), 500);
        let items = d.outline_items(true).collect::<Vec<_>>();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].2, "mill");
        assert_eq!(items[1].1, "M30");
        app.editor.tool = Tool::Find;
        let _ = app.editor_event(Event::Leave);
        assert!(!app.editor.active);
        assert!(app.editor.docs[0].dirty);
        assert_eq!(app.editor.tool, Tool::None);
    }
    #[test]
    fn structure_groups_comments() {
        let list =
            outline("%\nO0123\n(T1 MILL)\nN10T03M06 (Фреза)\nM03 S2000\nM01\nG1 X12;T23\nM30");
        assert_eq!(list.len(), 6);
        assert_eq!(list[2], (3, "T03".into(), "Фреза".into()));
        let groups =
            outline("(Первый)\n; второй\nN5 (третий)\nG1 X5\n(ещё)\n\n(блок\nпродолжение)");
        assert_eq!(groups.len(), 3);
        assert_eq!(
            groups[0],
            (0, String::new(), "Первый · второй · третий".into())
        );
        assert_eq!(groups[2].2, "блок · продолжение");
        assert!(blocks("N10 (note) GOTO 10", true).is_err());
    }
    #[test]
    fn nc_blocks() {
        let raw = "%\nO1234\n(Фреза)\nG0 X2\n  /1G1 Z3\nM30\n%";
        let numbered = blocks(raw, true).unwrap();
        assert_eq!(
            numbered,
            "%\nO1234\n(Фреза)\nN10 G0 X2\n  /1N20 G1 Z3\nN30 M30\n%"
        );
        assert_eq!(blocks(&numbered, true).unwrap(), numbered);
        assert_eq!(blocks(&numbered, false).unwrap(), raw);
        assert!(blocks("G71 P10 Q20\nN10 G1", false).is_err());
        assert!(blocks("IF[#1 EQ 0] GOTO 10", true).is_err());
    }
    #[test]
    fn search_and_history() {
        let mut d = Document::new();
        d.transform("(Фреза) G1\nG1 X1".into());
        assert!(d.find("G1", false));
        assert_eq!(d.content.selection().as_deref(), Some("G1"));
        assert!(d.find("G1", false));
        assert_eq!(d.content.cursor().position.line, 1);
        assert!(d.find("G1", true));
        d.edit(Input::Edit(Edit::Paste(Arc::new("G2".into()))));
        assert_eq!(lf(&d.content.text()), "(Фреза) G2\nG1 X1");
        d.history(false);
        assert_eq!(lf(&d.content.text()), "(Фреза) G1\nG1 X1");
        d.history(true);
        assert_eq!(lf(&d.content.text()), "(Фреза) G2\nG1 X1");
    }
}
