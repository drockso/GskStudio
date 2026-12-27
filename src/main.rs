#![windows_subsystem = "windows"]
mod art;
mod i18n;
use i18n::{Language, tr};
mod model;
use model::Model;
mod library;
mod monitor;
mod nc;
mod panels;
#[allow(dead_code)]
mod project;
mod rows;
mod transfer;
mod view;

use gsk::{client::DirEntry, wire};
use iced::{
    Element, Font, Subscription, Task, Theme, keyboard,
    widget::{operation, scrollable},
    window,
};
use library::{Library, Meta, Record, basename, config, valid_name};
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
    let layout = panels::Panels::load();
    iced::application(move || Studio::new(layout), Studio::update, Studio::view)
        .title("GSK Studio")
        .settings(iced::Settings {
            vsync: false,
            default_font: Font::with_name("Inter"),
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
    File,
    Unlink,
    ChooseFolder,
    Reload(usize),
    Code,
    Filters,
    Transfer(Action),
    Result(bool, String, String),
    ClearLog,
}
#[derive(Clone, Debug)]
enum Msg {
    Nc(nc::Event),
    Page(Page),
    Expand(usize),
    Pick(usize),
    Star(usize),
    More(usize),
    Preview(usize),
    Move(i32),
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
    nc: nc::Data,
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
    error: String,
    notice: String,
    remote: Option<Vec<DirEntry>>,
    last_read: Option<String>,
    failed: bool,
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
        let tasks = Task::batch([app.refresh_meta(), app.pick(0)]);
        (app, tasks)
    }
    fn subscriptions(&self) -> Subscription<Msg> {
        Subscription::batch([
            Subscription::run(monitor::ticks),
            window::close_requests().map(|_| Msg::Close),
            iced::event::listen_with(|event, status, id| match event {
                iced::Event::Window(
                    window::Event::Opened { size, .. } | window::Event::Resized(size),
                ) => Some(Msg::Resize(id, size)),
                iced::Event::Window(window::Event::FileDropped(p)) => Some(Msg::Drop(p)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    physical_key,
                    ..
                }) => {
                    use keyboard::{
                        Key,
                        key::{Code, Named, Physical},
                    };
                    match (key.as_ref(), physical_key) {
                        (Key::Named(Named::Escape), _) => Some(Msg::Escape),
                        (_, Physical::Code(Code::KeyK | Code::KeyF)) if modifiers.command() => {
                            Some(Msg::Search)
                        }
                        (_, Physical::Code(Code::KeyO)) if modifiers.command() => Some(Msg::Open),
                        (Key::Named(Named::Tab), _) => Some(Msg::FocusNext(modifiers.shift())),
                        _ if status == iced::event::Status::Captured => None,
                        (Key::Named(Named::ArrowUp), _) => Some(Msg::Move(-1)),
                        (Key::Named(Named::ArrowDown), _) => Some(Msg::Move(1)),
                        (Key::Named(Named::F5), _) => Some(Msg::Refresh),
                        (Key::Named(Named::Enter), _) => Some(Msg::Accept),
                        _ => None,
                    }
                }
                _ => None,
            }),
        ])
    }
    fn save(&mut self) {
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
            Page::All => tr("Все файлы"),
            Page::Stars => tr("Избранное"),
            Page::Folder(i) => self.label(i),
            Page::Data => tr("Данные ЧПУ"),
            Page::Machine => tr("Файлы на станке"),
            Page::History => tr("Журнал операций"),
        }
    }
    fn rebuild(&mut self) {
        let mut items = Vec::new();
        let search = self.query.trim().to_lowercase();
        let mut seen = HashSet::new();
        let mut add = |path: &Path, id, project: &str, location: &str| {
            if !seen.insert(path.to_owned()) {
                return;
            }
            let favorite = self.lib.stars.contains(path);
            if self.page == Page::Stars && !favorite {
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
            let meta = self.metadata.get(path).cloned();
            if self.filter == Filter::Changed && meta.as_ref().and_then(|m| m.changed) != Some(true)
            {
                return;
            }
            if self.filter == Filter::Missing && !meta.as_ref().is_some_and(|m| m.missing) {
                return;
            }
            items.push(Item {
                path: path.to_owned(),
                name,
                folder: id,
                project: project.into(),
                location: location.into(),
                meta,
                favorite,
            });
        };
        match self.page {
            Page::Machine => {
                if let Some(files) = &self.remote {
                    for file in files
                        .iter()
                        .filter(|e| e.name.to_lowercase().contains(&search))
                    {
                        items.push(Item {
                            name: file.name.clone(),
                            project: tr("ЧПУ").into(),
                            location: DIR.into(),
                            meta: Some(Meta {
                                bytes: file.size as u64,
                                ..Default::default()
                            }),
                            ..Default::default()
                        });
                    }
                }
            }
            Page::Data | Page::History => {}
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
        self.page = page;
        self.query.clear();
        self.filter = Filter::All;
        if let Page::Folder(id) = page {
            self.expanded.extend(self.lib.ancestors(id))
        }
        if page == Page::Machine && !matches!(self.sort, Sort::Name | Sort::Size) {
            self.sort = Sort::Name;
            self.desc = false
        }
        self.reset_rows()
    }
    fn reveal_selected(&self) -> Task<Msg> {
        let row = self.picked.unwrap_or(0) as f32 * rows::HEIGHT;
        scroll("files", (row - (self.height - 265.) / 2.).max(0.))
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
        self.error.clear();
        self.replace = false;
        self.draft.clear();
        match dialog {
            Dialog::New(0) => self.with_ladder = false,
            Dialog::Rename(id) => self.draft = self.label(id).to_owned(),
            Dialog::Settings => {
                self.model = self.lib.model;
                self.net = self.lib.net.clone();
                self.language = Language::active()
            }
            Dialog::Transfer(_) => {
                if let Some(i) = self.selected()
                    && valid_name(&i.name)
                {
                    self.draft = i.name.to_ascii_uppercase()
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
            Dialog::None if self.page != Page::Machine && self.selected().is_some() => {
                return self.modal(Dialog::Code);
            }
            Dialog::Settings => {
                if let Err(e) = config(&self.net) {
                    self.error = e;
                    return Task::none();
                }
                if self.language != Language::active() {
                    if let Err(e) = library::save_language(self.language) {
                        self.error = e.to_string();
                        return Task::none();
                    }
                    self.language.activate();
                    self.nc.relabel();
                }
                let net = self.net.clone().map(|s| s.trim().to_owned());
                self.notice = tr("Настройки сохранены").into();
                if self.lib.net != net || self.lib.model != self.model {
                    let reset = self.lib.model.profile() != self.model.profile()
                        || self.lib.net[..2] != net[..2];
                    self.lib.net = net;
                    self.lib.model = self.model;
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
            Dialog::ClearLog => self.lib.history.clear(),
            _ => return Task::none(),
        }
        self.save();
        self.modal = Dialog::None;
        self.reset_rows()
    }

    fn network(&mut self, action: Action) -> Task<Msg> {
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
        let name = self.draft.trim().to_ascii_uppercase();
        let remote = if action == Action::List {
            DIR.to_owned()
        } else {
            match wire::program_path(DIR, &name) {
                Ok(p) => p,
                Err(_) => {
                    self.error = tr("Нужно имя вида O1234.CNC с латинской буквой O").into();
                    return Task::none();
                }
            }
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
                local = item.path.clone();
                replace = self.replace;
            }
            Action::Send => return Task::none(),
            Action::Compare => {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("С чем сравнить программу на ЧПУ?"))
                    .pick_file()
                else {
                    return Task::none();
                };
                local = path;
            }
            Action::Receive => {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("Сохранить программу с ЧПУ"))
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
            Action::List => tr("Чтение каталога").to_owned(),
            Action::Send => crate::i18n::render("Отправка {name}", &[&name]),
            Action::Receive => crate::i18n::render("Загрузка {name}", &[&name]),
            Action::Compare => crate::i18n::render("Сравнение {name}", &[&name]),
            Action::Stat => crate::i18n::render("Размер {name}", &[&name]),
        };
        self.busy = Some((action, cfg.cancelled.clone(), title));
        self.cancelling = false;
        self.modal = Dialog::None;
        self.error.clear();
        self.replace = false;
        let job = Job {
            config: cfg,
            remote,
            action,
            local,
            replace,
        };
        Task::perform(
            async move {
                job.execute().map_err(|e| match e {
                    gsk::Error::Cancelled => tr("Операция отменена").into(),
                    gsk::Error::Timeout { .. } => {
                        tr("Станок не ответил вовремя. Проверьте адрес, порт и подключение к сети.")
                            .into()
                    }
                    gsk::Error::Verification(_) => {
                        tr("Содержимое файлов различается. Контрольные суммы SHA-256 не совпали.")
                            .into()
                    }
                    _ if e.is_not_found() => {
                        tr("Программа не найдена на станке. Обновите каталог или проверьте имя.")
                            .into()
                    }
                    _ => e.to_string(),
                })
            },
            Msg::Finished,
        )
    }
    fn finish(&mut self, result: Result<Outcome, String>) -> Task<Msg> {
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
                let n = list.len();
                self.remote = Some(list);
                task = self.navigate(Page::Machine);
                show = false;
                crate::i18n::render("Каталог обновлён. Файлов: {n}", &[&n])
            }
            Ok(Outcome::Saved(p, n)) => {
                let message = format!("{} · {}", p.display(), library::size(n as u64));
                task = self.open_path(p);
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
        self.lib.history.insert(
            0,
            Record {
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
        self.lib.history.truncate(150);
        self.save();
        if show {
            self.modal = Dialog::Result(ok, title, detail)
        }
        task
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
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
                    let _ = self.panels.save();
                    return iced::exit();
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
                if !matches!(self.page, Page::Machine | Page::Data | Page::History) {
                    let path = self.selected().map(|f| f.path.clone());
                    self.rebuild();
                    self.picked = path.and_then(|p| self.items.iter().position(|f| f.path == p));
                    if self.picked.is_none() {
                        if matches!(
                            self.modal,
                            Dialog::Transfer(_)
                                | Dialog::File
                                | Dialog::Code
                                | Dialog::Unlink
                                | Dialog::ChooseFolder
                        ) {
                            self.modal = Dialog::None
                        }
                        return self.pick(0);
                    }
                    if refresh {
                        return self.pick(self.picked.unwrap());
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
            Msg::Nc(e @ nc::Event::Done(_)) => return self.nc_event(e),
            Msg::Finished(res) => return self.finish(res),
            Msg::Cancel => {
                if let Some((_, flag, _)) = &self.busy {
                    flag.store(true, Ordering::Relaxed);
                    self.cancelling = true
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
            Msg::Page(page) => return self.navigate(page),
            Msg::Expand(id) => {
                if !self.expanded.remove(&id) {
                    self.expanded.insert(id);
                }
            }
            Msg::Pick(i) => return self.pick(i),
            Msg::Move(delta) if self.modal == Dialog::None && !self.items.is_empty() => {
                let i = self
                    .picked
                    .unwrap_or(0)
                    .saturating_add_signed(delta as isize)
                    .min(self.items.len() - 1);
                return Task::batch([self.pick(i), self.reveal_selected()]);
            }
            Msg::More(i) | Msg::Preview(i) => {
                let mut tasks = vec![];
                if self.picked != Some(i) {
                    tasks.push(self.pick(i))
                }
                if self.page != Page::Machine {
                    tasks.push(self.modal(if matches!(msg, Msg::More(_)) {
                        Dialog::File
                    } else {
                        Dialog::Code
                    }));
                }
                return Task::batch(tasks);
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
                if self.page == Page::Stars {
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
                return self.reset_rows();
            }
            Msg::Refresh if self.modal == Dialog::None => {
                if self.page == Page::Data {
                    return self.nc_event(nc::Event::Capture);
                }
                if self.page == Page::Machine {
                    return self.network(Action::List);
                }
                self.notice = tr("Обновление файлов").into();
                return Task::batch([self.refresh_meta(), self.pick(self.picked.unwrap_or(0))]);
            }
            Msg::Modal(d) => return self.modal(d),
            Msg::Escape if self.modal == Dialog::None => {
                if !self.query.is_empty() {
                    self.query.clear();
                    return self.reset_rows();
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
                self.draft = s;
                self.replace = false;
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
                if let Some(files) = picker.pick_files()
                    && let Some(f) = self.lib.folders.iter_mut().find(|f| f.id == id)
                {
                    for p in files {
                        if !f.files.contains(&p) {
                            f.files.push(p)
                        }
                    }
                    self.save();
                    return Task::batch([self.navigate(Page::Folder(id)), self.refresh_meta()]);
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
                if let Some(parent) = self
                    .selected()
                    .and_then(|f| f.path.parent())
                    .filter(|p| p.is_absolute())
                    && let Err(e) = std::process::Command::new("explorer.exe")
                        .arg(parent)
                        .spawn()
                {
                    return self.fail(tr("Не удалось открыть папку"), e.to_string());
                }
            }
            Msg::Run(action) => return self.network(action),
            _ => {}
        }
        Task::none()
    }
}
