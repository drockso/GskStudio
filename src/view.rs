use super::*;
#[path = "editor_view.rs"]
mod editor_view;
#[path = "mcp_view.rs"]
mod mcp_view;
#[path="changes_view.rs"]
mod changes_view;
#[path="workspace_view.rs"]
mod workspace_view;
#[path="plc_view.rs"]
mod plc_view;
#[path="servo_view.rs"]
mod servo_view;
use iced::{
    Border, Center, Color, Fill, Length, Shadow, Vector, color, font,
    widget::{
        Button, Column, Row, Text, button, center, checkbox, column, container, mouse_area, opaque,
        row, space, stack, svg, text, text_input, tooltip,
    },
};
use std::borrow::Cow;

pub const INK: Color = color!(0x192139);
pub const SUB: Color = color!(0x34425b);
const MUTED: Color = color!(0x485671);
pub const LINE_COLOR: Color = color!(0xebeef5);
const EDGE: Color = color!(0xdfe3ed);
pub const PURPLE: Color = color!(0x5746d6);
pub const VIOLET: Color = color!(0x4433b5);
pub const TINT: Color = color!(0xf0efff);
pub const SOFT: Color = color!(0xf6f7fb);
pub const AMBER: Color = color!(0x814600);
const GREEN: Color = color!(0x066456);
const RED: Color = color!(0xbd384c);
const WHITE: Color = Color::WHITE;
const NIGHT: Color = color!(0x151b31);
const NIGHT2: Color = color!(0x222b48);
const LILAC: Color = color!(0xb7b2ff);
const DIM: Color = color!(0xb3bfda);
const PALE: Color = color!(0xd2daee);
fn ui_font() -> Font {
    if Language::active() == Language::Chinese {
        Font::with_name("Studio Chinese")
    } else {
        REG
    }
}
pub const REG: Font = Font::with_name("Studio Sans");
pub const SEMI: Font = Font {
    weight: font::Weight::Semibold,
    ..REG
};
fn menu_font(selected: bool) -> Font {
    Font {
        weight: if selected { font::Weight::Semibold } else { font::Weight::Medium },
        ..ui_font()
    }
}
pub fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!(
            "{}…",
            s.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    }
}
fn txt<'a>(s: impl Into<Cow<'a, str>>, px: f32, c: Color) -> Text<'a> {
    text(s.into())
        .shaping(iced::advanced::text::Shaping::Advanced)
        .font(ui_font())
        .size(px)
        .color(c)
}
fn bold<'a>(s: impl Into<Cow<'a, str>>, px: f32, c: Color) -> Text<'a> {
    txt(s, px, c).font(menu_font(true))
}
fn border(radius: f32, stroke: Color) -> Border {
    iced::border::rounded(radius)
        .color(stroke)
        .width(if stroke.a > 0. { 1. } else { 0. })
}
fn panel(bg: Color, radius: f32, stroke: Color) -> container::Style {
    container::Style {
        background: Some(bg.into()),
        border: border(radius, stroke),
        ..Default::default()
    }
}
fn card(_: &Theme) -> container::Style {
    container::Style {
        shadow: Shadow {
            color: color!(0x192851, 0.045),
            offset: Vector::new(0., 2.),
            blur_radius: 7.,
        },
        ..panel(WHITE, 16., color!(0xe3e6ee))
    }
}
fn fill(c: Color, r: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| panel(c, r, Color::TRANSPARENT)
}
fn line<'a>(c: Color) -> El<'a> {
    container(space::horizontal())
        .height(1)
        .style(fill(c, 0.))
        .into()
}
fn icon(key: &str, px: f32, c: Color) -> El<'static> {
    svg(art::glyph(key))
        .width(px)
        .height(px)
        .style(move |_, _| svg::Style { color: Some(c) })
        .into()
}
fn badge<'a>(s: impl Into<Cow<'a, str>>, fg: Color, bg: Color) -> El<'a> {
    container(bold(s, 11.5, fg))
        .padding([4, 8])
        .style(fill(bg, 7.))
        .into()
}
fn tile(key: &str, n: f32, c: Color, bg: Color) -> El<'static> {
    container(icon(key, n * 0.55, c))
        .center(n)
        .style(fill(bg, n * 0.27))
        .into()
}
fn btn(
    bg: Color,
    hover: Color,
    stroke: Color,
    fg: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let surface = match s {
            button::Status::Hovered | button::Status::Pressed => hover,
            button::Status::Disabled => color!(0xe7eaf3),
            _ => bg,
        };
        button::Style {
            background: Some(surface.into()),
            text_color: if s == button::Status::Disabled {
                MUTED
            } else {
                fg
            },
            border: border(radius, stroke),
            ..Default::default()
        }
    }
}
fn plain(_: &Theme, s: button::Status) -> button::Style {
    btn(Color::TRANSPARENT, TINT, Color::TRANSPARENT, INK, 7.)(&Theme::Light, s)
}
fn side_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    btn(
        if active { PURPLE } else { Color::TRANSPARENT },
        if active { color!(0x6252dc) } else { NIGHT2 },
        Color::TRANSPARENT,
        WHITE,
        9.,
    )
}
fn action<'a>(title: &'a str, key: &str, primary: bool, msg: Msg) -> Button<'a, Msg> {
    let (bg, h, edge, c) = if primary {
        (PURPLE, VIOLET, Color::TRANSPARENT, WHITE)
    } else {
        (WHITE, SOFT, EDGE, INK)
    };
    let mut content = Row::new().align_y(Center).spacing(8);
    if !key.is_empty() {
        content = content.push(icon(key, 17., if primary { WHITE } else { SUB }))
    }
    content = content.push(
        text(title)
            .shaping(iced::advanced::text::Shaping::Advanced)
            .font(SEMI)
            .size(13.),
    );
    button(container(content).center_x(Length::Shrink).center_y(20))
        .padding([10, 14])
        .style(btn(bg, h, edge, c, 9.))
        .on_press(msg)
}
fn wide_action<'a>(title: &'a str, key: &str, primary: bool, msg: Msg) -> El<'a> {
    let (bg, h, edge, c) = if primary {
        (PURPLE, VIOLET, Color::TRANSPARENT, WHITE)
    } else {
        (WHITE, SOFT, EDGE, SUB)
    };
    button(
        container(
            row![icon(key, 17., c), bold(title, 13.5, c)]
                .spacing(9)
                .align_y(Center),
        )
        .center_x(Fill)
        .center_y(21),
    )
    .padding([10, 8])
    .style(btn(bg, h, edge, c, 9.))
    .on_press(msg)
    .into()
}
fn tip<'a>(inner: impl Into<El<'a>>, title: &'a str) -> El<'a> {
    tooltip(
        inner,
        container(txt(title, 12., WHITE))
            .padding([6, 9])
            .style(fill(INK, 7.)),
        tooltip::Position::FollowCursor,
    )
    .gap(12)
    .into()
}
fn small<'a>(key: &str, hint: &'a str, msg: Msg, dark: bool) -> El<'a> {
    let button = button(icon(key, 17., if dark { PALE } else { SUB }))
        .padding(7)
        .style(btn(
            Color::TRANSPARENT,
            if dark { color!(0x354060) } else { TINT },
            Color::TRANSPARENT,
            INK,
            7.,
        ))
        .on_press(msg);
    tip(button, hint)
}
fn control_border(focused: bool) -> Border {
    border(9., if focused { PURPLE } else { EDGE })
}
fn pick_style(
    _: &Theme,
    status: iced::widget::pick_list::Status,
) -> iced::widget::pick_list::Style {
    let open = matches!(status, iced::widget::pick_list::Status::Opened { .. });
    iced::widget::pick_list::Style {
        text_color: INK,
        placeholder_color: MUTED,
        handle_color: if open { VIOLET } else { SUB },
        background: WHITE.into(),
        border: control_border(open),
    }
}
fn pick_menu(_: &Theme) -> iced::widget::overlay::menu::Style {
    iced::widget::overlay::menu::Style {
        background: WHITE.into(),
        border: control_border(false),
        text_color: INK,
        selected_text_color: VIOLET,
        selected_background: TINT.into(),
        shadow: Shadow {
            color: color!(0x192851, 0.13),
            offset: Vector::new(0., 4.),
            blur_radius: 14.,
        },
    }
}
fn input_style(_: &Theme, s: text_input::Status) -> text_input::Style {
    text_input::Style {
        border: control_border(matches!(s, text_input::Status::Focused { .. })),
        background: WHITE.into(),
        icon: SUB,
        placeholder: MUTED,
        value: INK,
        selection: color!(0xd8d3ff),
    }
}
fn field<'a>(
    hint: &str,
    val: &'a str,
    f: impl Fn(String) -> Msg + 'a,
) -> text_input::TextInput<'a, Msg> {
    text_input(hint, val)
        .font(ui_font())
        .on_input(f)
        .style(input_style)
        .padding([11, 12])
        .size(14)
}
fn rail() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(5).scroller_width(5)
}
fn scroll_style(t: &Theme, s: scrollable::Status) -> scrollable::Style {
    let mut st = scrollable::default(t, s);
    for rail in [&mut st.vertical_rail, &mut st.horizontal_rail] {
        rail.background = None;
        rail.scroller.background = color!(0x939fbd, 0.48).into();
        rail.scroller.border = iced::border::rounded(4);
    }
    st
}
fn list<'a>(el: impl Into<El<'a>>) -> scrollable::Scrollable<'a, Msg> {
    scrollable(el)
        .direction(scrollable::Direction::Vertical(rail()))
        .height(Fill)
        .style(scroll_style)
}
fn pair<'a>(label: &'a str, value: impl Into<Cow<'a, str>>) -> El<'a> {
    row![
        txt(label, 13., SUB),
        space::horizontal(),
        txt(value, 13., INK).font(menu_font(false))
    ]
    .align_y(Center)
    .into()
}
fn empty<'a>(key: &str, title: &'a str, body: &'a str, cta: El<'a>) -> El<'a> {
    center(
        column![
            tile(key, 52., PURPLE, TINT),
            bold(title, 17., INK),
            txt(body, 13., SUB).align_x(Center),
            cta
        ]
        .max_width(330)
        .align_x(Center)
        .spacing(14),
    )
    .padding(24)
    .into()
}

impl Studio {
    pub fn wide(&self) -> bool {
        self.files_width() >= 545.
    }
    pub fn columns(&self, w: f32) -> (f32, f32, f32) {
        if self.page == Page::Machine {
            return (w * 0.65, w * 0.65, w - 8.);
        }
        let date = w - 140.;
        let size = date - 87.;
        (
            if self.wide() {
                (size * 0.60).max(152.)
            } else {
                size
            },
            size,
            date,
        )
    }
    fn sidebar(&self) -> El<'_> {
        let logo = row![
            svg(art::brand()).width(34).height(36),
            bold("GSK Studio", if self.sidebar_width()<230.{18.}else{21.}, WHITE)
        ]
        .spacing(11)
        .align_y(Center);
        let mut nav = Column::new().spacing(4);
        use Route::*;
        let files = matches!(self.page,Page::All|Page::Stars|Page::Folder(_)|Page::Machine);
        for (key,label,on,msg) in [
            ("library",tr("Файлы"),files,Msg::Workspace(Files)),
            ("code",tr("Редактор"),false,Msg::Ed(editor::Event::Show)),
            ("pulse",tr("Мониторинг"),matches!(self.page,Page::Status|Page::Panel),Msg::Workspace(Monitor(dashboard::Section::Overview))),
            ("settings",tr("Наладка"),matches!(self.page,Page::Changes|Page::Macros|Page::Plc|Page::Servo|Page::Data),Msg::Workspace(Setup(gskrm::data::Kind::SetParamValue,None))),
            ("history",tr("Журнал"),self.page==Page::History,Msg::Page(Page::History))
        ] {
            let c=if on {WHITE}else{PALE};
            nav=nav.push(button(row![icon(key,19.,c),txt(label,14.,c).font(menu_font(on))]
                .spacing(12).align_y(Center).width(Fill))
                .padding([if self.height<740.{4}else if self.height<810.{6}else{8},11])
                .style(side_btn(on)).on_press(msg));
        }
        let section = row![
            bold(tr("ПРОЕКТЫ"), 11., DIM),
            space::horizontal(),
            small(
                "plus",
                tr("Создать или импортировать проект"),
                Msg::Modal(Dialog::Add),
                true
            )
        ]
        .align_y(Center);
        let mut roots = Column::new().spacing(3);
        let mut ids: Vec<_> = self
            .lib
            .folders
            .iter()
            .filter(|f| f.parent == 0)
            .map(|f| f.id)
            .collect();
        ids.reverse();
        while let Some(id) = ids.pop() {
            let Some(folder) = self.lib.folder(id) else {
                continue;
            };
            let depth = self.lib.ancestors(id).len().saturating_sub(1);
            let children: Vec<_> = self
                .lib
                .folders
                .iter()
                .filter(|f| f.parent == id)
                .map(|f| f.id)
                .collect();
            let open = self.expanded.contains(&id);
            let on = self.page == Page::Folder(id);
            let c = if on {
                WHITE
            } else if depth == 0 {
                PALE
            } else {
                DIM
            };
            let arrow: El = if !children.is_empty() {
                button(icon(if open { "down" } else { "right" }, 14., DIM))
                    .padding([8, 3])
                    .style(side_btn(false))
                    .on_press(Msg::Expand(id))
                    .into()
            } else {
                space::horizontal().width(20).into()
            };
            if open {
                ids.extend(children.into_iter().rev())
            }
            let pad = depth.min(4) * 12;
            let n = ((self.sidebar_width() - if depth == 0 { 120. } else { 90. }) / 7.8) as usize;
            let entry =
                row![
                    icon(
                        if depth == 0 {
                            "box"
                        } else if folder.is_ladder() {
                            "ladder"
                        } else {
                            "folder"
                        },
                        if depth == 0 { 18. } else { 15. },
                        if depth == 0 { LILAC } else { c }
                    ),
                    txt(short(self.label(id), n.saturating_sub(pad / 8)), 13., c)
                        .font(menu_font(depth == 0))
                ]
                .spacing(9)
                .align_y(Center);
            let options = Msg::Modal(Dialog::Folder(id));
            let select = button(container(entry).center_y(22).width(Fill))
                .style(side_btn(false))
                .padding([6, 3])
                .on_press(Msg::Page(Page::Folder(id)));
            let mut item = row![
                space::horizontal().width(pad as f32),
                arrow,
                mouse_area(select).on_right_press(options.clone())
            ]
            .align_y(Center);
            if depth == 0 {
                item = item.push(small("more", tr("Управление проектом"), options, true))
            }
            roots = roots.push(container(item).padding([0, 5]).style(fill(
                if on {
                    color!(0x30355c)
                } else {
                    Color::TRANSPARENT
                },
                8.,
            )));
        }
        if self.lib.folders.is_empty() {
            roots = roots.push(
                button(
                    row![
                        icon("plus", 15., LILAC),
                        txt(tr("Добавить проект"), 13., PALE)
                    ]
                    .spacing(8),
                )
                .style(side_btn(false))
                .on_press(Msg::Modal(Dialog::Add)),
            );
        }
        let settings = row![
            button(
                row![
                    icon("settings", 18., PALE),
                    txt(tr("Настройки"), 13.5, PALE).font(menu_font(false))
                ]
                .spacing(11)
                .align_y(Center)
            )
            .style(side_btn(false))
            .padding(9)
            .on_press(Msg::Modal(Dialog::Settings)),
            space::horizontal(),
            small(
                "kbd",
                tr("Горячие клавиши и справка"),
                Msg::Modal(Dialog::Help),
                true
            )
        ]
        .align_y(Center);
        container(
            column![
                container(logo).padding([14, 12]),
                list(nav.width(Fill)).height(self.panels.navigation_height(self.height)),
                self.divider(panels::Side::Navigation),
                container(section).padding([0, 9]),
                list(roots.width(Fill)),
                button(row![icon("mcp",17.,PALE),txt(tr("MCP Сервер"),13.,PALE),space::horizontal(),
                    container(space::horizontal()).width(8).height(8).style(fill(if self.mcp.active(){color!(0x59e8b6)}else{DIM},4.))]
                    .spacing(10).align_y(Center).width(Fill)).padding(9).style(side_btn(self.page==Page::Mcp))
                    .on_press(Msg::Page(Page::Mcp)),
                settings
            ]
            .spacing(if self.height<740.{4}else if self.height<810.{6}else{8}),
        )
        .height(Fill)
        .width(self.sidebar_width())
        .padding([15, 14])
        .style(fill(NIGHT, 0.))
        .into()
    }
    fn top(&self) -> El<'_> {
        let mut title = row![bold(
            short(self.title(), if self.width < 1200. && self.page!=Page::Changes { 17 } else { 29 }),
            25.,
            INK
        )]
        .spacing(12)
        .align_y(Center);
        let count = if self.page == Page::Data {
            self.nc.history.len()
        } else if self.page == Page::History {
            self.lib.history.len()
        } else {
            self.items.len()
        };
        if self.favorites_active() && self.workspace.matching_files > 0 {
            let shown = crate::i18n::render("{shown} из {total}", &[&count, &self.workspace.matching_files]);
            title = title.push(badge(shown, VIOLET, color!(0xe9e6ff)));
        } else if !matches!(self.page,Page::Macros|Page::Plc|Page::Servo|Page::Status|Page::Panel|Page::Mcp|Page::Changes|Page::History) {
            title = title.push(badge(count.to_string(), VIOLET, color!(0xe9e6ff)));
        }
        if let Page::Folder(i) = self.page {
            if self.lib.folder(i).is_some_and(|f| f.parent == 0) {
                title = title.push(action(
                    tr("Проект"),
                    "more",
                    false,
                    Msg::Modal(Dialog::Folder(i)),
                ))
            } else {
                title = title.push(small(
                    "more",
                    tr("Действия с папкой"),
                    Msg::Modal(Dialog::Folder(i)),
                    false,
                ))
            }
        }
        title = title.push(space::horizontal());
        match self.page {
            Page::Mcp => {},
            Page::Panel => {
                title=title.push(action(tr("Как включить GSKRM"),"info", self.cnc_panel.guide,Msg::Panel(cnc_panel::Event::Guide)))
                    .push(small("settings",tr("Настройки"),Msg::Modal(Dialog::Settings),false));
            }
            Page::Status => {
                title = title
                    .push(action(
                        tr("Как включить GSKRM"),
                        "info",
                        self.dashboard.guide,
                        Msg::Dashboard(dashboard::Event::Guide),
                    ))
                    .push(small("settings", tr("Настройки"), Msg::Modal(Dialog::Settings), false));
            }
            Page::Macros | Page::Plc | Page::Servo | Page::Changes => {title = title.push(small("settings",tr("Настройки"),Msg::Modal(Dialog::Settings),false));}
            Page::Data => {
                title = title
                    .push(small(
                        "open",
                        tr("Открыть файл"),
                        Msg::Nc(nc::Event::Open),
                        false,
                    ))
                    .push(small(
                        "folder",
                        tr("Папка снимков"),
                        Msg::Nc(nc::Event::Folder),
                        false,
                    ))
                    .push(action(
                        tr("Снять копию"),
                        "download",
                        true,
                        Msg::Nc(nc::Event::Capture),
                    ))
            }
            Page::History if (count>0 || workspace::has_background_records()) && self.workspace.log_kind==0 => {
                title = title.push(action(
                    tr("Очистить журнал"),
                    "x",
                    false,
                    Msg::Modal(Dialog::ClearLog),
                ))
            }
            Page::History => {}
            Page::Machine => {
                title = title
                    .push(action(tr("Отправить"), "upload", false, Msg::Upload))
                    .push(action(
                        tr("Настроить"),
                        "settings",
                        false,
                        Msg::Modal(Dialog::Settings),
                    ))
                    .push(action(
                        tr("Обновить каталог"),
                        "refresh",
                        true,
                        Msg::Refresh,
                    ))
            }
            _ => {
                title = title.push(action(tr("Открыть файл"), "open", false, Msg::Open));
                let add = if let Page::Folder(id) = self.page {
                    action(tr("Добавить файлы"), "plus", true, Msg::AddFiles(id))
                } else {
                    action(tr("Добавить"), "plus", true, Msg::Modal(Dialog::Add))
                };
                title = title.push(add);
            }
        }
        container(title.width(Fill)).center_y(46).into()
    }
    fn searchbar(&self) -> El<'_> {
        let search = text_input(
            if self.page == Page::Machine {
                tr("Поиск на станке")
            } else {
                tr("Поиск по файлам и проектам")
            },
            &self.query,
        )
        .font(ui_font())
        .id("search")
        .on_input(Msg::Query)
        .size(13.)
        .padding([8, 0])
        .style(|t, s| text_input::Style {
            border: Border::default(),
            background: Color::TRANSPARENT.into(),
            ..input_style(t, s)
        });
        let mut sr = row![icon("search", 17., MUTED), search]
            .align_y(Center)
            .spacing(9);
        if self.query.is_empty() && self.files_width() > 500. {
            sr = sr.push(
                container(txt("Ctrl K", 11., MUTED))
                    .padding([3, 6])
                    .style(|_| panel(WHITE, 5., EDGE)),
            )
        } else if !self.query.is_empty() {
            sr = sr.push(small("x", tr("Очистить"), Msg::Query(String::new()), false))
        }
        let mut tools = row![
            container(sr)
                .center_y(39)
                .padding([0, 11])
                .width(Fill)
                .style(|_| panel(SOFT, 9., LINE_COLOR))
        ]
        .align_y(Center)
        .spacing(8);
        if self.page != Page::Machine {
            tools = tools.push(tip(
                button(icon(
                    "filter",
                    18.,
                    if self.filter != Filter::All {
                        PURPLE
                    } else {
                        SUB
                    },
                ))
                .style(btn(
                    if self.filter != Filter::All {
                        TINT
                    } else {
                        WHITE
                    },
                    SOFT,
                    EDGE,
                    INK,
                    9.,
                ))
                .padding(10)
                .on_press(Msg::Modal(Dialog::Filters)),
                tr("Фильтры"),
            ));
            tools = tools.push(tip(
                button(icon("refresh", 17., SUB))
                    .style(btn(WHITE, SOFT, EDGE, INK, 9.))
                    .padding(11)
                    .on_press(Msg::Refresh),
                tr("Обновить данные с диска  ·  F5"),
            ))
        }
        container(tools).padding(16).into()
    }

    fn files(&self) -> El<'_> {
        let remote = self.page == Page::Machine;
        let mut content = Column::new();
        if remote {
            let mut folders = Column::new().padding([8, 10]).spacing(3);
            for dir in MachineDir::ALL {
                let active = dir == self.machine_dir;
                let fg = if active { VIOLET } else { INK };
                let (count, tone) = match self.remote.as_ref().and_then(|c| c.get(&dir)) {
                    Some(Ok(files)) => (files.len().to_string(), fg),
                    Some(Err(_)) => ("!".into(), RED),
                    None => ("—".into(), MUTED),
                };
                let mut row = row![
                    icon(
                        if dir == MachineDir::Ladder {
                            "ladder"
                        } else {
                            "folder"
                        },
                        17.,
                        fg
                    ),
                    bold(dir.title(), 13., fg),
                    space::horizontal()
                ]
                .align_y(Center)
                .spacing(10);
                if self.files_width() > 480. {
                    row = row.push(txt(dir.path(), 12., SUB).font(rows::MONO))
                }
                row = row.push(bold(count, 13., tone)).push(icon(
                    if active { "down" } else { "right" },
                    14.,
                    fg,
                ));
                folders = folders.push(
                    button(row)
                        .width(Fill)
                        .padding([8, 12])
                        .style(btn(
                            if active { TINT } else { WHITE },
                            TINT,
                            Color::TRANSPARENT,
                            fg,
                            8.,
                        ))
                        .on_press(Msg::MachineDir(dir)),
                );
            }
            content = content.push(folders).push(line(LINE_COLOR))
        }
        content = content.push(self.searchbar());
        if self.filter != Filter::All {
            let tag = match self.filter {
                Filter::Cnc => tr("Только CNC"),
                Filter::Changed => tr("Изменены после отправки"),
                _ => tr("Нет на диске"),
            };
            content = content.push(
                container(
                    button(
                        row![txt(tag, 12., PURPLE), icon("x", 14., PURPLE)]
                            .align_y(Center)
                            .spacing(6),
                    )
                    .style(btn(TINT, LINE_COLOR, Color::TRANSPARENT, PURPLE, 7.))
                    .on_press(Msg::Filter(Filter::All)),
                )
                .padding([4, 16]),
            )
        }
        let (a, b, c) = self.columns(self.files_width());
        let header = |sort: Sort, label: &'static str, w: f32| {
            let active = self.sort == sort;
            let mut inside = row![bold(label, 12., if active { VIOLET } else { SUB })]
                .spacing(5)
                .align_y(Center);
            if active {
                inside = inside.push(icon(if self.desc { "desc" } else { "asc" }, 13., PURPLE))
            }
            button(container(inside).width(Fill).center_y(32))
                .padding(0)
                .width(w.max(40.))
                .style(plain)
                .on_press(Msg::Sort(sort))
        };
        let mut head = row![
            space::horizontal().width(17),
            header(Sort::Name, tr("Имя файла"), a - 17.)
        ];
        if self.wide() && !remote {
            head = head.push(header(Sort::Project, tr("Проект"), b - a))
        }
        head = head.push(header(Sort::Size, tr("Размер"), c - b));
        if !remote {
            head = head.push(header(Sort::Date, tr("Изменён"), 102.))
        }
        content = content
            .push(
                container(head)
                    .width(Fill)
                    .center_y(39)
                    .style(fill(color!(0xf8f9fc), 0.)),
            )
            .push(line(LINE_COLOR));
        let body = if !self.items.is_empty() {
            list(Element::new(rows::Files(self)))
                .id("files")
                .width(Fill)
                .into()
        } else if self.favorites_active() && self.workspace.matching_files > 0 {
            empty(
                "fav",
                tr("Нет избранных файлов"),
                tr("Здесь есть файлы, но ни один из них не отмечен звездой."),
                action(tr("Снять фильтр «Избранное»"), "x", true, Msg::Workspace(Route::Favorites)).into(),
            )
        } else if !self.query.is_empty() || self.filter != Filter::All {
            empty(
                "search",
                tr("Нет совпадений"),
                tr("Измените запрос или сбросьте фильтры."),
                action(tr("Сбросить"), "refresh", false, Msg::Workspace(Route::ResetFiles)).into(),
            )
        } else if remote {
            let (title, details) = match self.remote.as_ref().and_then(|c| c.get(&self.machine_dir))
            {
                None => (
                    tr("Прочитать каталоги ЧПУ?"),
                    tr("Будут загружены списки файлов из трёх каталогов."),
                ),
                Some(Err(e)) => (tr("Не удалось обновить каталог"), e.as_str()),
                Some(Ok(_)) => (tr("Каталог пуст"), self.machine_dir.path()),
            };
            empty(
                "folder",
                title,
                details,
                action(tr("Получить список"), "download", true, Msg::Refresh).into(),
            )
        } else if self.page == Page::Stars {
            empty(
                "star",
                tr("Здесь будет избранное"),
                tr("Нажмите звезду рядом с файлом, чтобы быстро вернуться к нему."),
                action(tr("Все файлы"), "library", false, Msg::Workspace(Route::ResetFiles)).into(),
            )
        } else if let Page::Folder(id) = self.page
            && self.lib.folder(id).is_some_and(|f| f.is_ladder())
        {
            empty(
                "ladder",
                tr("Раздел Ladder"),
                tr(
                    "Добавьте файлы лестничных схем с компьютера. В Studio сохраняются только ссылки.",
                ),
                action(tr("Добавить файлы Ladder"), "plus", true, Msg::AddFiles(id)).into(),
            )
        } else if let Page::Folder(id) = self.page {
            empty(
                "folder",
                tr("В папке пока нет файлов"),
                tr("Добавьте ссылки на файлы с компьютера. Оригиналы останутся на месте."),
                action(tr("Добавить файлы"), "plus", true, Msg::AddFiles(id)).into(),
            )
        } else {
            empty(
                "folder",
                tr("Добавьте первую программу"),
                tr("Перетащите файл CNC или проект NCP в окно приложения."),
                action(tr("Выбрать файл"), "open", true, Msg::Open).into(),
            )
        };
        let bytes = self
            .items
            .iter()
            .filter_map(|f| f.meta.as_ref())
            .map(|m| m.bytes)
            .sum();
        let bottom = if remote {
            if self.failed {
                tr("Не удалось обновить каталог").into()
            } else if let Some(t) = &self.last_read {
                crate::i18n::render("Снимок каталога  ·  {t}", &[&t])
            } else {
                tr("Каталог не загружен").into()
            }
        } else {
            crate::i18n::render("Общий размер  ·  {}", &[&library::size(bytes)])
        };
        let footer = row![
            txt(bottom, 12., MUTED),
            space::horizontal(),
            txt(
                if remote {
                    self.machine_dir.path()
                } else {
                    "Ctrl / Shift  ·  Ctrl + Space"
                },
                12.,
                MUTED
            )
        ]
        .align_y(Center);
        container(
            content
                .push(body)
                .push(line(LINE_COLOR))
                .push(container(footer).padding([13, 18])),
        )
        .width(Fill)
        .height(Fill)
        .style(card)
        .into()
    }
    fn code(&self, large: bool) -> El<'_> {
        let mut bar = row![
            icon("code", 17., LILAC),
            bold(tr("G-код"), 12.5, PALE),
            space::horizontal()
        ]
        .spacing(7)
        .align_y(Center);
        let body: El = match &self.preview {
            Some(p) if p.error.is_some() => {
                center(txt(p.error.as_deref().unwrap_or_default(), 13., PALE))
                    .padding(20)
                    .into()
            }
            Some(p) if p.lines.is_empty() => center(txt(tr("Файл пуст"), 13., DIM)).into(),
            Some(p) => {
                bar = bar.push(small(
                    "copy",
                    tr("Копировать показанный код"),
                    Msg::CopyCode,
                    true,
                ));
                scrollable(Element::new(rows::Code(p)))
                    .id(if large { "expanded" } else { "code" })
                    .direction(scrollable::Direction::Both {
                        vertical: rail(),
                        horizontal: rail(),
                    })
                    .height(Fill)
                    .width(Fill)
                    .style(scroll_style)
                    .into()
            }
            None => center(txt(tr("Чтение файла…"), 13., DIM)).into(),
        };
        bar = bar.push(tip(
            button(bold(tr("Изменить"), 12., WHITE))
                .padding([6, 10])
                .style(side_btn(true))
                .on_press(Msg::Ed(editor::Event::Selected)),
            tr("Редактор G-кода"),
        ));
        if !large {
            bar = bar.push(small(
                "expand",
                tr("Развернуть  ·  Enter"),
                Msg::Modal(Dialog::Code),
                true,
            ))
        }
        let mut area = column![
            container(bar).padding([6, 12]),
            line(color!(0x343e59)),
            body
        ];
        if let Some(p) = &self.preview
            && p.error.is_none()
        {
            let lines = if p.truncated {
                tr("Первые 256 КБ").into()
            } else {
                crate::i18n::render("Строк: {}", &[&p.lines.len()])
            };
            area = area.push(line(color!(0x343e59))).push(
                container(row![
                    txt(lines, 11., DIM),
                    space::horizontal(),
                    txt(p.encoding, 11., DIM)
                ])
                .padding([9, 15]),
            );
        }
        container(area)
            .width(Fill)
            .height(Fill)
            .style(fill(color!(0x192139), 12.))
            .clip(true)
            .into()
    }
    fn inspector(&self) -> El<'_> {
        if self.selection.paths.len() > 1 {
            let n = self.selection.paths.len();
            let files = self
                .items
                .iter()
                .filter(|f| self.selection.paths.contains(&f.path));
            let bytes = files
                .clone()
                .filter_map(|f| f.meta.as_ref())
                .map(|m| m.bytes)
                .sum();
            let mut rows = Column::new().spacing(10);
            for f in files.take(50) {
                rows = rows.push(
                    row![icon("file", 16., PURPLE), txt(short(&f.name, 31), 13., INK)]
                        .spacing(9)
                        .align_y(Center),
                )
            }
            if n > 50 {
                rows = rows.push(txt(format!("+ {}", n - 50), 13., SUB))
            }
            return container(
                column![
                    row![
                        tile("check", 38., PURPLE, TINT),
                        bold(format!("{} · {n}", tr("Выбрано")), 16., INK),
                        space::horizontal(),
                        small("x", tr("Снять выделение"), Msg::Escape, false)
                    ]
                    .align_y(Center)
                    .spacing(10),
                    txt(library::size(bytes), 13., SUB),
                    line(LINE_COLOR),
                    list(rows),
                    pair(tr("Станок"), self.lib.net[0].as_str()),
                    if self.page==Page::Machine {
                        wide_action(tr("Удалить со станка"),"trash",false,Msg::AskDelete(None))
                    } else { wide_action(tr("Отправить на станок"), "send", true, Msg::SendSelected) },
                    txt(if self.page==Page::Machine {"Del"} else {"Ctrl + Space"}, 12., SUB).align_x(Center).width(Fill)
                ]
                .spacing(14),
            )
            .height(Fill)
            .width(self.inspector_width())
            .padding(18)
            .style(card)
            .into();
        }
        let remote = self.page == Page::Machine;
        let mut body = Column::new().spacing(if self.height < 740. { 10 } else { 16 });
        if let Some(f) = self.selected() {
            let header = row![
                tile(if remote { "machine" } else { "file" }, 44., PURPLE, TINT),
                column![
                    bold(
                        short(&f.name, ((self.inspector_width() - 125.) / 10.) as usize),
                        17.,
                        INK
                    ),
                    txt(
                        short(&f.location, ((self.inspector_width() - 118.) / 7.) as usize),
                        12.,
                        SUB
                    )
                ]
                .spacing(4)
                .width(Fill),
                if remote {
                    small("refresh", tr("Обновить список"), Msg::Refresh, false)
                } else {
                    small(
                        "more",
                        tr("Действия с файлом"),
                        Msg::Modal(Dialog::File(iced::Point::new(self.width-308.,140.))),
                        false,
                    )
                }
            ]
            .align_y(Center)
            .spacing(11);
            body = body.push(header);
            if !remote {
                let path = std::path::absolute(&f.path).unwrap_or_else(|_| f.path.clone());
                let label = txt(path.display().to_string(), 13., INK)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph);
                let location = row![
                    container(scrollable(label).style(scroll_style)).max_height(76).width(Fill),
                    small("folder", tr("Показать в проводнике"), Msg::Reveal, false)
                ].spacing(6).align_y(Center);
                body = body.push(self.code(false)).push(
                    container(location).width(Fill).padding([6, 10]).style(fill(SOFT, 9.))
                );
            } else {
                body = body
                    .push(line(LINE_COLOR))
                    .push(pair(tr("Адрес ЧПУ"), self.lib.net[0].as_str()))
                    .push(pair(tr("Порт"), self.lib.net[1].as_str()));
            }
            if let Some(m) = &f.meta {
                let mut info = column![pair(
                    tr("Размер"),
                    if m.missing {
                        tr("Нет на диске").into()
                    } else {
                        library::size(m.bytes)
                    }
                )]
                .spacing(10);
                if !m.date.is_empty() {
                    info = info.push(pair(tr("Изменён"), &*m.date))
                }
                if let Some(p) = self.preview.as_ref().and_then(|p| p.program.as_deref()) {
                    info = info.push(pair(tr("Номер в коде"), p))
                }
                if m.changed == Some(true) {
                    info = info.push(badge(tr("Изменён после отправки"), AMBER, color!(0xffefd2)));
                } else if !remote && self.sent.contains_key(&f.path) && m.changed.is_none() {
                    info = info.push(badge(
                        tr("Не удалось проверить файл"),
                        AMBER,
                        color!(0xffefd2),
                    ));
                }
                body = body.push(info)
            }
            if remote {
                body = body
                    .push(action(
                        tr("Запросить размер"),
                        "info",
                        false,
                        Msg::Modal(Dialog::Transfer(Action::Stat)),
                    ))
                    .push(space::vertical())
            }
            body = body.push(line(LINE_COLOR));
            if f.meta.as_ref().is_some_and(|m| m.missing) {
                body = body
                    .push(txt(
                        tr("Проверьте путь к исходному файлу и обновите список."),
                        13.,
                        AMBER,
                    ))
                    .push(wide_action(
                        tr("Открыть другой файл"),
                        "open",
                        false,
                        Msg::Open,
                    ))
            } else {
                let (title, key, op) = if remote {
                    (tr("Скачать на ПК"), "download", Action::Receive)
                } else {
                    (tr("Отправить на станок"), "send", Action::Send)
                };
                body = body.push(
                    column![
                        wide_action(title, key, true, Msg::Modal(Dialog::Transfer(op))),
                        wide_action(
                            if remote {
                                tr("Сравнить с файлом на ПК")
                            } else {
                                tr("Сравнить со станком")
                            },
                            "compare",
                            false,
                            Msg::Modal(Dialog::Transfer(Action::Compare))
                        )
                    ]
                    .spacing(9),
                );
                if remote {
                    body=body.push(wide_action(tr("Удалить со станка"),"trash",false,Msg::AskDelete(None)));
                }
            }
        } else if remote {
            body = body
                .push(bold(tr("Подключение"), 17., INK))
                .push(line(LINE_COLOR))
                .push(pair(tr("Контроллер"), self.lib.model.to_string()))
                .push(pair(tr("Адрес ЧПУ"), self.lib.net[0].as_str()))
                .push(pair(tr("Порт UDP"), self.lib.net[1].as_str()))
                .push(pair(tr("Каталог"), self.machine_dir.path()))
                .push(space::vertical());
            if self.machine_dir == MachineDir::Programs {
                body = body
                    .push(txt(
                        tr("Знаете номер программы? Её можно скачать без загрузки всего каталога."),
                        13.,
                        SUB,
                    ))
                    .push(wide_action(
                        tr("Скачать по имени"),
                        "download",
                        false,
                        Msg::Modal(Dialog::Transfer(Action::Receive)),
                    ))
            } else {
                body = body.push(wide_action(
                    tr("Отправить на станок"),
                    "upload",
                    false,
                    Msg::Upload,
                ))
            }
        } else {
            body = body.push(center(
                column![
                    tile("code", 48., PURPLE, TINT),
                    bold(tr("Просмотр файла"), 16., INK),
                    txt(tr("Выберите программу в списке"), 13., SUB)
                ]
                .spacing(10)
                .align_x(Center),
            ))
        }
        container(body.width(Fill))
            .height(Fill)
            .width(self.inspector_width())
            .padding(if self.height < 740. { 15 } else { 19 })
            .style(card)
            .into()
    }
    fn library_view(&self) -> El<'_> {
        let work: El = if self.page == Page::Data {
            self.nc_view()
        } else if self.page == Page::Mcp {
            self.mcp_view()
        } else if self.page == Page::Panel {
            self.cnc_panel_view()
        } else if self.page == Page::Status {
            self.status_view()
        } else if self.page == Page::Changes {
            self.changes_view()
        } else if self.page == Page::Plc {
            self.plc_view()
        } else if self.page == Page::Servo {
            self.servo_view()
        } else if self.page == Page::Macros {
            self.macro_view()
        } else if self.page == Page::History {
            self.journal()
        } else {
            row![
                self.files(),
                self.divider(panels::Side::Preview),
                self.inspector()
            ]
            .height(Fill)
            .into()
        };
        let mut content = column![self.top(), self.workspace_tabs(), work]
            .spacing(10)
            .padding(iced::Padding {
                top: 24.,
                right: 24.,
                bottom: 24.,
                left: 24. - panels::GUTTER,
            })
            .width(Fill)
            .height(Fill);
        if !self.notice.is_empty() && self.modal == Dialog::None && self.busy.is_none() {
            content = content.push(
                row![
                    icon("info", 16., SUB),
                    txt(self.notice.as_str(), 13., SUB),
                    space::horizontal(),
                    small("x", tr("Скрыть"), Msg::Back, false)
                ]
                .align_y(Center)
                .spacing(8),
            );
        }
        container(row![
            self.sidebar(),
            self.divider(panels::Side::Projects),
            content
        ])
        .style(fill(color!(0xf5f6fb), 0.))
        .into()
    }
    pub fn view(&self) -> El<'_> {
        let base = if self.editor.active {
            self.editor_view()
        } else {
            self.library_view()
        };
        if self.modal == Dialog::None && self.busy.is_none() {
            // Keep the content at the same tree position when the busy
            // overlay is added or removed. Scroll and focus live in this tree.
            return stack![base].into();
        }
        if let Dialog::ProgramMenu(p) | Dialog::File(p) = self.modal
            && self.busy.is_none()
        {
            // MouseArea must receive the press before the opaque layer can consume it.
            let close = opaque(mouse_area(space::horizontal().height(Fill))
                .on_press(Msg::DismissMenu)
                .on_right_press(Msg::DismissMenu));
            return stack![base,close,self.file_menu(p)].into()
        }
        let bg = mouse_area(
            container(space::horizontal().height(Fill)).style(fill(color!(0x101933, 0.44), 0.)),
        )
        .on_press(Msg::Back);
        stack![base, bg, center(opaque(self.dialog())).padding(25)].into()
    }

    fn file_menu(&self, point: iced::Point) -> El<'_> {
        let remote=matches!(self.modal, Dialog::ProgramMenu(_));
        let count=self.selection.paths.len();
        let multi=count>1;
        let heading=if multi && !remote {
            format!("{} · {count}",tr("Выбрано"))
        } else {
            self.selected().map_or_else(String::new,|f|short(&f.name,30))
        };
        let entry=|label:String,key:&str,msg:Msg,fg:Color|{
            button(row![icon(key,17.,fg),bold(label,13.,fg)].spacing(10).align_y(Center))
                .width(Fill).padding([10,12]).style(btn(WHITE,SOFT,Color::TRANSPARENT,fg,7.)).on_press(msg)
        };
        let mut menu=column![
            container(bold(heading,13.,PURPLE)).padding([7,12]),
            line(LINE_COLOR)
        ].spacing(3);
        if remote {
            let delete=if multi {format!("{} ({count})",tr("Удалить со станка"))}else{tr("Удалить со станка").to_owned()};
            menu=menu.push(entry(tr("Открыть в редакторе").into(),"code",Msg::ProgramOpen,INK))
                .push(entry(tr("Выбрать УП").into(),"check",Msg::ProgramSelect,INK))
                .push(line(LINE_COLOR))
                .push(entry(delete,"trash",Msg::ProgramDelete,RED));
        } else {
            if !multi {
                menu=menu.push(entry(tr("Открыть в редакторе").into(),"code",Msg::Ed(editor::Event::Selected),INK));
            }
            menu=menu.push(entry(tr("Отправить на станок").into(),"send",Msg::SendSelected,INK));
            if !multi {
                menu=menu.push(entry(tr("Развернуть код").into(),"expand",Msg::Modal(Dialog::Code),INK))
                    .push(line(LINE_COLOR))
                    .push(entry(tr("Показать в проводнике").into(),"open",Msg::Reveal,INK))
                    .push(entry(tr("Копировать путь").into(),"copy",Msg::Copy,INK))
                    .push(entry(tr("Добавить в папку").into(),"plus",Msg::Modal(Dialog::ChooseFolder),INK))
                    .push(line(LINE_COLOR))
                    .push(entry(tr("Убрать из библиотеки").into(),"x",Msg::Modal(Dialog::Unlink),RED));
            }
        }
        let menu=container(menu).width(278).padding(7).style(card);
        let height=if remote {192.}else if multi {108.}else{358.};
        let left=point.x.min(self.width-290.).max(4.);
        let top=point.y.min(self.height-height).max(4.);
        container(opaque(menu)).padding(iced::Padding{top,left,right:0.,bottom:0.}).into()
    }

    fn switch_program_option(&self) -> El<'_> {
        checkbox(!self.skip_reload)
            .label(tr("Временно выбрать O8999.CNC (STOP). Создать, если нет."))
            .size(17).text_size(13).on_toggle(Msg::SkipReload).into()
    }
    fn dialog(&self) -> El<'_> {
        let row_action = |key: &str, title: &'static str, sub: &'static str, msg: Msg| -> El<'_> {
            button(
                row![
                    tile(key, 36., PURPLE, TINT),
                    column![bold(title, 14., INK), txt(sub, 12., SUB)]
                        .spacing(4)
                        .width(Fill),
                    icon("right", 16., MUTED)
                ]
                .align_y(Center)
                .spacing(13),
            )
            .padding([10, 8])
            .width(Fill)
            .style(plain)
            .on_press(msg)
            .into()
        };
        let input = |hint: &str| field(hint, &self.draft, Msg::Input).id("draft");
        let mut section = Column::new().spacing(14);
        let mut controls = Row::new()
            .align_y(Center)
            .spacing(9)
            .push(space::horizontal());
        let mut submit = None;
        let mut submit_icon = "";
        let mut dismiss = tr("Отмена");
        let mut danger = false;
        let heading: String;
        if let Some((action, _, title)) = &self.busy {
            heading = if self.cancelling {
                tr("Отмена операции…").to_owned()
            } else {
                format!("{title}…")
            };
            section = section
                .push(pair(
                    tr("Контроллер"),
                    format!("{}:{}", self.lib.net[0], self.lib.net[1]),
                ))
                .push(line(LINE_COLOR));
            if let Some(p) = self.progress {
                let fraction = p.fraction();
                let color = if p.phase == Phase::Verify {
                    GREEN
                } else {
                    PURPLE
                };
                let bar = iced::widget::progress_bar(0.0..=1., fraction)
                    .girth(12)
                    .style(move |_| iced::widget::progress_bar::Style {
                        background: LINE_COLOR.into(),
                        bar: color.into(),
                        border: iced::border::rounded(6.),
                    });
                let mut progress = column![
                    row![
                        bold(p.label(), 14., INK),
                        space::horizontal(),
                        bold(format!("{}%", (fraction * 100.).floor() as u32), 15., color)
                    ]
                    .align_y(Center),
                    bar
                ]
                .spacing(10);
                if p.total > 0 {
                    let amount =
                        |n, total| format!("{} / {}", library::size(n), library::size(total));
                    progress = progress.push(pair(
                        tr("Всего передано"),
                        amount(p.completed + p.done, p.total),
                    ));
                    if p.total > p.size {
                        progress = progress.push(pair(tr("Текущий этап"), amount(p.done, p.size)))
                    }
                }
                section = section.push(progress)
            }
            section=section.push(txt(match action{
                _ if self.changes.writing => tr("При отмене уже отправленная команда останется в силе."),
                _ if self.changes.working => tr("Проверка данных на ЧПУ через GSKRM"),
                Action::Send=>tr("Передача с обратным чтением и проверкой SHA-256. При отмене на ЧПУ может остаться неполный файл."),
                Action::Delete=>tr("Удалить со станка"),
                Action::Receive=>tr("Локальный файл будет сохранён после окончания передачи."),
                Action::Compare=>tr("Читаем файл с ЧПУ и сравниваем контрольные суммы."),
                _=>tr("Ожидаем ответ контроллера по UDP.")
            },14.,SUB));
            if !self.cancelling {
                controls = controls
                    .push(txt("Enter / Space", 11., SUB))
                    .push(action_button(
                        tr("Отменить операцию"),
                        "",
                        Msg::Cancel,
                        true,
                    ))
            }
        } else {
            match &self.modal {
                Dialog::None | Dialog::File(_) | Dialog::ProgramMenu(_) => return space::horizontal().into(),
                Dialog::Add => {
                    heading = tr("Добавить в библиотеку").into();
                    section = section.push(
                        column![
                            row_action(
                                "box",
                                tr("Создать проект"),
                                tr("Собрать файлы в отдельном проекте Studio"),
                                Msg::Modal(Dialog::New(0))
                            ),
                            row_action(
                                "download",
                                tr("Импортировать NCP"),
                                tr("Скопировать структуру проекта GSKComm"),
                                Msg::Import
                            ),
                            row_action(
                                "open",
                                tr("Открыть файл"),
                                tr("Просмотреть без добавления в проект"),
                                Msg::Open
                            )
                        ]
                        .spacing(3),
                    );
                    dismiss = "";
                }
                Dialog::Filters => {
                    heading = tr("Показать файлы").into();
                    let mut opts = Column::new().spacing(3);
                    for (f, l) in [
                        (Filter::All, tr("Все файлы")),
                        (Filter::Cnc, tr("Только .CNC")),
                        (Filter::Changed, tr("Изменены после отправки")),
                        (Filter::Missing, tr("Нет доступа к файлу")),
                    ] {
                        let mut opt = row![txt(l, 14., INK), space::horizontal()].align_y(Center);
                        if self.filter == f {
                            opt = opt.push(icon("check", 17., PURPLE))
                        }
                        opts = opts.push(
                            button(opt)
                                .style(plain)
                                .padding(12)
                                .on_press(Msg::Filter(f)),
                        )
                    }
                    section = section.push(opts);
                    dismiss = "";
                }
                Dialog::New(i) | Dialog::Rename(i) => {
                    let rename = matches!(self.modal, Dialog::Rename(_));
                    heading = if rename {
                        tr("Переименовать")
                    } else if *i == 0 {
                        tr("Новый проект")
                    } else {
                        tr("Новая папка")
                    }
                    .into();
                    if !rename && *i != 0 {
                        section = section.push(pair(tr("В папке"), short(self.label(*i), 26)))
                    }
                    section = section
                        .push(input(tr("Название")).on_submit(Msg::Accept))
                        .push(txt(
                            tr("Изменения сохраняются только в библиотеке Studio."),
                            13.,
                            SUB,
                        ));
                    if !rename && *i == 0 {
                        section = section.push(
                            checkbox(self.with_ladder)
                                .text_shaping(iced::advanced::text::Shaping::Advanced)
                                .label(tr("Добавить раздел Ladder"))
                                .on_toggle(Msg::WithLadder),
                        )
                    }
                    if rename {
                        submit_icon = "save"
                    }
                    submit = Some((
                        if rename {
                            tr("Сохранить")
                        } else {
                            tr("Создать")
                        },
                        Msg::Accept,
                    ));
                }
                Dialog::Folder(id) => {
                    heading = short(self.label(*id), 29);
                    let mut opts = column![
                        row_action(
                            "send",
                            tr("Отправить папку на станок"),
                            tr("Все CNC, включая вложенные папки"),
                            Msg::SendFolder(*id)
                        ),
                        row_action(
                            "plus",
                            tr("Добавить файлы"),
                            tr("Сохранить ссылки на локальные файлы"),
                            Msg::AddFiles(*id)
                        ),
                        row_action(
                            "folder",
                            tr("Создать папку"),
                            tr("Сгруппировать программы"),
                            Msg::Modal(Dialog::New(*id))
                        ),
                        row_action(
                            "code",
                            tr("Переименовать"),
                            tr("Изменить название в Studio"),
                            Msg::Modal(Dialog::Rename(*id))
                        )
                    ];
                    let root = self.lib.folder(*id).is_some_and(|f| f.parent == 0);
                    if root {
                        let existing = self.lib.ladder(*id).is_some();
                        opts = opts.push(row_action(
                            "ladder",
                            if existing {
                                tr("Открыть Ladder")
                            } else {
                                tr("Добавить Ladder")
                            },
                            tr("Раздел для файлов лестничных схем"),
                            Msg::Ladder(*id),
                        ));
                    }
                    if self.lib.folder(*id).is_some_and(|f| f.source.is_some()) {
                        opts = opts.push(row_action(
                            "refresh",
                            tr("Заново прочитать NCP"),
                            tr("Заменить структуру в Studio данными из проекта"),
                            Msg::Modal(Dialog::Reload(*id)),
                        ));
                    }
                    let remove = button(
                        row![
                            tile("trash", 36., RED, color!(0xffedf1)),
                            bold(
                                if root {
                                    tr("Удалить проект")
                                } else {
                                    tr("Удалить папку")
                                },
                                14.,
                                RED
                            )
                        ]
                        .spacing(13)
                        .align_y(Center),
                    )
                    .width(Fill)
                    .padding([10, 8])
                    .style(btn(
                        Color::TRANSPARENT,
                        color!(0xfff1f3),
                        Color::TRANSPARENT,
                        RED,
                        8.,
                    ))
                    .on_press(Msg::Modal(Dialog::Remove(*id)));
                    section = section.push(opts.push(line(LINE_COLOR)).push(remove));
                    dismiss = "";
                }
                Dialog::Reload(id) => {
                    heading = tr("Прочитать проект заново?").into();
                    if let Some(path) = self.lib.folder(*id).and_then(|f| f.source.as_ref()) {
                        section = section.push(txt(path.display().to_string(), 13., SUB));
                    }
                    section=section.push(txt(tr("Локальные изменения папок и ссылок в этом проекте Studio будут заменены содержимым NCP. Файлы на диске не изменятся."),14.,INK));
                    submit = Some((tr("Обновить проект"), Msg::Accept));
                    danger = true;
                }
                Dialog::ChooseFolder => {
                    heading = tr("Куда добавить файл?").into();
                    let mut folders = Column::new().spacing(3);
                    for f in &self.lib.folders {
                        let path = self
                            .lib
                            .ancestors(f.id)
                            .iter()
                            .map(|id| self.label(*id))
                            .collect::<Vec<_>>()
                            .join(" / ");
                        folders = folders.push(
                            button(
                                row![icon("folder", 16., PURPLE), txt(path, 13., INK)]
                                    .spacing(10)
                                    .align_y(Center),
                            )
                            .width(Fill)
                            .padding(10)
                            .style(plain)
                            .on_press(Msg::Link(f.id)),
                        );
                    }
                    if self.lib.folders.is_empty() {
                        section = section.push(txt(
                            tr("Сначала создайте проект через кнопку «Добавить»."),
                            14.,
                            SUB,
                        ))
                    } else {
                        section = section.push(list(folders).height(280))
                    }
                }
                Dialog::DeleteRemote(plan) => {
                    heading=format!("{} · {}",tr("Удалить со станка"),plan.files.len());
                    section=section.push(bold(format!("{}:{}   {}",plan.net[0],plan.net[1],plan.dir.path()),14.,INK));
                    let mut files=Column::new().spacing(6);
                    for (name,size) in &plan.files {
                        files=files.push(row![txt(name.as_str(),14.,INK).width(Fill),txt(library::size(*size),13.,SUB)].spacing(8));
                    }
                    section=section.push(list(files).height((plan.files.len() as f32 * 26.).min(220.)))
                        .push(txt(tr("Файлы будут удалены с ЧПУ без возможности отмены. Локальные копии сохранятся."),14.,RED));
                    if plan.dir!=MachineDir::Programs {
                        section=section.push(checkbox(self.confirm_data).label(tr("Подтверждаю удаление системных файлов или Ladder")).text_size(13).size(17).on_toggle(Msg::ConfirmData));
                    }
                    if plan.dir==MachineDir::Programs || self.confirm_data {
                        danger=true;
                        submit_icon="trash";
                        submit=Some((tr("Удалить со станка"),Msg::DeleteConfirmed));
                    }
                }
                Dialog::Unlink | Dialog::Remove(_) | Dialog::ClearLog => {
                    if self.modal == Dialog::ClearLog {
                        heading = tr("Очистить журнал?").into();
                        section = section.push(txt(
                            tr("Журнал операций Studio будет очищен. Аудит изменений ЧПУ сохранится."),
                            14.,
                            SUB,
                        ));
                        submit = Some((tr("Очистить"), Msg::Accept))
                    } else {
                        let root = matches!(self.modal,Dialog::Remove(id) if self.lib.folder(id).is_some_and(|f|f.parent==0));
                        heading = if root {
                            tr("Удалить проект из Studio?")
                        } else {
                            tr("Убрать из библиотеки?")
                        }
                        .into();
                        let name = if let Dialog::Remove(id) = self.modal {
                            crate::i18n::render(
                                "{} «{}» и всё содержимое",
                                &[
                                    &if root {
                                        tr("Проект")
                                    } else {
                                        tr("Папка")
                                    },
                                    &self.label(id),
                                ],
                            )
                        } else {
                            self.selected().map_or_else(String::new, |f| {
                                format!("{}  ·  {}", f.name, f.location)
                            })
                        };
                        section=section.push(bold(name,14.,INK)).push(txt(tr("Изменится только библиотека Studio. Программы на диске, в NCP и на станке останутся на месте."),14.,SUB));
                        submit = Some((
                            if root {
                                tr("Удалить проект")
                            } else {
                                tr("Убрать")
                            },
                            Msg::Accept,
                        ))
                    }
                    danger = true;
                }
                Dialog::Help => {
                    heading = tr("Быстрые действия").into();
                    section=section.push(pair(tr("Поиск по списку"),"Ctrl + K")).push(pair(tr("Открыть CNC или NCP"),"Ctrl + O"))
                        .push(pair(tr("Отправить на станок"),"Ctrl + Space"))
                        .push(pair(tr("Выделить все"),"Ctrl + A"))
                        .push(pair(tr("Выбрать файл"),"Ctrl / Shift + ↑ ↓")).push(pair(tr("Развернуть код"),"Enter"))
                        .push(pair(tr("Обновить текущий список"),"F5")).push(pair(tr("Закрыть окно или сбросить поиск"),"Esc")).push(line(LINE_COLOR))
                        .push(txt(tr("Перетащите файл в окно или откройте его через меню. Правый клик по строке покажет действия. Звезда сохраняет файл в избранном."),13.,SUB))
                        .push(txt(tr("В библиотеке хранятся ссылки. Изменения не затрагивают исходный NCP. Для повторного импорта откройте меню проекта."),13.,SUB));
                    dismiss = tr("Понятно")
                }
                Dialog::Settings => {
                    heading = tr("Настройки").into();
                    section=section.push(self.settings_tabs());
                    submit_icon="save";
                    if self.workspace.connection_help {
                        section=section.push(workspace_view::connection_help(self.model))
                            .push(action(tr("Подключение"),"settings",false,Msg::Workspace(Route::Help)));
                    } else if self.workspace.interface {
                    let languages = iced::widget::pick_list(
                        Language::ALL,
                        Some(self.language),
                        Msg::ChooseLanguage,
                    )
                    .style(pick_style)
                    .menu_style(pick_menu)
                    .font(ui_font())
                    .text_shaping(iced::advanced::text::Shaping::Advanced)
                    .text_size(14)
                    .width(190)
                    .padding(9);
                    section = section
                        .push(
                            row![
                                tile("globe", 40., PURPLE, TINT),
                                bold(tr("Язык интерфейса"), 14., INK),
                                space::horizontal(),
                                languages
                            ]
                            .spacing(12)
                            .align_y(Center),
                        )
                        .push(line(LINE_COLOR));
                    section=section.push(action(tr("Сбросить ширину панелей"),"refresh",false,Msg::Workspace(Route::ResetLayout)));
                    } else {
                    let models = iced::widget::pick_list(
                        Model::ALL,
                        (self.model != Model::Unselected).then_some(self.model),
                        Msg::ChooseModel,
                    )
                    .style(pick_style)
                    .menu_style(pick_menu)
                    .font(ui_font())
                    .placeholder(tr("Выберите модель"))
                    .text_shaping(iced::advanced::text::Shaping::Advanced)
                    .text_size(14)
                    .width(190)
                    .padding(9);
                    let protocol = "Ethernet  /  UDP";
                    section = section
                        .push(
                            row![
                                tile("machine", 40., PURPLE, TINT),
                                column![
                                    bold(tr("Контроллер ЧПУ"), 14., INK),
                                    txt(protocol, 12., SUB)
                                ]
                                .spacing(3),
                                space::horizontal(),
                                models
                            ]
                            .spacing(12)
                            .align_y(Center),
                        )
                        .push(
                            row![
                                column![
                                    bold(tr("IP-адрес станка"), 13., INK),
                                    field("192.168.0.100", &self.net[0], |v| Msg::Setting(0, v))
                                ]
                                .spacing(7)
                                .width(Fill),
                                column![
                                    bold(tr("Порт ЧПУ"), 13., INK),
                                    field("6000", &self.net[1], |v| Msg::Setting(1, v))
                                ]
                                .spacing(7)
                                .width(150)
                            ]
                            .spacing(14),
                        )
                        .push(line(LINE_COLOR))
                        .push(if let Err(e) = self.model.check_network() {
                            txt(e, 13., AMBER).into()
                        } else {
                            pair(tr("Каталог программ"), DIR)
                        }).push(action(tr("Как включить"),"info",false,Msg::Workspace(Route::Help)));
                    }
                    submit = Some((tr("Сохранить"), Msg::Accept));
                }
                Dialog::Code => {
                    let title = self.selected().map_or("", |i| i.name.as_str());
                    let mut top = row![bold(short(title, 48), 19., INK), space::horizontal()]
                        .spacing(15)
                        .align_y(Center);
                    if !self.notice.is_empty() {
                        top = top.push(txt(self.notice.as_str(), 13., GREEN))
                    }
                    top = top.push(small("x", tr("Закрыть  ·  Esc"), Msg::Back, false));
                    return container(column![top, self.code(true)].spacing(14))
                        .padding(20)
                        .width((self.width - 110.).min(1180.))
                        .height(self.height - 110.)
                        .style(card)
                        .into();
                }
                Dialog::Batch(_) => {
                    heading = tr("Отправка на станок").into();
                    if let Some(plan) = &self.batch {
                        section = section
                            .push(pair(
                                tr("Станок"),
                                format!(
                                    "{} · {}:{}",
                                    self.lib.model, self.lib.net[0], self.lib.net[1]
                                ),
                            ))
                            .push(pair(tr("Каталог"), DIR))
                            .push(pair(tr("Выбрано"), plan.files.len().to_string()));
                        let mut programs = Column::new().spacing(10);
                        for f in &plan.files {
                            let mut entry = column![
                                bold(f.name.as_str(), 13., INK),
                                txt(f.source.display().to_string(), 11.5, SUB)
                            ]
                            .spacing(3);
                            if let Some(num) = &f.mismatch {
                                entry=entry.push(txt(crate::i18n::render("В коде указан номер {program}. При передаче он не изменится.",&[num]),12.,AMBER))
                            }
                            programs = programs.push(entry).push(line(LINE_COLOR))
                        }
                        section = section
                            .push(list(programs).height((self.height - 490.).clamp(115., 235.)));
                        if plan.skipped > 0 {
                            section = section.push(pair(
                                tr("Пропущено файлов других типов"),
                                plan.skipped.to_string(),
                            ))
                        }
                        section=section.push(checkbox(self.replace).text_shaping(iced::advanced::text::Shaping::Advanced).label(tr("Разрешить замену одноимённых файлов")).size(17).text_size(13).on_toggle(Msg::Replace))
                        .push(txt(tr("При ошибке очередь остановится. Уже записанные программы останутся на станке."),12.5,SUB));
                        if self.replace { section = section.push(self.switch_program_option()); }
                        danger = self.replace;
                        submit = Some((
                            if self.replace {
                                tr("Записать с заменой")
                            } else {
                                tr("Отправить")
                            },
                            Msg::StartBatch,
                        ));
                    } else {
                        section = section.push(txt(tr("Подготовка файлов…"), 14., SUB))
                    }
                }
                Dialog::Transfer(action) => {
                    let sending = *action == Action::Send;
                    let comparing = *action == Action::Compare;
                    let remote = self.page == Page::Machine;
                    heading = match action {
                        Action::Send => tr("Отправка на станок"),
                        Action::Compare => tr("Сравнение файлов"),
                        Action::Stat => tr("Запрос размера"),
                        _ => tr("Скачать со станка"),
                    }
                    .into();
                    if !remote && let Some(f) = self.selected() {
                        section = section.push(
                            container(
                                row![
                                    tile("file", 38., PURPLE, TINT),
                                    column![
                                        bold(short(&f.name, 38), 14., INK),
                                        txt(short(&f.location, 48), 12., SUB)
                                    ]
                                    .spacing(4)
                                ]
                                .spacing(12)
                                .align_y(Center),
                            )
                            .width(Fill)
                            .padding(11)
                            .style(fill(SOFT, 10.)),
                        );
                    }
                    let dir = self.transfer_dir();
                    let data = dir != MachineDir::Programs;
                    if remote
                        && sending
                        && let Some(src) = &self.upload
                    {
                        section = section.push(txt(src.display().to_string(), 13., SUB))
                    }
                    section = section
                        .push(pair(
                            tr("Станок"),
                            format!("{}:{}", self.lib.net[0], self.lib.net[1]),
                        ))
                        .push(pair(tr("Каталог"), dir.path()));
                    let name = self.machine_name();
                    let valid = self.machine_path(&name).is_some();
                    if data {
                        section = section.push(bold(format!("{}/{}", dir.path(), name), 14., INK));
                        if sending {
                            section=section.push(txt(tr("Запись системных файлов и Ladder может изменить работу станка. Проверьте совместимость файла и наличие резервной копии."),13.,RED))
                                .push(checkbox(self.confirm_data).label(tr("Подтверждаю запись этого файла на ЧПУ")).text_size(13).size(17).on_toggle(Msg::ConfirmData));
                        }
                    } else {
                        section = section.push(
                            column![
                                bold(tr("Имя программы на ЧПУ"), 13., INK),
                                input("O1234.CNC")
                            ]
                            .spacing(7),
                        )
                    }
                    if !valid {
                        section = section.push(txt(
                            if data {
                                tr("Файл не подходит для выбранного каталога.")
                            } else {
                                tr("Введите латинскую O, четыре цифры и расширение .CNC")
                            },
                            13.,
                            AMBER,
                        ))
                    }
                    if sending {
                        if let Some(program) =
                            self.preview.as_ref().and_then(|p| p.program.as_ref())
                            && valid
                            && !data
                            && format!("{program}.CNC") != name
                        {
                            section = section.push(txt(
                                crate::i18n::render(
                                    "В коде указан номер {program}. При передаче он не изменится.",
                                    &[&program],
                                ),
                                13.,
                                AMBER,
                            ));
                        }
                        section=section.push(checkbox(self.replace).text_shaping(iced::advanced::text::Shaping::Advanced).label(tr("Разрешить замену одноимённого файла")).size(17).text_size(13).on_toggle(Msg::Replace))
                            .push(row![icon("shield",19.,GREEN),txt(tr("После записи Studio прочитает файл обратно и сверит SHA-256. При обрыве связи на ЧПУ может остаться неполный файл."),12.5,SUB)].spacing(10));
                        if self.replace && !data && !name.eq_ignore_ascii_case("O8999.CNC") && !name.eq_ignore_ascii_case("O0000.CNC") { section = section.push(self.switch_program_option()); }
                        danger = self.replace;
                    } else if comparing {
                        section=section.push(txt(if remote{tr("Далее выберите файл на компьютере. Сравнение SHA-256 не изменит файлы.")}else{tr("Сравним SHA-256 локального файла и программы на ЧПУ без записи на станок.")},13.,SUB))
                    }
                    if valid && (!data || !sending || self.confirm_data) {
                        submit = Some((
                            match action {
                                Action::Send if self.replace => tr("Записать с заменой"),
                                Action::Send => tr("Отправить"),
                                Action::Compare if remote => tr("Выбрать файл"),
                                Action::Compare => tr("Сравнить"),
                                Action::Stat => tr("Запросить"),
                                _ => tr("Сохранить как…"),
                            },
                            Msg::Run(*action),
                        ))
                    }
                }
                Dialog::PlcWrite(n,bit,old,_) => {
                    heading=format!("{} · K{n:04}.{bit}",tr("Бит PLC"));
                    let next=*old ^ (1u8 << *bit);
                    let before=(*old >> *bit)&1;
                    section=section.push(pair(tr("Контроллер"),format!("{} · {}:6000",self.lib.model,self.lib.net[0])));
                    if let Some(sample)=&self.workspace.plc.samples[crate::plc::Bank::K as usize]
                        && let Some(Ok(ld))=&sample.ladder {
                        section=section.push(txt(ld.path.as_str(),12.,SUB));
                        if let Some(symbol)=ld.bits.get(&(*n,*bit)){
                            section=section.push(txt(symbol.text(),14.,INK));
                        }
                    }
                    section=section.push(line(LINE_COLOR))
                        .push(pair(tr("Бит"),format!("{before} → {}",1-before)))
                        .push(bold(format!("K{n:04}   {old:08b} → {next:08b}"),16.,INK).font(rows::MONO))
                        .push(txt(tr("GSKRM запишет весь байт. Проверьте назначение бита и остановите станок. Запись на этой стойке не проверена."),13.,AMBER))
                        .push(txt(tr("Требуется STOP без аварий"),13.,SUB));
                    danger=true;
                    submit_icon="save";
                    submit=Some((tr("Записать"),Msg::Workspace(Route::Plc(crate::plc::Event::Confirm))));
                }
                Dialog::Result(ok, title, message) => {
                    heading = title.clone();
                    let (key, fg, bg, status) = if *ok {
                        ("check", GREEN, color!(0xe3f6ee), tr("Выполнено"))
                    } else {
                        ("warn", RED, color!(0xffedf1), tr("Не выполнено"))
                    };
                    section = section
                        .push(
                            row![tile(key, 38., fg, bg), bold(status, 15., fg)]
                                .align_y(Center)
                                .spacing(12),
                        )
                         .push(container(scrollable(txt(message.as_str(), 14., SUB)).style(scroll_style)).max_height((self.height * 0.45).max(120.)));
                    if !ok {
                        controls = controls.push(action(
                            tr("Настройки"),
                            "settings",
                            false,
                            Msg::Modal(Dialog::Settings),
                        ))
                    }
                    dismiss = tr("Закрыть");
                }
            }
            if !self.error.is_empty() {
                section = section.push(txt(self.error.as_str(), 13., RED))
            }
            if self.modal.dismiss_on_key() && !matches!(self.modal,Dialog::DeleteRemote(_)) {
                controls = controls.push(txt("Enter / Space", 11., SUB));
            }
            if !dismiss.is_empty() {
                controls = controls.push(action(dismiss, "", false, Msg::Back))
            }
            if let Some((title, msg)) = submit {
                if matches!(msg, Msg::Run(Action::Send) | Msg::StartBatch) {
                    controls = controls.push(txt("Enter / Space", 11., SUB));
                }
                controls = controls.push(action_button(title, submit_icon, msg, danger))
            }
        }
        let mut top = row![bold(heading, 20., INK), space::horizontal()].align_y(Center);
        if self.busy.is_none() {
            top = top.push(small("x", tr("Закрыть"), Msg::Back, false))
        }
        let mut body = column![top, section].spacing(18);
        if !self.notice.is_empty() {
            body = body.push(txt(self.notice.as_str(), 12., VIOLET))
        }
        if !dismiss.is_empty() {
            body = body.push(controls)
        }
        container(body.width(Fill))
            .width(515)
            .padding(24)
            .style(card)
            .into()
    }
}
fn action_button<'a>(title: &'a str, key: &str, msg: Msg, danger: bool) -> Button<'a, Msg> {
    let b = action(title, key, true, msg);
    if danger {
        b.style(btn(RED, color!(0xa62c40), Color::TRANSPARENT, WHITE, 9.))
    } else {
        b
    }
}

#[path = "nc_view.rs"]
mod nc_view;
#[path = "macro_view.rs"]
mod macro_view;
#[path = "dashboard_view.rs"]
mod dashboard_view;
#[path = "cnc_panel_view.rs"]
mod cnc_panel_view;

#[cfg(test)]
mod contrast_tests {
    use super::*;
    fn luminance(c: Color) -> f32 {
        let [r, g, b, _] = c.into_linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    fn check(a: Color, b: Color, min: f32) {
        let (x, y) = (luminance(a), luminance(b));
        let ratio = (x.max(y) + 0.05) / (x.min(y) + 0.05);
        assert!(ratio >= min, "{a:?} on {b:?}: {ratio}");
    }
    #[test]
    fn small_text_on_studio_surfaces() {
        for bg in [WHITE, SOFT, TINT, color!(0xf5f6fb), color!(0xffe6b2)] {
            check(SUB, bg, 7.);
            check(MUTED, bg, 5.);
        }
        check(AMBER, color!(0xffe1a3), 5.);
        check(WHITE, PURPLE, 4.5);
        check(DIM, NIGHT2, 6.);
        check(MUTED, color!(0xe7eaf3), 5.);
    }
}
