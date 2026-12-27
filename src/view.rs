use super::*;
use iced::{
    Border, Center, Color, Fill, Length, Shadow, Vector, color, font,
    widget::{
        Button, Column, Row, Text, button, center, checkbox, column, container, mouse_area, opaque,
        row, space, stack, svg, text, text_input, tooltip,
    },
};
use std::borrow::Cow;

pub const INK: Color = color!(0x192139);
pub const SUB: Color = color!(0x5c6881);
const MUTED: Color = color!(0x78839c);
pub const LINE_COLOR: Color = color!(0xebeef5);
const EDGE: Color = color!(0xdfe3ed);
pub const PURPLE: Color = color!(0x6454e9);
pub const VIOLET: Color = color!(0x5143d0);
pub const TINT: Color = color!(0xf0efff);
pub const SOFT: Color = color!(0xf6f7fb);
pub const AMBER: Color = color!(0xb5680b);
const GREEN: Color = color!(0x077969);
const RED: Color = color!(0xbd384c);
const WHITE: Color = Color::WHITE;
const NIGHT: Color = color!(0x151b31);
const NIGHT2: Color = color!(0x222b48);
const LILAC: Color = color!(0xb7b2ff);
const DIM: Color = color!(0x98a4c1);
const PALE: Color = color!(0xd2daee);
fn ui_font() -> Font {
    if Language::active() == Language::Chinese {
        Font::with_name("Microsoft YaHei UI")
    } else {
        REG
    }
}
pub const REG: Font = Font::with_name("Inter");
pub const SEMI: Font = Font {
    weight: font::Weight::Semibold,
    ..REG
};
const MID: Font = Font {
    weight: font::Weight::Medium,
    ..REG
};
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
        .font(REG)
        .size(px)
        .color(c)
}
fn bold<'a>(s: impl Into<Cow<'a, str>>, px: f32, c: Color) -> Text<'a> {
    txt(s, px, c).font(SEMI)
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
        if active { color!(0x7565f4) } else { NIGHT2 },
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
fn input_style(_: &Theme, s: text_input::Status) -> text_input::Style {
    text_input::Style {
        border: border(
            9.,
            if matches!(s, text_input::Status::Focused { .. }) {
                PURPLE
            } else {
                EDGE
            },
        ),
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
        txt(value, 13., INK).font(MID)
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
            bold("GSK Studio", 21., WHITE)
        ]
        .spacing(11)
        .align_y(Center);
        let mut nav = column![
            container(logo).padding([14, 12]),
            space::vertical().height(8)
        ]
        .spacing(4);
        for (page, key, label) in [
            (Page::All, "library", tr("Все файлы")),
            (Page::Stars, "star", tr("Избранное")),
            (Page::Machine, "machine", tr("Станок")),
            (Page::Data, "box", tr("Данные ЧПУ")),
            (Page::History, "history", tr("Журнал операций")),
        ] {
            let on = self.page == page;
            let c = if on { WHITE } else { PALE };
            let mut item = row![
                icon(key, 19., c),
                txt(label, 14., c).font(if on { SEMI } else { MID })
            ]
            .spacing(12)
            .align_y(Center);
            if page == Page::Stars && !self.lib.stars.is_empty() {
                item = item.push(space::horizontal()).push(txt(
                    self.lib.stars.len().to_string(),
                    12.,
                    c,
                ))
            }
            nav = nav.push(
                button(item.width(Fill))
                    .padding([12, 13])
                    .style(side_btn(on))
                    .on_press(Msg::Page(page)),
            );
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
                        .font(if depth == 0 { SEMI } else { MID })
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
        let machine = column![
            row![
                bold(tr("Контроллер"), 12., PALE),
                space::horizontal(),
                icon("right", 15., DIM)
            ]
            .align_y(Center),
            svg(art::mill())
                .width(Fill)
                .height(if self.height < 745. { 62 } else { 88 }),
            bold(self.lib.model.to_string(), 14., WHITE),
            txt(self.lib.net[0].as_str(), 12., DIM).font(rows::MONO)
        ]
        .spacing(6);
        let machine_btn = button(machine)
            .width(Fill)
            .padding(14)
            .style(btn(
                color!(0x202844),
                color!(0x283252),
                color!(0x323d5c),
                WHITE,
                13.,
            ))
            .on_press(Msg::Modal(Dialog::Settings));
        let settings = row![
            button(
                row![
                    icon("settings", 18., PALE),
                    txt(tr("Настройки"), 13.5, PALE).font(MID)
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
                nav,
                space::vertical().height(1),
                line(color!(0x303850)),
                container(section).padding([0, 9]),
                list(roots.width(Fill)),
                machine_btn,
                settings
            ]
            .spacing(12),
        )
        .height(Fill)
        .width(self.sidebar_width())
        .padding([15, 14])
        .style(fill(NIGHT, 0.))
        .into()
    }
    fn top(&self) -> El<'_> {
        let mut title = row![bold(
            short(self.title(), if self.width < 1200. { 17 } else { 29 }),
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
        title = title.push(badge(count.to_string(), VIOLET, color!(0xe9e6ff)));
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
            Page::History if count > 0 => {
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
        let mut content = column![self.searchbar()];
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
        } else if !self.query.is_empty() || self.filter != Filter::All {
            empty(
                "search",
                tr("Нет совпадений"),
                tr("Измените запрос или сбросьте фильтры."),
                action(tr("Сбросить"), "refresh", false, Msg::Page(self.page)).into(),
            )
        } else if remote {
            if self.remote.is_none() {
                empty(
                    "machine",
                    tr("Прочитать каталог ЧПУ?"),
                    tr(
                        "Будет запрошен список программ из /user/NCPROG. Файлы на станке не изменятся.",
                    ),
                    action(tr("Получить список"), "download", true, Msg::Refresh).into(),
                )
            } else {
                empty(
                    "folder",
                    tr("Каталог пуст"),
                    tr("Отправить файл можно из локальной библиотеки."),
                    action(
                        tr("Перейти к файлам"),
                        "folder",
                        false,
                        Msg::Page(Page::All),
                    )
                    .into(),
                )
            }
        } else if self.page == Page::Stars {
            empty(
                "star",
                tr("Здесь будет избранное"),
                tr("Нажмите звезду рядом с файлом, чтобы быстро вернуться к нему."),
                action(tr("Все файлы"), "library", false, Msg::Page(Page::All)).into(),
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
                    DIR
                } else {
                    tr("↑  ↓   Выбор файла")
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
                        Msg::Modal(Dialog::File),
                        false,
                    )
                }
            ]
            .align_y(Center)
            .spacing(11);
            body = body.push(header);
            if !remote {
                body = body.push(self.code(false));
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
                )
            }
        } else if remote {
            body = body
                .push(bold(tr("Подключение"), 17., INK))
                .push(line(LINE_COLOR))
                .push(pair(tr("Контроллер"), self.lib.model.to_string()))
                .push(pair(tr("Адрес ЧПУ"), self.lib.net[0].as_str()))
                .push(pair(tr("Порт UDP"), self.lib.net[1].as_str()))
                .push(pair(
                    tr("Каталог"),
                    if self.lib.model == Model::Unselected {
                        "—"
                    } else {
                        DIR
                    },
                ))
                .push(space::vertical())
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
    fn journal(&self) -> El<'_> {
        let content = if self.lib.history.is_empty() {
            empty(
                "history",
                tr("Операций пока нет"),
                tr("Здесь будут результаты передач, проверок и запросов каталога."),
                action(tr("К файлам"), "library", false, Msg::Page(Page::All)).into(),
            )
        } else {
            let mut col = Column::new().width(Fill);
            for rec in &self.lib.history {
                let status = if rec.ok {
                    tile("check", 36., GREEN, color!(0xe3f6ee))
                } else {
                    tile("warn", 36., RED, color!(0xffedf1))
                };
                col = col
                    .push(
                        container(
                            row![
                                status,
                                column![
                                    bold(rec.title.as_str(), 14., INK),
                                    txt(rec.detail.as_str(), 13., SUB)
                                ]
                                .spacing(6)
                                .width(Fill),
                                column![
                                    txt(rec.date.as_str(), 13., SUB),
                                    txt(rec.target.as_str(), 12., MUTED)
                                ]
                                .spacing(6)
                            ]
                            .align_y(Center)
                            .spacing(16),
                        )
                        .padding(18),
                    )
                    .push(line(LINE_COLOR))
            }
            list(col).into()
        };
        container(content)
            .width(Fill)
            .height(Fill)
            .style(card)
            .into()
    }
    pub fn view(&self) -> El<'_> {
        let work: El = if self.page == Page::Data {
            self.nc_view()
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
        let mut content = column![self.top(), work]
            .spacing(20)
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
        let base = container(row![
            self.sidebar(),
            self.divider(panels::Side::Projects),
            content
        ])
        .style(fill(color!(0xf5f6fb), 0.));
        if self.modal == Dialog::None && self.busy.is_none() {
            return base.into();
        }
        let bg = mouse_area(
            container(space::horizontal().height(Fill)).style(fill(color!(0x101933, 0.44), 0.)),
        )
        .on_press(Msg::Back);
        stack![base, bg, center(opaque(self.dialog())).padding(25)].into()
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
        let mut heading = String::new();
        if let Some((action, _, title)) = &self.busy {
            heading = if self.cancelling {
                tr("Отмена операции…").to_owned()
            } else {
                format!("{title}…")
            };
            section=section.push(pair(tr("Контроллер"),format!("{}:{}",self.lib.net[0],self.lib.net[1]))).push(line(LINE_COLOR))
            .push(txt(match action{
                Action::Send=>tr("Передача с обратным чтением и проверкой SHA-256. При отмене на ЧПУ может остаться неполная программа."),
                Action::Receive=>tr("Локальный файл будет сохранён после окончания передачи."),
                Action::Compare=>tr("Читаем файл с ЧПУ и сравниваем контрольные суммы."),
                _=>tr("Ожидаем ответ контроллера по UDP.")
            },14.,SUB));
            if !self.cancelling {
                controls = controls.push(action_button(
                    tr("Отменить операцию"),
                    "",
                    Msg::Cancel,
                    true,
                ))
            }
        } else {
            match &self.modal {
                Dialog::None => return space::horizontal().into(),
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
                Dialog::File => {
                    if let Some(item) = self.selected() {
                        heading = short(&item.name, 26);
                        section = section
                            .push(txt(item.path.display().to_string(), 13., SUB))
                            .push(
                                column![
                                    row_action(
                                        "expand",
                                        tr("Развернуть код"),
                                        tr("Открыть большой просмотр"),
                                        Msg::Modal(Dialog::Code)
                                    ),
                                    row_action(
                                        "open",
                                        tr("Показать в проводнике"),
                                        tr("Открыть папку с исходным файлом"),
                                        Msg::Reveal
                                    ),
                                    row_action(
                                        "copy",
                                        tr("Копировать путь"),
                                        tr("Полный путь к локальному файлу"),
                                        Msg::Copy
                                    ),
                                    row_action(
                                        "plus",
                                        tr("Добавить в папку"),
                                        tr("Сохранить ссылку в выбранном проекте"),
                                        Msg::Modal(Dialog::ChooseFolder)
                                    ),
                                    row_action(
                                        "x",
                                        tr("Убрать из библиотеки"),
                                        tr("Файл на диске не изменится"),
                                        Msg::Modal(Dialog::Unlink)
                                    )
                                ]
                                .spacing(1),
                            );
                    }
                    dismiss = "";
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
                Dialog::Unlink | Dialog::Remove(_) | Dialog::ClearLog => {
                    if self.modal == Dialog::ClearLog {
                        heading = tr("Очистить журнал?").into();
                        section = section.push(txt(
                            tr("Все сохранённые записи об операциях будут удалены из Studio."),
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
                        .push(pair(tr("Выбрать файл"),"↑   ↓")).push(pair(tr("Развернуть код"),"Enter"))
                        .push(pair(tr("Обновить текущий список"),"F5")).push(pair(tr("Закрыть окно или сбросить поиск"),"Esc")).push(line(LINE_COLOR))
                        .push(txt(tr("Перетащите файл в окно или откройте его через меню. Правый клик по строке покажет действия. Звезда сохраняет файл в избранном."),13.,SUB))
                        .push(txt(tr("В библиотеке хранятся ссылки. Изменения не затрагивают исходный NCP. Для повторного импорта откройте меню проекта."),13.,SUB));
                    dismiss = tr("Понятно")
                }
                Dialog::Settings => {
                    heading = tr("Настройки").into();
                    let languages = iced::widget::pick_list(
                        Language::ALL,
                        Some(self.language),
                        Msg::ChooseLanguage,
                    )
                    .text_shaping(iced::advanced::text::Shaping::Advanced)
                    .text_size(14)
                    .width(190)
                    .padding(9);
                    submit_icon = "save";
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
                    let models = iced::widget::pick_list(
                        Model::ALL,
                        (self.model != Model::Unselected).then_some(self.model),
                        Msg::ChooseModel,
                    )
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
                        });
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
                    section = section
                        .push(pair(
                            tr("Станок"),
                            format!("{}:{}", self.lib.net[0], self.lib.net[1]),
                        ))
                        .push(pair(
                            tr("Каталог"),
                            if self.lib.model == Model::Unselected {
                                "—"
                            } else {
                                DIR
                            },
                        ))
                        .push(
                            column![
                                bold(tr("Имя программы на ЧПУ"), 13., INK),
                                input("O1234.CNC")
                            ]
                            .spacing(7),
                        );
                    let name = self.draft.trim().to_ascii_uppercase();
                    let valid = valid_name(&name);
                    if !valid {
                        section = section.push(txt(
                            tr("Введите латинскую O, четыре цифры и расширение .CNC"),
                            13.,
                            AMBER,
                        ));
                    }
                    if sending {
                        if let Some(program) =
                            self.preview.as_ref().and_then(|p| p.program.as_ref())
                            && valid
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
                            .push(row![icon("shield",19.,GREEN),txt(tr("После записи Studio прочитает программу обратно и сверит SHA-256. При обрыве связи на ЧПУ может остаться неполный файл."),12.5,SUB)].spacing(10));
                        danger = self.replace;
                    } else if comparing {
                        section=section.push(txt(if remote{tr("Далее выберите файл на компьютере. Сравнение SHA-256 не изменит файлы.")}else{tr("Сравним SHA-256 локального файла и программы на ЧПУ без записи на станок.")},13.,SUB))
                    }
                    if valid {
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
                        .push(txt(message.as_str(), 14., SUB));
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
            if !dismiss.is_empty() {
                controls = controls.push(action(dismiss, "", false, Msg::Back))
            }
            if let Some((title, msg)) = submit {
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
