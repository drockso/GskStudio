#![windows_subsystem = "windows"]
mod art;
mod mcp;
mod batch;
mod dashboard;
mod changes;
mod cnc_panel;
mod cam;
mod editor;
mod explain;
mod i18n;
mod nc_text;
use i18n::{Language, tr};
mod model;
use model::Model;
mod library;
mod monitor;
mod nc;
mod macros;
mod plc;
mod servo;
mod ld2;
pub mod gskrm;
mod panels;
mod progress;
#[allow(dead_code)]
mod project;
mod rows;
mod transfer;
use progress::{Meter, Phase, Progress};
mod view;
mod workspace;
mod device;
use workspace::Route;

mod machine;
mod deletion;
use gsk::wire;
use iced::{
    Element, Font, Subscription, Task, Theme, keyboard,
    widget::{operation, scrollable},
    window,
};
use library::{Library, Meta, Record, basename, config, valid_name};
use machine::MachineDir;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use transfer::{Action, Job, Outcome};

const DIR: &str = "/user/NCPROG";
const LIMIT: u64 = 256 * 1024;
type El<'a> = Element<'a, Msg>;

fn main() -> iced::Result {
    if let Ok(path) = library::save_path()
        && let Ok(lang) = std::fs::read_to_string(path.with_file_name("language.txt"))
    {
        Language::parse(&lang).activate();
    }
    let files = cam::arguments(std::env::args_os().skip(1));
    let inbox = match cam::start(&files) {
        Ok(None) => return Ok(()),
        Ok(Some(lock)) => Some(Arc::new(lock)),
        Err(_) => None,
    };
    let layout = panels::Panels::load();
    iced::application(
        move || {
            let (mut app, start) = Studio::new(layout);
            app.editor.inbox = inbox.clone();
            let launch = app.incoming(files.clone());
            (app, Task::batch([start, launch]))
        },
        Studio::update,
        Studio::view,
    )
    .title(|app: &Studio| {
        if app.editor.active
            && let Some(d) = app.editor.current()
        {
            format!(
                "{}{} — GSK Studio",
                if d.dirty { "• " } else { "" },
                d.name()
            )
        } else {
            "GSK Studio".to_owned()
        }
    })
    .settings(iced::Settings {
        vsync: false,
        default_font: view::REG,
        fonts: vec![
            include_bytes!("../fonts/Regular.ttf").as_slice().into(),
            include_bytes!("../fonts/Medium.ttf").as_slice().into(),
            include_bytes!("../fonts/SemiBold.ttf").as_slice().into(),
            include_bytes!("../fonts/Mono.ttf").as_slice().into(),
            include_bytes!("../fonts/Chinese.otf").as_slice().into(),
        ],
        default_text_size: iced::Pixels(14.),
        ..Default::default()
    })
    .theme(Theme::Light)
    .subscription(Studio::subscriptions)
    .window(window::Settings {
        icon: Some(
            window::icon::from_rgba(
                include_bytes!(concat!(env!("OUT_DIR"), "/studio.rgba")).to_vec(),
                64,
                64,
            )
            .unwrap(),
        ),
        size: layout.window_size(),
        maximized: layout.maximized,
        min_size: Some(panels::MIN_SIZE),
        exit_on_close_request: false,
        ..Default::default()
    })
    .run()
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    #[default]
    All,
    Stars,
    Folder(usize),
    Machine,
    Data,
    Macros,
    Plc,
    Servo,
    Changes,
    Status,
    Panel,
    Mcp,
    History,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    #[default]
    Name,
    Size,
    Date,
    Project,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Cnc,
    Missing,
    Changed,
}
#[derive(Default, Clone, Debug, PartialEq)]
enum Dialog {
    #[default]
    None,
    Settings,
    Help,
    New(usize),
    Rename(usize),
    Remove(usize),
    Folder(usize),
    Add,
    File(iced::Point),
    Unlink,
    ChooseFolder,
    Reload(usize),
    Code,
    Filters,
    Batch(u64),
    Transfer(Action),
    Result(bool, String, String),
    ClearLog,
    PlcWrite(u16,u8,u8,std::time::Instant),
    DeleteRemote(deletion::Plan),
    ProgramMenu(iced::Point),
}
impl Dialog {
    fn dismiss_on_key(&self) -> bool {
        matches!(
            self,
            Self::Result(..) | Self::Unlink | Self::Remove(_) | Self::Reload(_) | Self::ClearLog | Self::DeleteRemote(_)
        )
    }
}
#[derive(Clone, Debug)]
enum Msg {
    Workspace(Route),
    Mcp(mcp::Event),
    MachineDir(MachineDir),
    ProgramMenu(usize,iced::Point),
    ProgramDoubleClick(usize),
    ProgramOpen,
    ProgramSelect,
    ProgramDelete,
    ProgramDone(Result<editor::remote_edit::Done,String>),
    AskDelete(Option<usize>),
    DeleteConfirmed,
    DeleteDone(Option<machine::Catalog>,Result<Outcome,String>),
    Upload,
    ConfirmData(bool),
    Ed(editor::Event),
    Incoming(Vec<PathBuf>),
    Nc(nc::Event),
    Macro(macros::Event),
    Changes(changes::Event),
    Dashboard(dashboard::Event),
    Panel(cnc_panel::Event),
    Page(Page),
    Expand(usize),
    Pick(usize),
    Extend(usize, bool, bool),
    SelectAll,
    SendSelected,
    SendFolder(usize),
    StartBatch,
    Prepared(u64, Result<Arc<batch::Plan>, String>),
    Progress(String),
    Bytes(Arc<AtomicBool>, Progress),
    Verified(PathBuf, String, String),
    BatchEnd(Result<Outcome, String>),
    Star(usize),
    More(usize, iced::Point),
    DismissMenu,
    Preview(usize),
    Move(i32, keyboard::Modifiers),
    DialogKey { uncaptured_enter: bool },
    Query(String),
    Search,
    Sort(Sort),
    Filter(Filter),
    Refresh,
    ChooseLanguage(Language),
    ChooseModel(Model),
    Modal(Dialog),
    Back,
    Escape,
    Accept,
    Input(String),
    Setting(usize, String),
    Replace(bool),
    SkipReload(bool),
    Ladder(usize),
    WithLadder(bool),
    Link(usize),
    AddFiles(usize),
    Import,
    Drop(PathBuf),
    Open,
    Reveal,
    Copy,
    CopyCode,
    Poll,
    DiskChanges(Arc<Vec<editor::Change>>),
    Loaded(usize, Arc<HashMap<PathBuf, Meta>>),
    Read(usize, Arc<Preview>),
    Run(Action),
    Cancel,
    Finished(Result<Outcome, String>),
    PanelWidth(panels::Side, Option<f32>, bool),
    Close,
    Resize(window::Id, iced::Size),
    WindowState(iced::Size, bool),
    FocusNext(bool),
}
#[derive(Default, Debug)]
struct Preview {
    width: usize,
    code: String,
    lines: Vec<String>,
    program: Option<String>,
    error: Option<String>,
    truncated: bool,
    encoding: &'static str,
}
impl Preview {
    fn load(path: &Path) -> Self {
        let mut bytes = Vec::new();
        if let Err(e) =
            std::fs::File::open(path).and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        {
            return Self {
                error: Some(crate::i18n::render("Не удалось прочитать файл. {e}", &[&e])),
                ..Default::default()
            };
        }
        let truncated = bytes.len() > LIMIT as usize;
        bytes.truncate(LIMIT as usize);
        if bytes.contains(&0) {
            return Self {
                error: Some(tr("Двоичный файл. Текстовый просмотр недоступен.").into()),
                ..Default::default()
            };
        }
        let (code, encoding) = match String::from_utf8(bytes) {
            Ok(s) => (s, "UTF-8"),
            Err(e) => (project::decode(e.as_bytes()), "Windows-1251"),
        };
        let code = code.trim_start_matches('\u{feff}').to_owned();
        let lines: Vec<_> = code.lines().map(|s| s.replace('\t', "    ")).collect();
        let program = lines.iter().take(100).find_map(|s| {
            let s = s.trim_start().strip_prefix(['O', 'o'])?;
            let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
            (!digits.is_empty()).then(|| format!("O{digits}"))
        });
        Self {
            width: lines.iter().map(|s| s.chars().count()).max().unwrap_or(0),
            code,
            lines,
            program,
            error: None,
            truncated,
            encoding,
        }
    }
}
#[derive(Clone, Default)]
struct Item {
    path: PathBuf,
    name: String,
    folder: usize,
    location: String,
    project: String,
    meta: Option<Meta>,
    favorite: bool,
}
#[derive(Default)]
struct Studio {
    workspace: workspace::State,
    headless: bool,
    mcp: mcp::Panel,
    editor: editor::Workspace,
    nc: nc::Data,
    macros: macros::Panel,
    changes: changes::Panel,
    dashboard: dashboard::Dashboard,
    cnc_panel: cnc_panel::Panel,
    lib: Library,
    read_only: bool,
    net: [String; 3],
    page: Page,
    expanded: HashSet<usize>,
    query: String,
    filter: Filter,
    sort: Sort,
    desc: bool,
    items: Vec<Item>,
    picked: Option<usize>,
    selection: batch::Selection,
    batch: Option<Arc<batch::Plan>>,
    batch_id: u64,
    external: Vec<PathBuf>,
    metadata: Arc<HashMap<PathBuf, Meta>>,
    meta_id: usize,
    scanning: bool,
    sent: HashMap<PathBuf, String>,
    preview: Option<Arc<Preview>>,
    read_id: usize,
    model: Model,
    language: Language,
    modal: Dialog,
    draft: String,
    replace: bool,
    skip_reload: bool,
    error: String,
    notice: String,
    remote: Option<machine::Catalog>,
    machine_dir: MachineDir,
    upload: Option<PathBuf>,
    confirm_data: bool,
    last_read: Option<String>,
    failed: bool,
    progress: Option<Progress>,
    busy: Option<(Action, Arc<AtomicBool>, String)>,
    cancelling: bool,
    with_ladder: bool,
    panels: panels::Panels,
    width: f32,
    height: f32,
}
fn scroll(id: &'static str, y: f32) -> Task<Msg> {
    operation::scroll_to(id, scrollable::AbsoluteOffset { x: 0., y })
}
impl Studio {
    fn new(panels: panels::Panels) -> (Self, Task<Msg>) {
        let (lib, warning, read_only) = Library::load();
        let size = panels.window_size();
        let mut app = Self {
            nc: nc::Data::new(lib.model),
            macros: macros::Panel::default(),
            lib,
            panels,
            width: size.width,
            height: size.height,
            read_only,
            ..Self::default()
        };
        if let Some(first) = app.lib.folders.first() {
            app.expanded.insert(first.id);
        }
        if let Some(e) = warning {
            app.modal = Dialog::Result(false, tr("Загрузка библиотеки").into(), e)
        }
        app.rebuild();
        let tasks = Task::batch([app.refresh_meta(), app.pick(0), app.init_mcp()]);
        (app, tasks)
    }
    fn subscriptions(&self) -> Subscription<Msg> {
        Subscription::batch([
            Subscription::run(monitor::ticks),
            if let Some(inbox) = &self.editor.inbox {
                Subscription::run_with(inbox.dir.clone(), cam::requests)
            } else {
                Subscription::none()
            },
            window::close_requests().map(|_| Msg::Close),
            iced::event::listen_with(|event, status, id| match event {
                iced::Event::Window(
                    window::Event::Opened { size, .. } | window::Event::Resized(size),
                ) => Some(Msg::Resize(id, size)),
                iced::Event::Window(window::Event::Unfocused) => Some(Msg::DismissMenu),
                iced::Event::Window(window::Event::FileDropped(p)) => Some(Msg::Drop(p)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    physical_key,
                    repeat,
                    ..
                }) => Self::shortcut(key, physical_key, modifiers, repeat, status),
                _ => None,
            }),
        ])
    }
    fn shortcut(
        key: keyboard::Key,
        physical_key: keyboard::key::Physical,
        modifiers: keyboard::Modifiers,
        repeat: bool,
        status: iced::event::Status,
    ) -> Option<Msg> {
        use editor::{Event as Ed, Tool};
        use keyboard::{
            Key,
            key::{Code, Named, Physical},
        };
        if let Physical::Code(code) = physical_key
            && !repeat
            && !modifiers.alt()
        {
            let cmd = modifiers.command();
            let shift = modifiers.shift();
            let action = match code {
                Code::KeyS if cmd => Some(Ed::Save(shift)),
                Code::KeyN if cmd => Some(Ed::New),
                Code::KeyW if cmd => Some(Ed::Close),
                Code::KeyH if cmd => Some(Ed::Tool(Tool::Replace)),
                Code::KeyG if cmd => Some(Ed::Tool(Tool::Line)),
                Code::KeyZ if cmd => Some(Ed::History(shift)),
                Code::KeyY if cmd => Some(Ed::History(true)),
                Code::F3 => Some(Ed::Next(shift)),
                Code::Equal | Code::NumpadAdd if cmd => Some(Ed::Zoom(1)),
                Code::Minus | Code::NumpadSubtract if cmd => Some(Ed::Zoom(-1)),
                _ => None,
            };
            if let Some(e) = action {
                return Some(Msg::Ed(e));
            }
        }
        match (key.as_ref(), physical_key) {
            (Key::Named(Named::Escape), _) => Some(Msg::Escape),
            (_, Physical::Code(Code::KeyK | Code::KeyF)) if modifiers.command() => {
                Some(Msg::Search)
            }
            (_, Physical::Code(Code::Space))
                if !repeat && modifiers == keyboard::Modifiers::CTRL =>
            {
                Some(Msg::SendSelected)
            }
            (_, Physical::Code(Code::Space | Code::Enter | Code::NumpadEnter))
                if !repeat && modifiers.is_empty() =>
            {
                Some(Msg::DialogKey {
                    uncaptured_enter: key.as_ref() == Key::Named(Named::Enter)
                        && status != iced::event::Status::Captured,
                })
            }
            (_, Physical::Code(Code::KeyO)) if modifiers.command() => Some(Msg::Open),
            (Key::Named(Named::Tab), _) => Some(Msg::FocusNext(modifiers.shift())),
            _ if status == iced::event::Status::Captured => None,
            (Key::Named(Named::Delete), _) if !repeat && modifiers.is_empty() => Some(Msg::AskDelete(None)),
            (_, Physical::Code(Code::KeyA)) if modifiers.control() => Some(Msg::SelectAll),
            (Key::Named(Named::ArrowUp), _) => Some(Msg::Move(-1, modifiers)),
            (Key::Named(Named::ArrowDown), _) => Some(Msg::Move(1, modifiers)),
            (Key::Named(Named::F5), _) => Some(Msg::Refresh),

            _ => None,
        }
    }
    fn save(&mut self) {
        if self.headless { return; }
        if self.read_only {
            self.notice = tr("Библиотека только для чтения. Изменения временные.").into();
            return;
        }
        if let Err(e) = self.lib.save() {
            self.notice = crate::i18n::render("Не удалось сохранить библиотеку. {e}", &[&e])
        }
    }
    fn selected(&self) -> Option<&Item> {
        self.items.get(self.picked?)
    }
    fn current_folder(&self) -> usize {
        if let Page::Folder(i) = self.page {
            i
        } else {
            0
        }
    }
    fn label(&self, id: usize) -> &str {
        let Some(f) = self.lib.folder(id) else {
            return tr("Вне проектов");
        };
        if !f.custom_name
            && f.parent != 0
            && self
                .lib
                .folder(f.parent)
                .is_some_and(|p| p.source.is_some())
        {
            match f.name.as_str() {
                "Программы" => return tr("Программы"),
                "Системные файлы" => return tr("Системные файлы"),
                "Лестничные схемы" => return "Ladder",
                _ => {}
            }
        }
        &f.name
    }
    fn title(&self) -> &str {
        match self.page {
            Page::All | Page::Stars => tr("Файлы"),
            Page::Folder(i) => self.label(i),
            Page::Data | Page::Macros | Page::Plc | Page::Servo | Page::Changes => tr("Наладка"),
            Page::Status | Page::Panel => tr("Мониторинг"),
            Page::Mcp => tr("MCP Сервер"),
            Page::Machine => tr("Файлы"),
            Page::History => tr("Журнал"),
        }
    }
    fn rebuild(&mut self) {
        let mut items = Vec::new();
        let favorites_only = self.page == Page::Stars || self.favorites_active();
        let mut matching_files = 0;
        let search = self.query.trim().to_lowercase();
        let mut seen = HashSet::new();
        let mut add = |path: &Path, id, project: &str, location: &str| {
            if !seen.insert(path.to_owned()) {
                return;
            }
            let name = basename(path);
            if self.filter == Filter::Cnc && !name.to_ascii_lowercase().ends_with(".cnc") {
                return;
            }
            if !search.is_empty()
                && !format!("{name} {location}")
                    .to_lowercase()
                    .contains(&search)
            {
                return;
            }
            let meta = self.metadata.get(path);
            if self.filter == Filter::Changed && meta.and_then(|m| m.changed) != Some(true)
            {
                return;
            }
            if self.filter == Filter::Missing && !meta.is_some_and(|m| m.missing) {
                return;
            }
            matching_files += 1;
            let favorite = self.lib.stars.contains(path);
            if favorites_only && !favorite {
                return;
            }
            items.push(Item {
                path: path.to_owned(),
                name,
                folder: id,
                project: project.into(),
                location: location.into(),
                meta: meta.cloned(),
                favorite,
            });
        };
        match self.page {
            Page::Machine => {
                if let Some(Ok(files)) = self.remote.as_ref().and_then(|c| c.get(&self.machine_dir))
                {
                    for file in files
                        .iter()
                        .filter(|e| e.name.to_lowercase().contains(&search))
                    {
                        items.push(Item {
                            name: file.name.clone(),
                            path: PathBuf::from(self.machine_dir.path()).join(&file.name),
                            project: tr("ЧПУ").into(),
                            location: self.machine_dir.path().into(),
                            meta: Some(Meta {
                                bytes: file.size as u64,
                                ..Default::default()
                            }),
                            ..Default::default()
                        });
                    }
                }
            }
            Page::Data | Page::Macros | Page::Plc | Page::Servo | Page::Changes | Page::Status | Page::Panel | Page::Mcp | Page::History => {}
            _ => {
                let parent = self.current_folder();
                for f in &self.lib.folders {
                    let ids = self.lib.ancestors(f.id);
                    if parent != 0 && !ids.contains(&parent) {
                        continue;
                    }
                    let project = self.label(ids[0]);
                    let loc = ids
                        .iter()
                        .map(|i| self.label(*i))
                        .collect::<Vec<_>>()
                        .join(" / ");
                    for path in &f.files {
                        add(path, f.id, project, &loc)
                    }
                }
                if parent == 0 {
                    for path in self.external.iter().chain(&self.lib.stars) {
                        add(path, 0, tr("Локально"), tr("Вне проектов"))
                    }
                }
            }
        }
        items.sort_by_cached_key(|e| e.name.to_lowercase());
        match self.sort {
            Sort::Project => items.sort_by_cached_key(|e| e.project.to_lowercase()),
            Sort::Name => items.sort_by_key(|e| !e.name.to_ascii_lowercase().ends_with(".cnc")),
            Sort::Size => items.sort_by_key(|e| e.meta.as_ref().map(|m| m.bytes)),
            Sort::Date => items.sort_by_key(|e| e.meta.as_ref().map(|m| m.modified)),
        }
        if self.desc {
            items.reverse()
        }
        if !self.selection.paths.is_empty() {
            let visible: HashSet<_> = items.iter().map(|f| &f.path).collect();
            self.selection.paths.retain(|p| visible.contains(p));
        }
        self.workspace.matching_files = matching_files;
        self.items = items;
    }
    fn refresh_meta(&mut self) -> Task<Msg> {
        self.scan(true)
    }
    fn scan(&mut self, force: bool) -> Task<Msg> {
        if self.scanning && !force {
            return Task::none();
        }
        self.scanning = true;
        self.meta_id += 1;
        let id = self.meta_id;
        let paths: HashSet<_> = self
            .lib
            .folders
            .iter()
            .flat_map(|f| &f.files)
            .chain(&self.lib.stars)
            .chain(&self.external)
            .cloned()
            .collect();
        let old = self.metadata.clone();
        let sent = self.sent.clone();
        Task::perform(
            async move {
                let map = paths
                    .into_iter()
                    .map(|p| {
                        let meta = monitor::inspect(&p, old.get(&p), sent.get(&p), force);
                        (p, meta)
                    })
                    .collect();
                Arc::new(map)
            },
            move |res| Msg::Loaded(id, res),
        )
    }
    fn pick(&mut self, i: usize) -> Task<Msg> {
        self.selection = batch::Selection::default();
        if let Some(f) = self.items.get(i)
        {
            self.selection.paths.insert(f.path.clone());
        }
        self.focus_row(i)
    }
    fn focus_row(&mut self, i: usize) -> Task<Msg> {
        self.read_id += 1;
        self.preview = None;
        self.picked = self.items.get(i).map(|_| i);
        if self.page == Page::Machine {
            return Task::none();
        }
        let Some(item) = self.selected() else {
            return Task::none();
        };
        let path = item.path.clone();
        let id = self.read_id;
        Task::batch([
            scroll("code", 0.),
            Task::perform(async move { Arc::new(Preview::load(&path)) }, move |p| {
                Msg::Read(id, p)
            }),
        ])
    }
    fn reset_rows(&mut self) -> Task<Msg> {
        self.rebuild();
        Task::batch([scroll("files", 0.), self.pick(0)])
    }
    fn navigate(&mut self, page: Page) -> Task<Msg> {
        self.modal = Dialog::None;
        self.error.clear();
        if page == Page::Data
            && let Err(e) = self.nc.history(&self.lib.net)
        {
            self.notice = e
        }
        if self.page==Page::Changes {self.changes.invalidate();}
        if page==Page::History && !self.headless {self.changes.refresh(true);}
        self.remember_files();
        if !self.headless && self.page==Page::Macros && page!=Page::Macros && self.macros.busy {self.macros.invalidate();}
        self.workspace.remember(self.page,&self.query,self.filter);
        if matches!(page,Page::All|Page::Folder(_)) {self.workspace.pc=page;}
        self.page = page;
        self.query.clear();
        self.filter = Filter::All;
        if !self.headless && self.page != Page::Stars {
            self.workspace.restore(page,&mut self.query,&mut self.filter);
        }
        if let Page::Folder(id) = page {
            self.expanded.extend(self.lib.ancestors(id))
        }
        if page == Page::Machine && !matches!(self.sort, Sort::Name | Sort::Size) {
            self.sort = Sort::Name;
            self.desc = false
        }
        self.restore_files()
    }
    fn reveal_selected(&self) -> Task<Msg> {
        let row = self.picked.unwrap_or(0) as f32 * rows::HEIGHT;
        scroll("files", (row - (self.height - 265.) / 2.).max(0.))
    }
    fn add_paths(&mut self,id:usize,files:Vec<PathBuf>)->Task<Msg>{
        let Some(f)=self.lib.folders.iter_mut().find(|f|f.id==id) else{return Task::none()};
        for p in files {
            if !f.files.contains(&p){ f.files.push(p) }
        }
        self.save();
        Task::batch([self.navigate(Page::Folder(id)),self.refresh_meta()])
    }
    fn open_path(&mut self, path: PathBuf) -> Task<Msg> {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ncp"))
        {
            return match self.lib.import(&path) {
                Ok(id) => {
                    self.save();
                    Task::batch([self.navigate(Page::Folder(id)), self.refresh_meta()])
                }
                Err(e) => self.fail(tr("Импорт проекта"), e),
            };
        }
        if !self.external.contains(&path) {
            self.external.push(path.clone())
        }
        self.modal = Dialog::None;
        self.page = Page::All;
        self.workspace.pc=Page::All;
        self.workspace.favorites=false;
        self.query.clear();
        self.filter = Filter::All;
        self.rebuild();
        let index = self.items.iter().position(|f| f.path == path).unwrap_or(0);
        Task::batch([
            self.pick(index),
            self.reveal_selected(),
            self.refresh_meta(),
        ])
    }
    fn fail(&mut self, title: &str, e: String) -> Task<Msg> {
        self.modal = Dialog::Result(false, title.into(), e);
        Task::none()
    }
    fn modal(&mut self, dialog: Dialog) -> Task<Msg> {
        self.mcp.invalidate_plan();
        self.error.clear();
        self.batch = None;
        self.upload = None;
        self.confirm_data = false;
        self.replace = dialog == Dialog::Transfer(Action::Send);
        self.draft.clear();
        match dialog {
            Dialog::New(0) => self.with_ladder = false,
            Dialog::Rename(id) => self.draft = self.label(id).to_owned(),
            Dialog::Settings => {
                self.workspace.interface=false;
                self.workspace.connection_help=false;
                self.model = self.lib.model;
                self.net = self.lib.net.clone();
                self.language = Language::active()
            }
            Dialog::Transfer(_) => {
                if let Some(i) = self.selected() {
                    if self.page == Page::Machine || self.transfer_dir() != MachineDir::Programs {
                        self.draft = i.name.clone()
                    } else if valid_name(&i.name) {
                        self.draft = i.name.to_ascii_uppercase()
                    }
                }
            }
            _ => {}
        }
        self.modal = dialog;
        if matches!(self.modal, Dialog::New(_) | Dialog::Rename(_)) {
            return operation::focus("draft");
        }
        Task::none()
    }
    fn accept(&mut self) -> Task<Msg> {
        match self.modal {
            Dialog::Transfer(Action::Send) => return self.network(Action::Send),
            Dialog::Batch(_) => return self.start_batch(),
            Dialog::None if self.page != Page::Machine && self.selected().is_some() => {
                return self.modal(Dialog::Code);
            }
            Dialog::Settings => {
                if let Err(e) = config(&self.net) {
                    self.error = e;
                    return Task::none();
                }
                if self.language != Language::active() {
                    if !self.headless && let Err(e) = library::save_language(self.language) {
                        self.error = e.to_string();
                        return Task::none();
                    }
                    if self.headless { self.language.activate_local(); } else { self.language.activate(); }
                    self.nc.relabel();
                }
                let net = self.net.clone().map(|s| s.trim().to_owned());
                self.notice = tr("Настройки сохранены").into();
                if self.lib.net != net || self.lib.model != self.model {
                    let reset = self.lib.model.profile() != self.model.profile()
                        || self.lib.net[..2] != net[..2];
                    self.changes.reset_connection();
                    self.workspace.tool=None;
                    self.workspace.plc=Default::default();
                    self.workspace.servo=Default::default();
                    if matches!(self.page,Page::Plc|Page::Servo) && self.model!=Model::Mdi {self.page=Page::Changes;}
                    self.workspace.cnc_selection=Default::default();
                    self.macros.invalidate();
                    self.dashboard.reset();
                    self.cnc_panel.reset();
                    self.mcp.reset_session();
                    self.lib.net = net;
                    self.lib.model = self.model;
                    if self.page == Page::Panel && self.lib.model != Model::Mdi {
                        self.page = Page::All;
                    }
                    if reset {
                        self.nc = nc::Data::new(self.model);
                        self.remote = None;
                        self.last_read = None;
                        self.failed = false;
                        self.sent.clear();
                        if self.page == Page::Data
                            && let Err(e) = self.nc.history(&self.lib.net)
                        {
                            self.notice = e
                        }
                    }
                    self.save();
                }
                self.modal = Dialog::None;
                let path = self.selected().map(|i| (i.path.clone(), i.name.clone()));
                self.rebuild();
                let index = path
                    .and_then(|(p, n)| self.items.iter().position(|f| f.path == p && f.name == n))
                    .unwrap_or(0);
                return self.pick(index);
            }
            Dialog::New(id) | Dialog::Rename(id) => {
                let name = self.draft.trim().to_owned();
                let rename = matches!(self.modal, Dialog::Rename(_));
                let parent = if rename {
                    self.lib.folder(id).map_or(0, |f| f.parent)
                } else {
                    id
                };
                if name.is_empty() || name.chars().count() > 64 {
                    self.error = tr("Введите от 1 до 64 символов").into();
                    return Task::none();
                }
                if self.lib.folders.iter().any(|f| {
                    f.parent == parent
                        && f.name.to_lowercase() == name.to_lowercase()
                        && (!rename || f.id != id)
                }) {
                    self.error = tr("Такое имя уже используется").into();
                    return Task::none();
                }
                let folder = if rename {
                    if let Some(f) = self.lib.folders.iter_mut().find(|f| f.id == id) {
                        f.ladder = f.is_ladder();
                        f.custom_name = true;
                        f.name = name
                    }
                    id
                } else {
                    let id = self.lib.create(parent, name);
                    if let Some(f) = self.lib.folders.last_mut() {
                        f.custom_name = true
                    }
                    id
                };
                if !rename && parent == 0 && self.with_ladder {
                    self.lib.ensure_ladder(folder);
                }
                self.save();
                return self.navigate(Page::Folder(folder));
            }
            Dialog::Unlink => {
                if let Some(item) = self.selected().cloned() {
                    if let Some(f) = self.lib.folders.iter_mut().find(|f| f.id == item.folder) {
                        f.files.retain(|p| *p != item.path)
                    }
                    self.external.retain(|p| *p != item.path);
                    self.lib.stars.remove(&item.path);
                }
            }
            Dialog::Reload(id) => {
                let Some(path) = self.lib.folder(id).and_then(|f| f.source.clone()) else {
                    return Task::none();
                };
                let mut imported = Library::default();
                if let Err(e) = imported.import(&path) {
                    self.error = e;
                    return Task::none();
                }
                let offset = self
                    .lib
                    .folders
                    .iter()
                    .map(|f| f.id)
                    .max()
                    .unwrap_or_default();
                for f in &mut imported.folders {
                    f.id += offset;
                    if f.parent != 0 {
                        f.parent += offset
                    }
                }
                self.lib.remove(id);
                self.lib.folders.extend(imported.folders);
                self.save();
                return Task::batch([self.navigate(Page::Folder(offset + 1)), self.refresh_meta()]);
            }
            Dialog::Remove(id) => {
                let parent = self.lib.folder(id).map_or(0, |f| f.parent);
                self.lib.remove(id);
                self.expanded.retain(|i| self.lib.folder(*i).is_some());
                self.save();
                return self.navigate(if parent == 0 {
                    Page::All
                } else {
                    Page::Folder(parent)
                });
            }
            Dialog::ClearLog => if let Err(e)=self.clear_operations(){return self.fail(tr("Ошибка журнала"),e.to_string())},
            _ => return Task::none(),
        }
        self.save();
        self.modal = Dialog::None;
        self.reset_rows()
    }

    fn network(&mut self, action: Action) -> Task<Msg> {
        self.network_with(action,None,None)
    }
    fn network_with(&mut self, action:Action, chosen:Option<(PathBuf,bool)>, expected_hash:Option<String>) -> Task<Msg> {
        if self.busy.is_some() {
            return Task::none();
        }
        if let Err(e) = self.lib.model.check_network() {
            return self.fail(tr("Контроллер ЧПУ"), e);
        }
        let cfg = match config(&self.lib.net) {
            Ok(c) => c,
            Err(e) => return self.fail(tr("Проверьте настройки связи"), e),
        };
        let name = self.machine_name();
        let data = self.transfer_dir() != MachineDir::Programs;
        if action == Action::Send
            && (self.modal != Dialog::Transfer(Action::Send) || data && !self.confirm_data)
        {
            return Task::none();
        }
        let remote = if action == Action::List {
            DIR.to_owned()
        } else if let Some(path) = self.machine_path(&name) {
            path
        } else {
            self.error = if data {
                tr("Файл не подходит для выбранного каталога.")
            } else {
                tr("Нужно имя вида O1234.CNC с латинской буквой O")
            }
            .into();
            return Task::none();
        };
        let mut local = PathBuf::new();
        let mut replace = false;
        match action {
            Action::Send | Action::Compare if self.page != Page::Machine => {
                let Some(item) = self.selected() else {
                    return Task::none();
                };
                if self.modal != Dialog::Transfer(action) {
                    return Task::none();
                }
                if action == Action::Send && self.editor.active && !self.editor.sendable(&item.path)
                {
                    self.error = tr("Сначала сохраните актуальную версию файла").into();
                    return Task::none();
                }
                local = item.path.clone();
                replace = self.replace;
            }
            Action::Send => {
                let Some(path) = self.upload.clone() else {
                    return Task::none();
                };
                local = path;
                replace = self.replace
            }
            Action::Compare | Action::Receive if chosen.is_some() => {
                (local, replace) = chosen.unwrap();
            }
            Action::Receive | Action::Compare if self.headless => {
                return self.fail(tr("Проверьте настройки связи"),"MCP requires an explicit file path".into());
            }
            Action::Compare => {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("Сравнить с файлом на ПК"))
                    .pick_file()
                else {
                    return Task::none();
                };
                local = path;
            }
            Action::Receive => {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("Скачать на ПК"))
                    .set_file_name(&name)
                    .save_file()
                else {
                    return Task::none();
                };
                replace = path.exists();
                local = path;
            }
            _ => {}
        }
        let title = match action {
            Action::Delete => return Task::none(),
            Action::List => tr("Чтение каталога").to_owned(),
            Action::Send => crate::i18n::render("Отправка {name}", &[&name]),
            Action::Receive => crate::i18n::render("Загрузка {name}", &[&name]),
            Action::Compare => crate::i18n::render("Сравнение {name}", &[&name]),
            Action::Stat => crate::i18n::render("Размер {name}", &[&name]),
        };
        let (meter, updates) = if matches!(action, Action::Send | Action::Receive | Action::Compare)
        {
            self.progress = Some(Progress::default());
            Meter::start(cfg.cancelled.clone())
        } else {
            (Meter::default(), Task::none())
        };
        self.busy = Some((action, cfg.cancelled.clone(), title));
        self.cancelling = false;
        self.modal = Dialog::None;
        self.error.clear();
        self.replace = false;
        let expected = if expected_hash.is_some() {expected_hash} else if action == Action::Send && self.editor.active {
            self.editor.current().map(editor::Document::saved_hash)
        } else {
            None
        };
        let reload = replace && (if self.headless {self.mcp.reload_confirmed} else {!self.skip_reload});
        let job = Job {
            config: cfg,
            remote,
            action,
            local,
            replace,
        };
        Task::batch([
            updates,
            progress::worker(move || {
                let mut meter = meter;
                let path = if job.action == Action::Send {
                    String::new()
                } else {
                    job.remote.clone()
                };
                Msg::Finished(
                    job.execute_with_reload(expected.as_deref(), &mut meter, reload)
                        .map_err(|e| transfer::read_error(&path, e)),
                )
            }),
        ])
    }
    fn finish(&mut self, result: Result<Outcome, String>) -> Task<Msg> {
        self.progress = None;
        let Some((action, _, title)) = self.busy.take() else {
            return Task::none();
        };
        let mut task = Task::none();
        let ok = result.is_ok();
        let mut show = true;
        let detail = match result {
            Ok(Outcome::Catalog(list)) => {
                self.last_read = Some(chrono::Local::now().format("%H:%M:%S").to_string());
                self.failed = false;
                let n: usize = list
                    .values()
                    .filter_map(|s| s.as_ref().ok())
                    .map(Vec::len)
                    .sum();
                self.remote = Some(list);
                task = self.navigate(Page::Machine);
                show = false;
                crate::i18n::render("Каталог обновлён. Файлов: {n}", &[&n])
            }
            Ok(Outcome::Saved(p, n)) => {
                let message = format!("{} · {}", p.display(), library::size(n as u64));
                task = if self.page == Page::Machine && self.machine_dir != MachineDir::Programs {
                    self.refresh_meta()
                } else {
                    self.open_path(p)
                };
                message
            }
            Ok(Outcome::Uploaded(s, path, hash)) => {
                self.remote = None;
                self.last_read = None;
                self.sent.insert(path, hash);
                task = self.refresh_meta();
                s
            }
            Ok(Outcome::Info(s)) => s,
            Err(e) => {
                if action == Action::List {
                    self.failed = true;
                }
                if action == Action::Send {
                    self.remote = None;
                    self.last_read = None;
                }
                e
            }
        };
        if action == Action::Send && self.page == Page::Machine {
            self.upload = None;
            self.remote = None;
            self.last_read = None;
            task = Task::batch([task, self.reset_rows()]);
        }
        self.lib.history.insert(
            0,
            Record {
                mcp:self.headless, transfer:matches!(action,Action::Send|Action::Receive|Action::Delete),
                date: library::now(),
                target: format!(
                    "{} · {}:{}",
                    self.lib.model, self.lib.net[0], self.lib.net[1]
                ),
                title: title.clone(),
                detail: detail.clone(),
                ok,
            },
        );
        self.operation_logged();
        self.save();
        if show {
            self.modal = Dialog::Result(ok, title, detail)
        }
        task
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Mcp(e) = msg { return self.mcp_event(e); }
        if let Msg::Changes(e) = msg {return self.change_event(e);}
        if matches!(msg,Msg::Poll) && self.page==Page::History && !self.headless { self.changes.refresh(false); }
        let task = self.dispatch(msg);
        if (self.cnc_panel.busy || self.cnc_panel.watch)
            && (self.page!=Page::Panel || self.editor.active || self.modal!=Dialog::None || self.busy.is_some()) {
            self.cnc_panel.stop();
        }
        if (self.dashboard.busy || self.dashboard.watch)
            && (self.page != Page::Status
                || self.editor.active
                || self.modal != Dialog::None
                || self.busy.is_some())
        {
            self.dashboard.stop();
        }
        task
    }
    fn dispatch(&mut self, msg: Msg) -> Task<Msg> {
        use editor::Event as Ed;
        let free = self.busy.is_none() && self.modal == Dialog::None;
        match msg {
            Msg::Workspace(r) if free || self.modal==Dialog::Settings || matches!(r,Route::Servo(servo::Event::Done(_)) | Route::ToolDone(_) | Route::ToolProgress(..) | Route::Plc(plc::Event::Done(..) | plc::Event::Written(..) | plc::Event::Confirm)) => return self.route(r),
            Msg::Workspace(_) => return Task::none(),
            Msg::DismissMenu => {
                if matches!(self.modal,Dialog::File(_)|Dialog::ProgramMenu(_)){self.modal=Dialog::None;}
                return Task::none();
            }
            Msg::Incoming(files) if files.is_empty() => return Self::bring_forward(),
            Msg::Incoming(files) => return self.incoming(files),
            Msg::Ed(Ed::Selected)
                if self.busy.is_none()
                    && matches!(self.modal, Dialog::None | Dialog::Code | Dialog::File(_)) =>
            {
                return self.editor_event(Ed::Selected);
            }
            Msg::Ed(e) if free && (self.editor.active || matches!(e, Ed::New | Ed::Show)) => {
                return self.editor_event(e);
            }
            Msg::Ed(_) => return Task::none(),
            Msg::Poll if free && !self.editor.waiting.is_empty() && !self.editor.closing => {
                return self.incoming(vec![]);
            }
            Msg::DiskChanges(changes) => {
                self.editor.finish_poll(changes, free);
                return Task::none();
            }
            Msg::Poll if free && !self.editor.closing => {
                return Task::batch([self.editor.poll(false), self.scan(false)]);
            }
            Msg::Drop(p) if free && self.editor.active => return self.incoming(vec![p]),
            Msg::Open if free && self.editor.active => return self.editor_event(Ed::Open),
            Msg::SendSelected if free && self.editor.active => return self.editor_event(Ed::Send),
            Msg::Search if free && self.editor.active => {
                return self.editor_event(Ed::Tool(editor::Tool::Find));
            }
            Msg::Escape if free && self.editor.active => return self.editor_event(Ed::Back),
            Msg::Refresh if free && self.editor.active => return self.editor_event(Ed::Check),
            Msg::Move(..) | Msg::SelectAll | Msg::DialogKey { .. } | Msg::Accept
                if free && self.editor.active =>
            {
                return Task::none();
            }
            _ => {}
        }
        match msg {
            Msg::PanelWidth(side, width, commit) => {
                self.resize_panel(side, width, commit);
                return Task::none();
            }
            Msg::Resize(id, size) => {
                if size.width <= 0. || size.height <= 0. {
                    return Task::none();
                }
                self.width = size.width;
                self.height = size.height;
                return window::is_maximized(id).map(move |max| Msg::WindowState(size, max));
            }
            Msg::WindowState(size, max) => {
                if size == iced::Size::new(self.width, self.height) {
                    self.panels.remember_window(size, max);
                }
                return Task::none();
            }
            Msg::Close => {
                if self.busy.is_none() {
                    return self.editor_event(Ed::Exit);
                }
                self.notice = tr("Сначала завершите или отмените передачу").into();
                return Task::none();
            }
            Msg::Poll => return self.scan(false),
            Msg::Loaded(id, map) => {
                if id != self.meta_id {
                    return Task::none();
                }
                self.scanning = false;
                if self.notice == tr("Обновление файлов") {
                    self.notice.clear()
                }
                if self.metadata == map {
                    return Task::none();
                }
                let refresh = self
                    .selected()
                    .is_some_and(|item| self.metadata.get(&item.path) != map.get(&item.path));
                self.metadata = map;
                if !matches!(self.page, Page::Machine | Page::Data | Page::Macros | Page::Plc | Page::Servo | Page::Changes | Page::Status | Page::Panel | Page::Mcp | Page::History) {
                    let path = self.selected().map(|f| f.path.clone());
                    self.rebuild();
                    self.picked = path.and_then(|p| self.items.iter().position(|f| f.path == p));
                    if self.picked.is_none() && !self.selection.paths.is_empty() {
                        let next = self
                            .items
                            .iter()
                            .position(|f| self.selection.paths.contains(&f.path))
                            .unwrap();
                        return self.focus_row(next);
                    }
                    if self.picked.is_none() {
                        if matches!(
                            self.modal,
                            Dialog::Transfer(_)
                                | Dialog::File(_)
                                | Dialog::Code
                                | Dialog::Unlink
                                | Dialog::ChooseFolder
                        ) {
                            self.modal = Dialog::None
                        }
                        return self.pick(0);
                    }
                    if refresh {
                        return self.focus_row(self.picked.unwrap());
                    }
                }
                return Task::none();
            }
            Msg::Read(id, res) => {
                if id == self.read_id {
                    self.preview = Some(res)
                }
                return Task::none();
            }
            Msg::Dashboard(e) => return self.dashboard_event(e),
            Msg::Panel(e) => return self.panel_event(e),
            Msg::Macro(e) => return self.macro_event(e),
            Msg::Nc(e @ nc::Event::Done(_)) => return self.nc_event(e),
            Msg::Prepared(id, res) => {
                if self.modal == Dialog::Batch(id) {
                    match res {
                        Ok(plan) => self.batch = Some(plan),
                        Err(e) => return self.fail(tr("Отправка на станок"), e),
                    }
                }
                return Task::none();
            }
            Msg::Bytes(flag, p) => {
                if self
                    .busy
                    .as_ref()
                    .is_some_and(|(_, active, _)| Arc::ptr_eq(active, &flag))
                {
                    self.progress = Some(p)
                }
                return Task::none();
            }
            Msg::Progress(s) => {
                if let Some((_, _, title)) = &mut self.busy {
                    *title = s
                }
                return Task::none();
            }
            Msg::Verified(path, hash, detail) => {
                self.sent.insert(path, hash);
                self.lib.history.insert(
                    0,
                    Record {
                        mcp:self.headless, transfer:true,
                        date: library::now(),
                        target: format!(
                            "{} · {}:{}",
                            self.lib.model, self.lib.net[0], self.lib.net[1]
                        ),
                        title: tr("Отправка на станок").into(),
                        detail,
                        ok: true,
                    },
                );
                self.operation_logged();
                return Task::none();
            }
            Msg::BatchEnd(res) => {
                if let Some((_, _, title)) = &mut self.busy {
                    *title = tr("Отправка на станок").into()
                }
                return Task::batch([self.finish(res), self.refresh_meta()]);
            }
            Msg::DeleteDone(catalog,result) => {
                self.failed=catalog.is_none();
                self.last_read=catalog.as_ref().map(|_|chrono::Local::now().format("%H:%M:%S").to_string());
                self.remote=catalog;
                let done=self.finish(result);
                self.rebuild();
                return Task::batch([done,self.pick(self.items.len())]);
            }
            Msg::ProgramDone(result) => return self.program_done(result),
            Msg::Finished(res) => return self.finish(res),
            Msg::Cancel => {
                if let Some((_, flag, _)) = &self.busy {
                    flag.store(true, Ordering::Relaxed);
                    self.cancelling = true
                }
                return Task::none();
            }
            Msg::DialogKey { uncaptured_enter } => {
                if self.busy.is_some() {
                    return self.update(Msg::Cancel);
                }
                if self.modal.dismiss_on_key() {
                    return self.update(Msg::Back);
                }
                if matches!(
                    self.modal,
                    Dialog::Transfer(Action::Send) | Dialog::Batch(_)
                ) || uncaptured_enter
                {
                    return self.update(Msg::Accept);
                }
                return Task::none();
            }
            _ if self.busy.is_some() => return Task::none(),
            _ => {}
        }
        self.notice.clear();
        match msg {
            Msg::Nc(e) if self.page == Page::Data && self.modal == Dialog::None => {
                return self.nc_event(e);
            }
            Msg::MachineDir(dir) if self.page == Page::Machine && self.modal == Dialog::None => {
                self.machine_dir = dir;
                self.query.clear();
                return self.reset_rows();
            }
            Msg::Upload if self.page == Page::Machine && self.modal == Dialog::None => {
                return self.choose_upload();
            }
            Msg::ConfirmData(v) => self.confirm_data = v,
            Msg::Page(Page::Panel) => {
                if self.lib.model != Model::Mdi { return Task::none(); }
                self.cnc_panel.standard = self.lib.panel_standard;
                self.dashboard.stop();
                let open=self.navigate(Page::Panel);
                let event = if self.headless { cnc_panel::Event::Read } else { cnc_panel::Event::Watch };
                return Task::batch([open, self.panel_event(event)]);
            }
            Msg::Page(Page::Status) => {
                self.cnc_panel.stop();
                let open = self.navigate(Page::Status);
                let event = if self.headless { dashboard::Event::Read } else { dashboard::Event::Watch };
                return Task::batch([open, self.dashboard_event(event)]);
            }
            Msg::Page(page) => return self.navigate(page),
            Msg::Expand(id) => {
                if !self.expanded.remove(&id) {
                    self.expanded.insert(id);
                }
            }
            Msg::ProgramMenu(i,point) if free && self.page==Page::Machine && self.machine_dir==MachineDir::Programs && !self.editor.active => {
                let Some(item)=self.items.get(i) else{return Task::none()};
                if self.selection.paths.contains(&item.path){let _=self.focus_row(i);} else {let _=self.pick(i);}
                return self.modal(Dialog::ProgramMenu(point));
            }
            Msg::ProgramDoubleClick(i) if free && self.page==Page::Machine && self.machine_dir==MachineDir::Programs && !self.editor.active => {
                let _=self.pick(i);
                return self.program_action(false);
            }
            Msg::ProgramOpen | Msg::ProgramSelect if matches!(self.modal,Dialog::ProgramMenu(_)) => return self.program_action(matches!(msg,Msg::ProgramSelect)),
            Msg::ProgramDelete if matches!(self.modal,Dialog::ProgramMenu(_)) => {
                self.modal=Dialog::None;
                return self.ask_delete(None);
            }
            Msg::AskDelete(index) if self.page==Page::Machine && self.modal==Dialog::None && !self.editor.active => return self.ask_delete(index),
            Msg::DeleteConfirmed => return self.delete_confirmed(),
            Msg::SendSelected => return self.send_selected(),
            Msg::SendFolder(id) => return self.send_folder(id),
            Msg::StartBatch => return self.start_batch(),
            Msg::Extend(i, c, s) if self.modal == Dialog::None => return self.select_row(i, c, s),
            Msg::SelectAll
                if self.modal == Dialog::None
                    && !self.items.is_empty() =>
            {
                self.selection = batch::Selection::default();
                self.selection.paths = self.items.iter().map(|f| f.path.clone()).collect();
                if self.picked.is_none() {
                    return self.focus_row(0);
                }
                return Task::none();
            }
            Msg::Pick(i) => return self.pick(i),
            Msg::Move(delta, mods)
                if self.modal == Dialog::None
                    && !self.items.is_empty()
                    && !mods.alt()
                    && !mods.logo() =>
            {
                let i = self
                    .picked
                    .unwrap_or(0)
                    .saturating_add_signed(delta as isize)
                    .min(self.items.len() - 1);
                let task = if mods.control() && !mods.shift() {
                    self.selection.add_focus(&self.items[i].path);
                    self.focus_row(i)
                } else {
                    self.select_row(i, mods.control(), mods.shift())
                };
                return Task::batch([task, self.reveal_selected()]);
            }
            Msg::More(i, point) if free && self.page != Page::Machine => {
                let Some(item) = self.items.get(i) else {return Task::none()};
                let pick = if self.selection.paths.contains(&item.path) && self.selection.paths.len()>1 || self.picked==Some(i) {
                    Task::none()
                } else {self.pick(i)};
                return Task::batch([pick,self.modal(Dialog::File(point))]);
            }
            Msg::Preview(i) if free && self.page != Page::Machine => {
                let pick=if self.picked!=Some(i) || self.selection.paths.len()>1 {self.pick(i)} else {Task::none()};
                return Task::batch([pick,self.editor_event(Ed::Selected)]);
            }
            Msg::Star(i) => {
                let Some(item) = self.items.get_mut(i) else {
                    return Task::none();
                };
                if self.page == Page::Machine {
                    return Task::none();
                }
                item.favorite = !item.favorite;
                if item.favorite {
                    self.lib.stars.insert(item.path.clone());
                } else {
                    self.lib.stars.remove(&item.path);
                }
                self.save();
                if self.page == Page::Stars || self.workspace.favorites {
                    self.rebuild();
                    return self.pick(i.min(self.items.len().saturating_sub(1)));
                }
            }
            Msg::Query(s) => {
                self.query = s;
                return self.reset_rows();
            }
            Msg::Search if self.modal == Dialog::None && self.page != Page::History => {
                return operation::focus("search");
            }
            Msg::Filter(f) => {
                self.filter = f;
                self.modal = Dialog::None;
                return self.reset_rows();
            }
            Msg::Sort(s) => {
                self.desc = if self.sort == s {
                    !self.desc
                } else {
                    matches!(s, Sort::Date | Sort::Size)
                };
                self.sort = s;
                let path = self.selected().map(|f| f.path.clone());
                self.rebuild();
                self.picked = path.and_then(|p| self.items.iter().position(|f| f.path == p));
                return self.reveal_selected();
            }
            Msg::Refresh if self.modal == Dialog::None => {
                if self.page == Page::Panel { return self.panel_event(cnc_panel::Event::Read); }
                if self.page == Page::Status {
                    return self.dashboard_event(dashboard::Event::Read);
                }
                if self.page==Page::History {self.changes.refresh(true);return Task::none()}
                if self.page==Page::Changes {
                    if self.changes.review.is_some(){return Task::none()}
                    return if self.changes.kind.column().is_some(){self.route(Route::ReadTool)}else{self.change_event(changes::Event::Read)}
                }
                if self.page == Page::Servo {return self.servo_event(servo::Event::Read);}
                if self.page == Page::Plc {return self.plc_event(plc::Event::Read);}
                if self.page == Page::Macros {return self.macro_event(macros::Event::Read);}
                if self.page == Page::Data {
                    return self.nc_event(nc::Event::Capture);
                }
                if self.page == Page::Machine {
                    return self.network(Action::List);
                }
                self.notice = tr("Обновление файлов").into();
                return Task::batch([
                    self.refresh_meta(),
                    self.focus_row(self.picked.unwrap_or(0)),
                ]);
            }
            Msg::Modal(d) => return self.modal(d),
            Msg::Escape if self.modal == Dialog::None => {
                if self.page==Page::Changes {self.changes.review=None;return Task::none()}
                if self.page==Page::Panel && self.cnc_panel.guide {return self.panel_event(cnc_panel::Event::Guide);}
                if self.page == Page::Status && self.dashboard.guide {
                    return self.dashboard_event(dashboard::Event::Guide);
                }
                if self.selection.paths.len() > 1 {
                    return self.pick(self.picked.unwrap_or(0));
                }
                if !self.query.is_empty() {
                    self.query.clear();
                    return self.reset_rows();
                }
                if self.favorites_active() {
                    return self.route(Route::Favorites);
                }
            }
            Msg::Back | Msg::Escape => return self.modal(Dialog::None),
            Msg::Accept => return self.accept(),
            Msg::FocusNext(back) => {
                return if back {
                    operation::focus_previous()
                } else {
                    operation::focus_next()
                };
            }
            Msg::Input(s) => {
                // Space confirms sending even if the CNC name field still has focus.
                if self.modal == Dialog::Transfer(Action::Send)
                    && s.contains(' ')
                    && s.replace(' ', "") == self.draft
                {
                    return Task::none();
                }
                self.draft = s;
                self.error.clear()
            }
            Msg::ChooseModel(model) => {
                self.model = model;
                self.error.clear()
            }
            Msg::ChooseLanguage(lang) => self.language = lang,
            Msg::Setting(i, s) => {
                self.net[i] = s;
                self.error.clear()
            }
            Msg::Replace(v) => self.replace = v,
            Msg::SkipReload(v) => self.skip_reload = v,
            Msg::WithLadder(v) => self.with_ladder = v,
            Msg::Ladder(project) => {
                if let Some(id) = self.lib.ensure_ladder(project) {
                    self.save();
                    return self.navigate(Page::Folder(id));
                }
            }
            Msg::Link(id) => {
                if let Some(item) = self.selected().cloned()
                    && let Some(f) = self.lib.folders.iter_mut().find(|f| f.id == id)
                {
                    if !f.files.contains(&item.path) {
                        f.files.push(item.path.clone());
                        self.save()
                    }
                    let _ = self.navigate(Page::Folder(id));
                    let index = self
                        .items
                        .iter()
                        .position(|f| f.path == item.path)
                        .unwrap_or(0);
                    return Task::batch([self.pick(index), self.reveal_selected()]);
                }
            }
            Msg::AddFiles(id) => {
                let picker = if self.lib.folder(id).is_some_and(|f| f.is_ladder()) {
                    rfd::FileDialog::new()
                        .set_title(tr("Добавить файлы Ladder"))
                        .add_filter("Ladder", &["ld2", "ld", "lad"])
                        .add_filter(tr("Все файлы"), &["*"])
                } else {
                    rfd::FileDialog::new().set_title(tr("Добавить файлы в проект"))
                };
                if let Some(files) = picker.pick_files() {
                    return self.add_paths(id,files);
                }
            }
            Msg::Import => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(tr("Проект GSKComm"), &["ncp"])
                    .pick_file()
                {
                    return self.open_path(path);
                }
            }
            Msg::Open if self.modal == Dialog::None && self.page == Page::Data => {
                return self.nc_event(nc::Event::Open);
            }
            Msg::Open if matches!(self.modal, Dialog::None | Dialog::Add) => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("Открыть программу или проект"))
                    .pick_file()
                {
                    return self.open_path(path);
                }
            }
            Msg::Drop(path) if self.modal == Dialog::None => return self.open_path(path),
            Msg::Copy | Msg::CopyCode => {
                if matches!(self.modal,Dialog::File(_)){self.modal=Dialog::None;}
                let val = if matches!(msg, Msg::CopyCode) {
                    self.preview.as_ref().map(|p| p.code.clone())
                } else {
                    self.selected().map(|f| f.path.display().to_string())
                };
                if let Some(v) = val {
                    self.notice = tr("Скопировано").into();
                    return iced::clipboard::write(v);
                }
            }
            Msg::Reveal => {
                self.modal = Dialog::None;
                if let Some(item) = self.selected().filter(|f| !f.path.as_os_str().is_empty()) {
                    let result = std::path::absolute(&item.path).and_then(|path| {
                        let mut explorer = std::process::Command::new("explorer.exe");
                        if path.is_file() {
                            explorer.arg("/select,").arg(&path);
                        } else {
                            explorer.arg(path.parent().unwrap_or(&path));
                        }
                        explorer.spawn()
                    });
                    if let Err(e) = result {
                        return self.fail(tr("Не удалось открыть папку"), e.to_string());
                    }
                }
            }
            Msg::Run(action) => return self.network(action),
            _ => {}
        }
        Task::none()
    }
}
