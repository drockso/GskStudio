use super::*;
use crate::nc::{Event as E, PAGE};
use iced::widget::{column, pick_list};

impl Studio {
    pub(super) fn nc_view(&self) -> El<'_> {
        let d = &self.nc;
        let mut body = column![
            row![
                icon("shield", 17., GREEN),
                bold(tr("Только чтение"), 12., GREEN),
                txt(
                    format!(
                        "{}:{}  {}",
                        self.lib.net[0],
                        self.lib.net[1],
                        if self.lib.model == Model::Unselected {
                            "—"
                        } else {
                            "/user/NCDATA"
                        }
                    ),
                    12.,
                    SUB
                )
                .font(rows::MONO),
                space::horizontal(),
                small(
                    "settings",
                    tr("Настройки"),
                    Msg::Modal(Dialog::Settings),
                    false
                )
            ]
            .spacing(9)
            .align_y(Center)
        ]
        .spacing(12);
        if d.history.is_empty() && d.local.is_none() {
            body=body.push(empty("box",tr("Снимок данных ЧПУ"),
                tr("Сохраните параметры и коррекции на ПК. Макропеременные доступны, если ЧПУ отдаёт MACRO.MCO."),
                action(tr("Открыть файл"),"open",false,Msg::Nc(E::Open)).into()));
        } else {
            let mut snapshots = Row::new().align_y(Center).spacing(10);
            if !d.history.is_empty() {
                snapshots = snapshots.push(
                    pick_list(d.history.as_slice(), d.selected.as_ref(), |s| {
                        Msg::Nc(E::Select(s))
                    })
                    .placeholder(tr("Снимки"))
                    .text_size(13)
                    .padding(9)
                    .width(Fill),
                );
            }
            if let Some(path) = &d.local {
                snapshots = snapshots.push(bold(short(&basename(path), 22), 13., VIOLET))
            }
            let choices: Vec<_> = d
                .history
                .iter()
                .filter(|s| Some(*s) != d.selected.as_ref())
                .cloned()
                .collect();
            if !choices.is_empty() && !d.current.is_empty() {
                snapshots = snapshots.push(icon("compare", 17., SUB)).push(
                    pick_list(choices, d.compare.as_ref(), |s| {
                        Msg::Nc(E::Compare(Some(s)))
                    })
                    .placeholder(tr("Сравнить"))
                    .text_size(13)
                    .padding(9)
                    .width(Fill),
                );
                if d.compare.is_some() {
                    snapshots =
                        snapshots.push(small("x", tr("Закрыть"), Msg::Nc(E::Compare(None)), false))
                }
            }
            body = body.push(snapshots);
            let labels = [
                tr("Параметры"),
                tr("Инструмент"),
                tr("Шаг винта"),
                if self.lib.model == Model::Ttc && d.local.is_none() {
                    tr("Инструмент")
                } else {
                    tr("Переменные")
                },
            ];
            let mut tabs = Row::new().spacing(6);
            let files = if d.local.is_some() {
                Model::Mdc.files()
            } else {
                self.lib.model.files()
            };
            for (i, name) in files.iter().enumerate() {
                if d.local.is_some() && d.kind != i {
                    continue;
                }
                let on = i == d.kind;
                let fg = if on {
                    VIOLET
                } else if d.availability[i] {
                    INK
                } else {
                    MUTED
                };
                let bg = if on { TINT } else { SOFT };
                tabs = tabs.push(
                    button(
                        column![
                            bold(labels[i], 12.5, fg),
                            txt(*name, 11.5, fg).font(rows::MONO)
                        ]
                        .spacing(4),
                    )
                    .width(Fill)
                    .padding(10)
                    .style(btn(bg, TINT, if on { LILAC } else { LINE_COLOR }, fg, 9.))
                    .on_press(Msg::Nc(E::Kind(i))),
                );
            }
            body = body.push(tabs);
            if d.current.is_empty() {
                body = body.push(center(txt(
                    tr("В выбранной копии нет этого файла"),
                    14.,
                    SUB,
                )));
            } else {
                let comparing = !d.previous.is_empty();
                let (count, entries) = d.filtered();
                let mut tools = row![
                    field(tr("Поиск по списку"), &d.query, |q| Msg::Nc(
                        E::Query(q)
                    ))
                    .id("search"),
                    txt(library::size(d.current.len() as u64), 12., SUB),
                    action("HEX", "code", d.raw, Msg::Nc(E::Raw(!d.raw)))
                ]
                .align_y(Center)
                .spacing(10);
                if d.kind == 0 && !d.raw {
                    tools = tools.push(badge(
                        format!(
                            "{} · CRC32 ✓",
                            if self.lib.model == Model::Mdi {
                                "980MDi"
                            } else {
                                "980MDc"
                            }
                        ),
                        GREEN,
                        color!(0xeaf8f1),
                    ))
                }
                body = body.push(tools);
                if !d.warning.is_empty() {
                    body = body.push(txt(
                        format!(
                            "{}  ·  {}",
                            d.warning,
                            if d.raw {
                                tr("Показаны байты файла")
                            } else {
                                "HEX"
                            }
                        ),
                        12.,
                        AMBER,
                    ));
                }
                let mut head = row![bold(if d.raw { "HEX" } else { "№" }, 12., SUB).width(72)];
                if comparing {
                    head = head.push(bold(tr("Было"), 12., SUB).width(Fill))
                }
                head = head.push(
                    bold(
                        if comparing {
                            tr("В выбранном файле")
                        } else if d.kind == 0 && !d.raw {
                            tr("Значение без пересчёта единиц")
                        } else {
                            tr("Значение")
                        },
                        12.,
                        SUB,
                    )
                    .width(Fill),
                );
                body = body.push(
                    container(head.spacing(8))
                        .padding([7, 10])
                        .style(fill(SOFT, 6.)),
                );
                let mut lines = Column::new().spacing(1);
                for e in entries {
                    let val = |v: String, c| {
                        txt(if v.is_empty() { "—".to_string() } else { v }, 13., c)
                            .font(rows::MONO)
                            .width(Fill)
                    };
                    let mut line_row = row![bold(e.id, 13., VIOLET).width(72)].spacing(8);
                    if comparing {
                        line_row = line_row.push(val(e.old, SUB))
                    }
                    line_row = line_row.push(val(e.value, if comparing { GREEN } else { INK }));
                    let mut info = column![line_row].spacing(4);
                    if !e.label.is_empty() {
                        info = info.push(txt(e.label, 12., SUB))
                    }
                    lines = lines
                        .push(container(info).padding([9, 10]))
                        .push(line(LINE_COLOR));
                }
                if count == 0 {
                    lines = lines.push(
                        container(txt(
                            if comparing && d.current == d.previous {
                                tr("Файлы совпадают")
                            } else {
                                tr("Нет строк для показа")
                            },
                            14.,
                            SUB,
                        ))
                        .padding(18),
                    )
                }
                let pages = count.div_ceil(PAGE).max(1);
                let mut footer = row![
                    txt(
                        format!(
                            "{} · {count}",
                            if comparing {
                                tr("Изменения")
                            } else {
                                tr("Строки")
                            }
                        ),
                        12.,
                        SUB
                    ),
                    space::horizontal()
                ]
                .spacing(10)
                .align_y(Center);
                if d.page > 0 {
                    footer = footer.push(action("‹", "", false, Msg::Nc(E::Page(d.page - 1))))
                }
                footer = footer.push(txt(format!("{} / {pages}", d.page + 1), 13., INK));
                if d.page + 1 < pages {
                    footer = footer.push(action("›", "", false, Msg::Nc(E::Page(d.page + 1))))
                }
                body = body.push(list(lines).id("nc-table")).push(footer)
            }
        }
        container(body.width(Fill).height(Fill))
            .width(Fill)
            .height(Fill)
            .padding(16)
            .style(card)
            .into()
    }
}
