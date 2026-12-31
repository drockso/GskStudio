use super::*;
use crate::macros::{Event as E, Mode, ids, visible};
use iced::widget::column;
impl Studio {
    pub(super) fn macro_view(&self) -> El<'_> {
        let p = &self.macros;
        let mb = self.lib.macro_modbus;
        let msg = Msg::Macro;
        let range = p.range(mb);
        let port = if mb { 502 } else { 6000 };
        let protocol = row![
            action("GSKRM", "", !mb, msg(E::Protocol(false))),
            action("Modbus TCP", "", mb, msg(E::Protocol(true))),
            space::horizontal(),
            action(
                if p.guide {
                    tr("Закрыть")
                } else {
                    tr("Как включить")
                },
                "info",
                p.guide,
                msg(E::Guide)
            )
        ]
        .spacing(8)
        .align_y(Center);
        let filter = checkbox(p.hide_empty)
            .label(tr("Скрыть пустые"))
            .text_shaping(iced::advanced::text::Shaping::Advanced)
            .text_size(13)
            .size(16)
            .on_toggle(|v| Msg::Macro(E::Hide(v)));
        let mut scope = row![
            action(
                tr("Диапазон"),
                "",
                p.mode == Mode::Range,
                msg(E::Scope(Mode::Range))
            ),
            action(tr("Все"), "", p.mode == Mode::All, msg(E::Scope(Mode::All)))
        ]
        .spacing(7)
        .align_y(Center);
        if !mb {
            scope = scope.push(action(
                tr("Системные"),
                "",
                p.mode == Mode::System,
                msg(E::Scope(Mode::System)),
            ));
        }
        scope = scope.push(space::horizontal()).push(filter);
        let mut controls = Row::new().spacing(8).align_y(Center);
        let total = range.map(|(a, b)| ids(a, b).count()).unwrap_or_default();
        if p.busy {
            controls = controls
                .push(bold(
                    format!("{}  {} / {total}", tr("Чтение со стойки…"), p.partial.len()),
                    14.,
                    VIOLET,
                ))
                .push(space::horizontal())
                .push(action(tr("Отмена"), "x", false, msg(E::Cancel)));
        } else {
            if p.mode == Mode::Range {
                controls = controls
                    .push(bold("#", 14., VIOLET))
                    .push(
                        field("500", &p.from, |s| Msg::Macro(E::From(s)))
                            .width(88)
                            .on_submit(msg(E::Read))
                            .id("search"),
                    )
                    .push(txt("—", 14., SUB))
                    .push(
                        field("524", &p.to, |s| Msg::Macro(E::To(s)))
                            .width(88)
                            .on_submit(msg(E::Read)),
                    );
            } else if let Some((a, b)) = range {
                controls = controls.push(bold(format!("#{a} – #{b}   ·   {total}"), 14., VIOLET));
            }
            controls = controls.push(space::horizontal());
        }
        if !p.busy && range.is_some() {
            controls = controls.push(txt("F5", 12., SUB)).push(action(
                tr("Прочитать"),
                "refresh",
                true,
                msg(E::Read),
            ));
        }
        let status = row![
            icon("shield", 16., GREEN),
            bold(tr("Запись через GSKRM после подтверждения"), 12., GREEN),
            txt(format!("{}:{port}", self.lib.net[0]), 13., SUB).font(rows::MONO),
            space::horizontal()
        ]
        .spacing(9)
        .align_y(Center);
        let mut body = column![protocol, status, scope, controls].spacing(9);
        let mut content = Column::new().spacing(10).width(Fill);
        if range.is_none() || p.result.is_none() {
            content = content.push(txt(
                if mb {
                    tr("Общие #100–199, #500–999. Для системных выберите GSKRM.")
                } else {
                    tr("Общие #100–199, #500–999 и системные #1000–5325. Пропуски исключаются.")
                },
                13.,
                if range.is_none() { AMBER } else { SUB },
            ));
        }
        if p.guide {
            let guide = workspace_view::connection_help(self.lib.model);
            content = content.push(
                container(guide)
                    .width(Fill)
                    .padding(16)
                    .style(|_| panel(SOFT, 10., EDGE)),
            );
        }
        let result = match &p.result {
            Some(Err(e)) => {
                content = content.push(bold(format!("{} · {e}", tr("Ошибка чтения")), 14., RED));
                (!p.partial.is_empty())
                    .then(|| (format!("{} / {total}", p.partial.len()), &p.partial))
            }
            Some(Ok((title, data))) => Some((title.clone(), data)),
            None => None,
        };
        match result {
            Some((title, data)) => {
                let (first, last) = range.unwrap();
                let shown = ids(first, last)
                    .zip(data)
                    .filter(|(_, r)| match r {
                        Ok(v) => visible(*v, p.hide_empty),
                        Err(_) => true,
                    })
                    .collect::<Vec<_>>();
                content = content.push(
                    row![
                        bold(title, 13., GREEN),
                        txt(format!("{} / {}", shown.len(), data.len()), 13., SUB)
                    ]
                    .spacing(15)
                    .align_y(Center),
                );
                let mut table = Column::new().spacing(1).width(464);
                table = table
                    .push(
                        row![txt("#", 13., SUB).width(82), txt(tr("Значение"), 13., SUB)]
                            .padding([4, 10]),
                    )
                    .push(line(EDGE));
                if shown.is_empty() {
                    table = table.push(txt(tr("Нет строк для показа"), 14., SUB));
                }
                for (i, (id, v)) in shown.into_iter().enumerate() {
                    let (value, c) = match v {
                        Ok(Some(n)) => (n.to_string(), INK),
                        Ok(None) => (tr("Пусто").to_string(), MUTED),
                        Err(e) => (e.clone(), AMBER),
                    };
                    let mut cells = row![
                        bold(format!("#{id}"), 14., VIOLET).width(82),
                        txt(value, 15., c).font(rows::MONO).width(Fill)
                    ]
                    .align_y(Center);
                    if matches!(id,100..=199|500..=999) && !p.busy && v.is_ok() {
                        use gskrm::data::Kind::*;
                        for (title, k) in [
                            (tr("Изменить"), SetMacroValue),
                            (tr("Очистить"), SetMacroEmpty),
                        ] {
                            if k == SetMacroEmpty && matches!(v, Ok(None)) {
                                continue;
                            }
                            cells = cells.push(workspace_view::chip(
                                title,
                                false,
                                Msg::Workspace(Route::Setup(k, Some(id))),
                            ));
                        }
                    }
                    table = table.push(container(cells).padding([6, 10]).width(Fill).style(
                        move |_| {
                            panel(
                                if i % 2 == 0 { SOFT } else { WHITE },
                                5.,
                                Color::TRANSPARENT,
                            )
                        },
                    ));
                }
                content = content.push(table);
            }
            None if p.result.is_none() && !p.busy && !p.guide && range.is_some() => {
                content = content.push(
                    container(
                        column![
                            icon("code", 30., VIOLET),
                            bold(tr("Чтение со стойки"), 18., INK),
                            txt(
                                tr("Выберите диапазон и нажмите «Прочитать» или F5."),
                                14.,
                                SUB
                            )
                        ]
                        .align_x(Center)
                        .spacing(10),
                    )
                    .center_x(Fill)
                    .padding(32),
                );
            }
            _ => (),
        }
        body = body.push(line(EDGE)).push(list(content).id("macro-table"));
        container(body.width(Fill).height(Fill))
            .width(Fill)
            .height(Fill)
            .padding(18)
            .style(card)
            .into()
    }
}
