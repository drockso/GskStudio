use super::*;
use crate::{dashboard::Section, gskrm::data::Kind, workspace::Route as R};
use Msg::Workspace as go;
use iced::widget::column;

pub(super) fn chip(label: &str, on: bool, msg: Msg) -> Button<'_, Msg> {
    button(bold(label, 13., if on { VIOLET } else { SUB }))
        .padding([8, 11])
        .style(btn(
            if on {
                color!(0xe6e3ff)
            } else {
                Color::TRANSPARENT
            },
            color!(0xdedaff),
            Color::TRANSPARENT,
            VIOLET,
            9.,
        ))
        .on_press(msg)
}

fn favorites_button(active: bool) -> Button<'static, Msg> {
    let (label, glyph, bg, hover, stroke, fg) = if active {
        (tr("Только избранные"), "fav", PURPLE, VIOLET, PURPLE, WHITE)
    } else {
        (tr("Избранное"), "star", WHITE, TINT, EDGE, SUB)
    };
    let mut content = row![icon(glyph, 16., fg), bold(label, 13., fg)]
        .spacing(7)
        .align_y(Center);
    if active {
        content = content.push(icon("x", 14., fg));
    }
    button(content)
        .padding([8, 11])
        .style(btn(bg, hover, stroke, fg, 9.))
        .on_press(go(R::Favorites))
}

impl Studio {
    pub(super) fn settings_tabs(&self) -> El<'_> {
        let ui = self.workspace.interface;
        row![
            chip(tr("Подключение"), !ui, go(R::Settings(false))),
            chip(tr("Интерфейс"), ui, go(R::Settings(true))),
            chip(tr("MCP Сервер"), false, go(R::Mcp))
        ]
        .spacing(5)
        .into()
    }
    pub(super) fn workspace_tabs(&self) -> El<'_> {
        let p = self.page;
        let mut tabs = Row::new().spacing(5).align_y(Center).width(Fill);
        match p {
            Page::Status | Page::Panel => {
                let section = |label, s| {
                    chip(
                        label,
                        p == Page::Status && self.dashboard.section == s,
                        go(R::Monitor(s)),
                    )
                };
                tabs = tabs.push(section(tr("Обзор"), Section::Overview));
                if self.lib.model == Model::Mdi {
                    tabs = tabs.push(chip(
                        tr("Панель ЧПУ"),
                        p == Page::Panel,
                        Msg::Page(Page::Panel),
                    ));
                }
                tabs = tabs
                    .push(section(tr("Аварии"), Section::Alarms))
                    .push(section(tr("Диагностика"), Section::Details));
                tabs =
                    tabs.push(space::horizontal())
                        .push(badge(tr("Только чтение"), GREEN, WHITE));
            }
            Page::Changes | Page::Macros | Page::Plc | Page::Servo | Page::Data => {
                let k = self.changes.kind;
                let edit = p == Page::Changes;
                for (name, on, msg) in [
                    (
                        tr("Параметры ЧПУ"),
                        edit && k.parameter(),
                        go(R::Setup(Kind::SetParamValue, None)),
                    ),
                    (
                        tr("Параметры PLC"),
                        p == Page::Plc,
                        Msg::Page(Page::Plc),
                    ),
                    (
                        tr("Параметры сервоприводов"),
                        p == Page::Servo,
                        Msg::Page(Page::Servo),
                    ),
                    (
                        tr("Макропеременные"),
                        p == Page::Macros || edit && k.variable(),
                        Msg::Page(Page::Macros),
                    ),
                    (
                        tr("Инструменты"),
                        edit && k.column().is_some(),
                        go(R::Tools(false)),
                    ),
                    (
                        tr("Шаг винта"),
                        edit && k == Kind::SetWormOffset,
                        go(R::Setup(Kind::SetWormOffset, None)),
                    ),
                    (tr("Снимки"), p == Page::Data, Msg::Page(Page::Data)),
                ] {
                    if matches!(msg, Msg::Page(Page::Plc | Page::Servo)) && self.lib.model != Model::Mdi {
                        continue;
                    }
                    let mut tab = chip(name, on, msg);
                    if self.lib.model == Model::Mdi && self.width - self.sidebar_width() < 935. {
                        tab = tab.padding([8, 5]);
                    }
                    tabs = tabs.push(tab);
                }
                return tabs.wrap().into();
            }
            Page::History => {
                for (i, s) in [
                    tr("Все операции"),
                    tr("Передачи файлов"),
                    tr("Изменения ЧПУ"),
                ]
                .into_iter()
                .enumerate()
                {
                    tabs = tabs.push(chip(
                        s,
                        self.workspace.log_kind == i as u8,
                        go(R::Journal(i as u8)),
                    ))
                }
            }
            Page::Mcp => {
                tabs = tabs
                    .push(chip(tr("Настройки"), false, Msg::Modal(Dialog::Settings)))
                    .push(chip(tr("MCP Сервер"), true, go(R::Mcp)));
            }
            _ => {
                let pc = p != Page::Machine;
                tabs = tabs
                    .push(chip(tr("На компьютере"), pc, go(R::Files)))
                    .push(chip(tr("На станке"), !pc, Msg::Page(Page::Machine)));
                if pc {
                    tabs = tabs
                        .push(
                            container(space::horizontal())
                                .width(1)
                                .height(20)
                                .style(fill(EDGE, 0.)),
                        )
                        .push(favorites_button(self.workspace.favorites));
                    if matches!(p, Page::Folder(_)) {
                        tabs = tabs.push(chip(tr("Вся библиотека"), false, Msg::Page(Page::All)));
                    }
                }
            }
        }
        tabs.into()
    }
    pub(super) fn tool_card(&self, available: f32) -> El<'_> {
        let w = &self.workspace;
        let mut head = row![
            chip(tr("Коррекции"), !w.life, go(R::Tools(false))),
            chip(tr("Ресурс"), w.life, go(R::Tools(true))),
            space::horizontal()
        ]
        .spacing(8)
        .align_y(Center);
        if let Some(rows) = &w.tool {
            head = head.push(badge(rows.len().to_string(), VIOLET, TINT));
        }
        if w.life {
            head = head.push(field(tr("Группа"), &w.group, |s| go(R::Group(s)))
                .width(112).on_submit(go(R::ReadTool)));
        }
        head = head.push(action(tr("Прочитать"), "refresh", true, go(R::ReadTool))
            .on_press_maybe((!w.life || w.group.parse::<u16>().is_ok()).then_some(go(R::ReadTool))));
        let mut card_body = column![head, line(LINE_COLOR)].spacing(12);
        if let Some(e) = &w.tool_error {
            card_body = card_body.push(txt(e.as_str(), 13., RED))
        }
        let labels = if w.life {
            vec![tr("Ресурс"), tr("Использовано"), tr("Состояние")]
        } else {
            vec![
                tr("Длина инструмента"),
                tr("Износ по длине"),
                tr("Радиус инструмента"),
                tr("Износ по радиусу"),
            ]
        };
        let mut header = row![bold("№", 13., SUB).width(55)].spacing(6).align_y(Center);
        for label in labels {
            header = header.push(bold(label, 13., SUB).width(Fill).align_x(Center));
        }
        card_body = card_body.push(header.padding(iced::Padding::default().right(10)));
        if let Some(rows) = &w.tool {
            let selected = self.changes.index.parse::<u16>().ok();
            let mut table = Column::new().spacing(2).padding(iced::Padding::default().right(10));
            for t in rows {
                let active = !w.life && selected == Some(t.number);
                let bg = if active { TINT } else if t.number % 2 == 0 { SOFT } else { WHITE };
                let mut row = row![bold(t.number.to_string(), 14., VIOLET)
                    .font(rows::MONO).width(55).align_x(Center)].align_y(Center).spacing(6);
                for (i, v) in t.values.iter().enumerate() {
                    let chosen = active && self.changes.kind.column() == Some(i as u8);
                    let value = txt(v.as_str(), 14., if chosen { WHITE } else { INK })
                        .font(rows::MONO).width(Fill).align_x(Center);
                    if w.life {
                        row = row.push(container(value).width(Fill).padding(8));
                    } else {
                        row = row.push(button(value).width(Fill).padding(8)
                            .style(btn(if chosen { PURPLE } else { bg }, LILAC, Color::TRANSPARENT, INK, 6.))
                            .on_press(go(R::Setup(workspace::COLUMNS[i], Some(t.number)))));
                    }
                }
                table = table.push(container(row).width(Fill).style(fill(bg, 7.)));
            }
            if let Some(t) = rows.last() {
                let editing = !self.changes.index.is_empty() || self.changes.result.is_some();
                let reserve = if editing { 540. } else { 215. };
                card_body = card_body.push(list(table).id("tool-table")
                    .height((available - reserve).max(130.)));
                let mut footer = row![txt(format!("{}  ·  GSKRM  ·  {}", t.at, self.lib.net[0]), 12., SUB)]
                    .spacing(14).align_y(Center);
                if !w.life {
                    footer = footer.push(space::horizontal()).push(txt(
                        tr("Для изменения выберите ячейку. Значение будет прочитано заново."), 12., SUB));
                }
                card_body = card_body.push(footer);
            } else {
                card_body = card_body.push(txt(tr("Нет данных"), 14., SUB));
            }
        }
        container(card_body)
            .width(Fill)
            .padding(16)
            .style(card)
            .into()
    }
}

impl Studio {
    pub(super) fn journal(&self) -> El<'_> {
        use changes::Origin::{GUI, MCP};
        let w = &self.workspace;
        let mut filters = row![].spacing(5).align_y(Center);
        for (src, s) in [(None, tr("Все")), (Some(GUI), "GUI"), (Some(MCP), "MCP")] {
            filters = filters.push(chip(s, src == w.source, go(R::Source(src))));
        }
        filters = filters.push(space::horizontal());
        for (ok, s) in [
            (None, tr("Все")),
            (Some(true), tr("Успешно")),
            (Some(false), tr("Ошибки")),
        ] {
            filters = filters.push(chip(s, ok == w.result, go(R::Result(ok))));
        }
        let search = row![
            field(tr("Поиск"), &w.log_search, |s| go(R::Search(s))),
            field(tr("Контроллер ЧПУ"), &w.device, |s| go(
                R::Device(s)
            ))
            .width(176),
            field("DD.MM.YYYY", &w.date, |s| go(R::Date(s))).width(154)
        ]
        .spacing(9);
        let mut body = column![filters, search, line(LINE_COLOR)].spacing(10);
        if let Some(e) = &self.changes.journal_error {
            body = body.push(txt(e.as_str(), 13., RED))
        }
        let logs = workspace::records(&self.lib.history, &self.changes.rows);
        let q = w.log_search.trim().to_lowercase();
        let device = w.device.trim().to_lowercase();
        let filtered: Vec<_> = logs
            .iter()
            .filter(|(change, r)| {
                (w.log_kind == 0
                    || w.log_kind == 1 && r.transfer
                    || w.log_kind == 2 && change.is_some())
                    && w.result.is_none_or(|ok| ok == r.ok)
                    && w.source.is_none_or(|s| (s == MCP) == r.mcp)
                    && r.date.contains(w.date.trim())
                    && r.target.to_lowercase().contains(&device)
                    && format!("{} {}", r.title, r.detail)
                        .to_lowercase()
                        .contains(&q)
            })
            .collect();
        let pages = filtered.len().div_ceil(25).max(1);
        let page = w.log_page.min(pages - 1);
        let mut rows = Column::new().spacing(11);
        if filtered.is_empty() {
            rows = rows.push(txt(tr("Нет строк для показа"), 14., SUB))
        }
        for (_, r) in filtered.into_iter().skip(page * 25).take(25) {
            rows = rows
                .push(
                    row![
                        badge(if r.mcp { "MCP" } else { "GUI" }, VIOLET, TINT),
                        column![
                            bold(r.title.clone(), 14., if r.ok { GREEN } else { RED }),
                            txt(r.detail.clone(), 13., SUB)
                        ]
                        .spacing(5)
                        .width(Fill),
                        column![
                            txt(r.date.clone(), 12., SUB),
                            txt(r.target.clone(), 12., MUTED)
                        ]
                        .spacing(5)
                    ]
                    .spacing(10),
                )
                .push(line(LINE_COLOR))
        }
        body = body.push(list(rows).id("journal"));
        if pages > 1 {
            body = body.push(
                row![
                    space::horizontal(),
                    chip("←", false, go(R::LogPage(page.saturating_sub(1)))),
                    txt(format!("{} / {}", page + 1, pages), 13., SUB),
                    chip("→", false, go(R::LogPage((page + 1).min(pages - 1))))
                ]
                .spacing(12)
                .align_y(Center),
            )
        }
        container(body)
            .padding(16)
            .width(Fill)
            .height(Fill)
            .style(card)
            .into()
    }
}

pub(super) fn connection_help(model: Model) -> El<'static> {
    let mut col = column![bold(format!("{}   ·   GSKRM / Modbus", model), 14., INK)].spacing(9);
    for line in workspace::instructions(model, true) {
        col = col.push(txt(line, 13., SUB));
    }
    col.into()
}
