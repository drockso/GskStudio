use super::*;
use gskrm::{
    data::Kind,
    telemetry::{Field, Monitor},
};
use std::net::Ipv4Addr;

#[derive(Default)]
pub struct State {
    pub pc: Page,
    pub pc_selection: FileSelection,
    pub cnc_selection: FileSelection,
    pub connection_help: bool,
    pc_search: (String, Filter),
    cnc_search: String,
    pub favorites: bool,
    // Files matching the current folder, query and type, before the star filter.
    pub matching_files: usize,
    pub interface: bool,
    pub group: String,
    pub plc: crate::plc::Panel,
    pub servo: crate::servo::Panel,
    pub tool: Option<Vec<ToolRow>>,
    pub tool_error: Option<String>,
    pub life: bool,
    pub log_kind: u8,
    pub log_page: usize,
    pub log_search: String,
    pub source: Option<changes::Origin>,
    pub result: Option<bool>,
    pub date: String,
    pub device: String,
}
impl State {
    pub fn remember(&mut self, page: Page, query: &str, filter: Filter) {
        match page {
            Page::All | Page::Folder(_) => self.pc_search = (query.into(), filter),
            Page::Machine => self.cnc_search = query.into(),
            _ => (),
        }
    }
    pub fn restore(&self, page: Page, query: &mut String, filter: &mut Filter) {
        match page {
            Page::All | Page::Folder(_) => (*query, *filter) = self.pc_search.clone(),
            Page::Machine => *query = self.cnc_search.clone(),
            _ => (),
        }
    }
}
#[derive(Clone, Debug)]
pub enum Route {
    Files,
    Favorites,
    ResetFiles,
    Monitor(dashboard::Section),
    Setup(Kind, Option<u16>),
    Settings(bool),
    Help,
    ResetLayout,
    Mcp,
    Tools(bool),
    Group(String),
    Plc(crate::plc::Event),
    Servo(crate::servo::Event),
    ReadTool,
    ToolProgress(u16, u16),
    ToolDone(Result<Vec<ToolRow>, String>),
    LogPage(usize),
    Journal(u8),
    Search(String),
    Source(Option<changes::Origin>),
    Result(Option<bool>),
    Date(String),
    Device(String),
}
pub const COLUMNS: [Kind; 4] = [
    Kind::SetToolOffsetL,
    Kind::SetToolAbrL,
    Kind::SetToolOffsetR,
    Kind::SetToolAbrR,
];
#[derive(Clone, Debug, serde::Serialize)]
pub struct ToolRow {
    pub number: u16,
    pub group: Option<u16>,
    pub values: Vec<String>,
    pub at: String,
}
// A single connection and one count request per table. Keep the four
// fields in the same order as COLUMNS and the individual H/D editor.
pub fn read_tools(
    ip: Ipv4Addr,
    model: Model,
    number: Option<u16>,
    group: Option<u16>,
    cancel: impl Fn() -> bool,
    progress: impl Fn(u16, u16),
) -> Result<Vec<ToolRow>, String> {
    if model != Model::Mdi {
        return Err(format!("{} · GSK980MDi", model));
    }
    if cancel() {
        return Err(tr("Операция отменена").into());
    }
    let mut reader = gskrm::Reader::connect(ip).map_err(|e| e.to_string())?;
    let mut monitor = Monitor::default();
    let (start, end) = match (number, group) {
        (Some(n), Some(_)) => (n, n), // legacy indexed resource lookup
        _ => {
            let count = monitor.tool_count(&mut reader, group.is_some(), &cancel)
                .map_err(|e| e.to_string())?;
            match number {
                Some(n) if n == 0 || n > count => return Err(format!("GSKRM · H/D 1–{count}")),
                Some(n) => (n, n),
                None => (1, count),
            }
        }
    };
    let mut rows = Vec::new();
    if end < start {
        return Ok(rows);
    }
    let field = |monitor: &mut Monitor, reader: &mut gskrm::Reader, f| {
        monitor.detail(reader, f, &cancel).map_err(|e| format!("{f:?} · {e}"))
    };
    let life = group.map(|g| field(&mut monitor, &mut reader, Field::GroupLife(g))).transpose()?;
    for n in start..=end {
        let values = if let (Some(g), Some(life)) = (group, &life) {
            vec![
                life.clone(),
                field(&mut monitor, &mut reader, Field::Used(g, n))?,
                field(&mut monitor, &mut reader, Field::ToolState(g, n))?,
            ]
        } else {
            let Some(values) = monitor.offset_row(&mut reader, n, number.is_none() && n == end, &cancel)? else {
                progress(n - 1, n - 1);
                break;
            };
            values
        };
        rows.push(ToolRow { number: n, group, values, at: library::now() });
        progress(n - start + 1, end - start + 1);
    }
    if cancel() {
        return Err(tr("Операция отменена").into());
    }
    Ok(rows)
}
impl Studio {
    pub fn route(&mut self, r: Route) -> Task<Msg> {
        use Route::*;
        if matches!(r, Search(_) | Date(_) | Device(_) | Source(_) | Result(_)) {
            self.workspace.log_page = 0;
        }
        match r {
            Files => {
                if matches!(self.page, Page::All | Page::Folder(_)) {
                    return Task::none();
                }
                let page = match self.workspace.pc {
                    Page::Folder(i) if self.lib.folder(i).is_some() => Page::Folder(i),
                    _ => Page::All,
                };
                return self.navigate(page);
            }
            Favorites => {
                if !matches!(self.page, Page::All | Page::Folder(_)) {
                    return Task::none();
                }
                self.remember_files();
                self.workspace.favorites = !self.workspace.favorites;
                return self.restore_files();
            }
            ResetFiles => {
                if self.page != Page::Machine {
                    self.workspace.favorites = false;
                }
                self.filter = Filter::All;
                self.query.clear();
                return self.reset_rows();
            }
            Monitor(s) => {
                self.dashboard.section = s;
                if self.page != Page::Status && s != dashboard::Section::Overview {
                    self.cnc_panel.stop();
                    let open = self.navigate(Page::Status);
                    let read = self.dashboard_event(dashboard::Event::Read);
                    return Task::batch([open, read]);
                }
                if s == dashboard::Section::Overview {
                    self.dashboard.stop();
                    return self.dispatch(Msg::Page(Page::Status));
                }
                self.dashboard.stop();
                return self.dashboard_event(dashboard::Event::Section(s));
            }
            Setup(k, n) => {
                let open = self.navigate(Page::Changes);
                let kind = self.change_event(changes::Event::Kind(k));
                if let Some(index) = n {
                    let input = self.change_event(changes::Event::Index(index.to_string()));
                    let read = self.change_event(changes::Event::Read);
                    return Task::batch([open, kind, input, read]);
                }
                return Task::batch([open, kind]);
            }
            Tools(life) => {
                self.workspace.life = life;
                self.workspace.tool = None;
                self.workspace.tool_error = None;
                self.changes.index.clear();
                return self.route(Setup(Kind::SetToolOffsetL, None));
            }
            Group(s) if s.bytes().all(|b| b.is_ascii_digit()) => {
                self.workspace.group = s;
                self.workspace.tool = None;
                self.workspace.tool_error = None;
            }
            Group(_) => (),
            Servo(e) => return self.servo_event(e),
            Plc(e) => return self.plc_event(e),
            ReadTool => {
                if self.busy.is_some() || self.changes.review.is_some() {
                    return Task::none();
                }
                let group = if self.workspace.life {
                    let Ok(g) = self.workspace.group.parse::<u16>() else {
                        return Task::none();
                    };
                    Some(g)
                } else {
                    None
                };
                self.workspace.tool = None;
                self.workspace.tool_error = None;
                self.changes.invalidate();
                self.changes.index.clear();
                let ip = match config(&self.lib.net) {
                    Ok(c) => c.address,
                    Err(e) => {
                        self.workspace.tool_error = Some(e);
                        return Task::none();
                    }
                };
                let model = self.lib.model;
                let flag = Arc::new(AtomicBool::new(false));
                self.busy = Some((Action::Stat, flag.clone(), tr("Инструменты").into()));
                let (tx, rx) = iced::futures::channel::mpsc::unbounded();
                crate::i18n::spawn_localized(move || {
                    let result = read_tools(ip, model, None, group, || flag.load(Ordering::Relaxed),
                        |done, total| {
                            let _ = tx.unbounded_send(Msg::Workspace(ToolProgress(done, total)));
                        });
                    let _ = tx.unbounded_send(Msg::Workspace(ToolDone(result)));
                });
                return Task::stream(rx);
            }
            ToolProgress(done, total) => {
                if let Some((_, _, title)) = &mut self.busy {
                    *title = format!("{} · {done} / {total}", tr("Инструменты"));
                }
            }
            ToolDone(r) => {
                self.busy = None;
                self.cancelling = false;
                match r {
                    Ok(data) => {
                        self.workspace.tool = Some(data);
                        return scroll("tool-table", 0.);
                    }
                    Err(e) => self.workspace.tool_error = Some(e),
                }
            }
            Help => self.workspace.connection_help = !self.workspace.connection_help,
            Settings(ui) => {
                self.workspace.interface = ui;
                self.workspace.connection_help = false;
            }
            ResetLayout => {
                self.panels.reset_layout();
                let _ = self.panels.save();
            }
            Mcp => {
                if self.modal == Dialog::Settings
                    && (self.lib.model != self.model
                        || self.lib.net != self.net
                        || self.language != Language::active())
                {
                    self.error = tr("Сохраните изменения перед переходом к MCP.").into();
                    return Task::none();
                }
                return self.navigate(Page::Mcp);
            }
            LogPage(n) => {
                self.workspace.log_page = n;
                return Task::none();
            }
            Journal(k) => {
                self.workspace.log_kind = k;
                self.workspace.log_page = 0;
                if self.page != Page::History {
                    return self.navigate(Page::History);
                }
            }
            Search(q) => self.workspace.log_search = q,
            Date(d) => self.workspace.date = d,
            Device(d) => self.workspace.device = d,
            Source(o) => self.workspace.source = o,
            Result(o) => self.workspace.result = o,
        }
        Task::none()
    }
}

// Background transfers share the journal, never the operator's selection or dialogs.
static BACKGROUND: std::sync::LazyLock<std::sync::Mutex<Vec<Record>>> =
    std::sync::LazyLock::new(|| {
        let rows = background_path()
            .ok()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        std::sync::Mutex::new(rows)
    });
static GUI_LOG: std::sync::Mutex<Option<Vec<Record>>> = std::sync::Mutex::new(None);
fn background_path() -> std::io::Result<PathBuf> {
    Ok(library::save_path()?.with_file_name("mcp-transfers.json"))
}
fn save_background(log: &[Record]) -> std::io::Result<()> {
    let path = background_path()?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(&mut tmp, log)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
pub fn has_background_records() -> bool {
    BACKGROUND.lock().is_ok_and(|v| !v.is_empty())
}
pub fn record_background(r: Record) {
    if let Ok(mut log) = BACKGROUND.lock() {
        log.insert(0, r);
        log.truncate(150);
        if let Err(e) = save_background(&log) {
            eprintln!("MCP history: {e}")
        }
    }
}
pub fn gui_log(s: &Studio) -> Vec<Record> {
    GUI_LOG
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| s.lib.history.clone())
}
impl Studio {
    pub fn operation_logged(&mut self) {
        self.lib.history.truncate(150);
        if self.headless {
            if let Some(record) = self.lib.history.first() {
                record_background(record.clone())
            }
        } else if let Ok(mut rows) = GUI_LOG.lock() {
            *rows = Some(self.lib.history.clone())
        }
    }
    pub fn clear_operations(&mut self) -> std::io::Result<()> {
        if !self.headless {
            let mut rows = BACKGROUND
                .lock()
                .map_err(|_| std::io::Error::other("MCP history"))?;
            save_background(&[])?;
            rows.clear();
        }
        self.lib.history.clear();
        self.operation_logged();
        Ok(())
    }
}
pub fn records<'a>(
    local: &[Record],
    changes: &'a [changes::Entry],
) -> Vec<(Option<&'a changes::Entry>, Record)> {
    let mut records: Vec<_> = local
        .iter()
        .filter(|r| !r.mcp)
        .cloned()
        .map(|r| (None, r))
        .collect();
    if let Ok(log) = BACKGROUND.lock() {
        records.extend(log.iter().cloned().map(|r| (None, r)))
    }
    for r in changes {
        let date = chrono::DateTime::parse_from_rfc3339(&r.time)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%d.%m.%Y  %H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|_| r.time.clone());
        let mut detail = format!("{} → {}  ·  {}", r.before, r.requested, r.status.title());
        if let (Some(a), Some(b)) = (&r.raw_before, &r.raw_expected) {
            detail.push_str(&format!(
                "  ·  {}  {} → {}",
                tr("Значение параметра целиком"),
                a,
                b
            ));
        }
        if r.status != changes::Status::Verified
            && let Some(n) = r.raw_observed.as_ref().or(r.observed.as_ref())
        {
            detail.push_str(&format!("  ·  {}  {}", tr("Текущее значение"), n));
        }
        if let Some(e) = &r.error {
            detail.push_str(&format!("  ·  {}", changes::describe(e)))
        }
        records.push((
            Some(r),
            Record {
                date,
                transfer: false,
                mcp: r.source == changes::Origin::MCP,
                target: format!("{} · {}", r.model, r.ip),
                title: format!(
                    "{}  ·  {}",
                    r.target.address(),
                    changes::label(r.target.kind)
                ),
                detail,
                ok: r.status == changes::Status::Verified,
            },
        ));
    }
    records.sort_by_cached_key(|(_, r)| {
        std::cmp::Reverse(chrono::NaiveDateTime::parse_from_str(&r.date, "%d.%m.%Y  %H:%M:%S").ok())
    });
    records
}

#[derive(Default)]
pub struct FileSelection {
    pub page: Option<Page>,
    pub directory: MachineDir,
    pub focus: Option<PathBuf>,
    pub paths: HashSet<PathBuf>,
}
impl Studio {
    pub fn favorites_active(&self) -> bool {
        matches!(self.page, Page::All | Page::Folder(_)) && self.workspace.favorites
    }
    pub fn remember_files(&mut self) {
        if self.headless || !matches!(self.page, Page::All | Page::Folder(_) | Page::Machine) {
            return;
        }
        let state = FileSelection {
            page: Some(self.page),
            directory: self.machine_dir,
            focus: self.selected().map(|f| f.path.clone()),
            paths: self.selection.paths.clone(),
        };
        if self.page == Page::Machine {
            self.workspace.cnc_selection = state
        } else {
            self.workspace.pc_selection = state
        }
    }
    pub fn restore_files(&mut self) -> Task<Msg> {
        if self.headless {
            return self.reset_rows();
        }
        let saved = if self.page == Page::Machine {
            &self.workspace.cnc_selection
        } else {
            &self.workspace.pc_selection
        };
        if saved.page != Some(self.page)
            || self.page == Page::Machine && saved.directory != self.machine_dir
        {
            return self.reset_rows();
        }
        let focus = saved.focus.clone();
        let paths = saved.paths.clone();
        self.rebuild();
        if let Some(i) = self
            .items
            .iter()
            .position(|f| Some(&f.path) == focus.as_ref())
        {
            self.selection = Default::default();
            self.selection.paths.extend(
                self.items
                    .iter()
                    .filter(|f| paths.contains(&f.path))
                    .map(|f| f.path.clone()),
            );
            return Task::batch([self.focus_row(i), self.reveal_selected()]);
        }
        Task::batch([scroll("files", 0.), self.pick(0)])
    }
}
pub fn instructions(model: Model, both: bool) -> Vec<&'static str> {
    if model != Model::Mdi {
        return vec![
            tr(
                "Сверьте настройки связи с руководством выбранной модели. Назначение битов зависит от стойки.",
            ),
            "GSKRM · TCP 6000",
            "Modbus TCP · 502",
        ];
    }
    let mut lines = vec![
        tr("Параметры состояния · 980MDi-H"),
        tr(
            "На остановленном станке сверьте подсказку бита на экране. Если назначение отличается, ничего не меняйте.",
        ),
        tr("0780 · BIT4 (GLINK) — удалённый мониторинг. Пятый справа."),
    ];
    if both {
        lines.extend(["Modbus TCP · 502",tr("0701 · BIT3 (MODBUS) — связь Modbus. Четвёртый справа."),tr("Для выбранного протокола установите только его бит в 1. Остальные биты сохраните. Используйте доверенную сеть.")]);
    } else {
        lines.extend([tr("Установите GLINK в 1, сохранив остальные биты. Для GSKRM включать Modbus не требуется."),tr("Проверьте IP стойки в настройках Studio. Для GSKRM используется TCP 6000. Нажмите F5 для разового чтения."),tr("Используйте доверенную сеть. Показания обновляются с задержкой. Состояние станка проверяйте на панели ЧПУ.")]);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_locations_keep_separate_search_and_restore_visible_paths() {
        let mut s = Studio::default();
        let p = s.lib.create(0, "test".into());
        let paths = [PathBuf::from("O0001.CNC"), PathBuf::from("O0002.CNC")];
        s.lib.folders[0].files = paths.to_vec();
        let _ = s.navigate(Page::Folder(p));
        s.query = "O00".into();
        s.selection.paths.extend(paths.clone());
        let _ = s.navigate(Page::Machine);
        assert!(s.query.is_empty());
        s.query = "machine".into();
        let _ = s.route(Route::Files);
        assert_eq!(s.page, Page::Folder(p));
        assert_eq!(s.query, "O00");
        assert_eq!(s.selection.paths.len(), 2);
        s.lib.stars.insert(paths[0].clone());
        let _ = s.route(Route::Favorites);
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.items[0].path, paths[0]);
        let _ = s.navigate(Page::Machine);
        assert_eq!(s.query, "machine");
    }
    #[test]
    fn favorites_count_matches_without_stars_and_keeps_other_filters() {
        let mut s = Studio::default();
        let id = s.lib.create(0, "Test".into());
        let cnc = PathBuf::from("Part.CNC");
        let text = PathBuf::from("Part.txt");
        s.lib.folders[0].files = vec![cnc.clone(), cnc.clone(), text.clone(), "Other.CNC".into()];
        s.lib.stars.insert(text);
        let _ = s.navigate(Page::Folder(id));
        let _ = s.update(Msg::Query("Part".into()));
        let _ = s.update(Msg::Filter(Filter::Cnc));
        let _ = s.route(Route::Favorites);
        assert!(s.favorites_active() && s.items.is_empty());
        assert_eq!(s.workspace.matching_files, 1);
        let _ = s.route(Route::Favorites);
        assert_eq!(s.page, Page::Folder(id));
        assert_eq!(s.filter, Filter::Cnc);
        assert_eq!(s.query, "Part");
        assert_eq!(s.items[0].path, cnc);

        let _ = s.route(Route::Favorites);
        let _ = s.update(Msg::Query("No match".into()));
        assert_eq!(s.workspace.matching_files, 0);
        let _ = s.update(Msg::Escape);
        assert!(s.favorites_active() && s.query.is_empty());
        assert_eq!(s.workspace.matching_files, 2);
        let _ = s.update(Msg::Escape);
        assert!(!s.favorites_active());
        assert_eq!(s.items.len(), 2);

        s.lib.folders[0].files.clear();
        let _ = s.route(Route::Favorites);
        assert_eq!(s.workspace.matching_files, 0);
        let _ = s.navigate(Page::Machine);
        assert!(!s.favorites_active());
    }
    #[test]
    fn setup_disarms_previous_review_and_stops_observation() {
        let mut s = Studio {
            page: Page::Status,
            ..Default::default()
        };
        s.dashboard.watch = true;
        let _ = s.update(Msg::Workspace(Route::Setup(Kind::SetParamValue, None)));
        assert!(!s.dashboard.watch);
        assert!(s.changes.kind.parameter());
        s.changes.index = "0701".into();
        s.changes.value = "1".into();
        let _ = s.update(Msg::Workspace(Route::Tools(false)));
        assert!(s.changes.kind.column().is_some() && s.changes.value.is_empty());
        assert!(s.changes.review.is_none() && s.changes.index.is_empty());
        assert!(s.busy.is_none());
    }
    #[test]
    fn connection_help_uses_only_selected_profile() {
        assert!(
            instructions(Model::Mdi, true)
                .iter()
                .any(|line| line.contains("0780"))
        );
        assert!(
            !instructions(Model::Ttc, true)
                .iter()
                .any(|line| line.contains("0780"))
        );
    }
}
