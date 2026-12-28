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
                action(
                    if d.guide {
                        tr("Закрыть")
                    } else {
                        tr("Справочник параметров")
                    },
                    "",
                    d.guide,
                    Msg::Nc(E::Guide(!d.guide))
                ),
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
        if d.guide {
            let q = d
                .guide_query
                .trim()
                .trim_start_matches('№')
                .trim()
                .to_lowercase();
            let found = crate::nc::notes()
                .filter(|_| !d.guide_mdi)
                .chain(crate::nc::mdi_notes().filter(|_| d.guide_mdi))
                .filter(|n| {
                    q.is_empty()
                        || n.address.to_lowercase().contains(&q)
                        || format!(
                            "{} {} {} {}",
                            n.number,
                            n.code,
                            n.bit.map(|b| format!("b{b}")).unwrap_or_default(),
                            n.text
                        )
                        .to_lowercase()
                        .contains(&q)
                })
                .collect::<Vec<_>>();
            let pages = found.len().div_ceil(PAGE).max(1);
            let mut menu = Row::new().spacing(10).align_y(Center);
            for (mdi, name) in [(true, "980MDi"), (false, "980MDc")] {
                menu = menu.push(action(
                    name,
                    "",
                    mdi == d.guide_mdi,
                    Msg::Nc(E::GuideModel(mdi)),
                ));
            }
            menu = menu.push(txt(
                if d.guide_mdi {
                    "980MDi · PRMV 1/6"
                } else {
                    "980MDc · PRMV 1/4"
                },
                12.,
                SUB,
            ));
            body = body.push(menu).push(
                field(
                    tr("Номер, код или описание"),
                    &d.guide_query,
                    |q| Msg::Nc(E::GuideQuery(q)),
                )
                .id("search"),
            );
            let mut items = Column::new().spacing(2);
            for n in found.iter().skip(d.guide_page * PAGE).take(PAGE) {
                let id = match n.bit {
                    Some(b) => format!("№{}  b{b}", n.number),
                    None => format!("№{}", n.number),
                };
                let mut cells = row![
                    bold(id, 13., VIOLET).width(92),
                    txt(if n.code == "-" { "" } else { n.code }, 12., SUB)
                        .font(rows::MONO)
                        .width(144),
                    txt(n.text, 14., INK).width(Fill)
                ]
                .spacing(10)
                .align_y(Center);
                if d.guide_mdi {
                    if n.address != "-" {
                        cells = cells.push(bold(format!("≈ {}", n.address), 12., VIOLET).width(72))
                    } else {
                        cells = cells.push(txt("", 12., SUB).width(72))
                    }
                }
                items = items
                    .push(container(cells).padding([10, 8]))
                    .push(line(LINE_COLOR));
            }
            if found.is_empty() {
                items = items.push(txt(tr("Нет строк для показа"), 14., SUB));
            }
            let mut footer = row![
                txt(format!("{} · {}", tr("Строки"), found.len()), 12., SUB),
                space::horizontal()
            ]
            .spacing(10)
            .align_y(Center);
            if d.guide_page > 0 {
                footer = footer.push(action(
                    "‹",
                    "",
                    false,
                    Msg::Nc(E::GuidePage(d.guide_page - 1)),
                ));
            }
            footer = footer.push(txt(format!("{} / {pages}", d.guide_page + 1), 13., INK));
            if d.guide_page + 1 < pages {
                footer = footer.push(action(
                    "›",
                    "",
                    false,
                    Msg::Nc(E::GuidePage(d.guide_page + 1)),
                ));
            }
            body = body.push(list(items).id("nc-table")).push(footer);
        } else if d.history.is_empty() && d.local.is_none() {
            body=body.push(empty("box",tr("Снимок данных ЧПУ"),
                tr("Сохраните параметры и коррекции на ПК. Для чтения со стойки откройте «Макропеременные»."),
                action(tr("Открыть файл"),"open",false,Msg::Nc(E::Open)).into()));
        } else {
            let mut snapshots = Row::new().align_y(Center).spacing(10);
            if !d.history.is_empty() {
                snapshots = snapshots.push(
                    pick_list(d.history.as_slice(), d.selected.as_ref(), |s| {
                        Msg::Nc(E::Select(s))
                    })
                    .style(pick_style)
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
                    .style(pick_style)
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
                let params = !d.raw && d.current.len() == 25048 && d.current.starts_with(b"PRMV");
                let tool = !d.raw && d.current.starts_with(b"TSET");
                let pitch = !d.raw && d.current.starts_with(b"WRM1");
                let extended = params && d.current[6] == 6;
                if params || tool || pitch {
                    if !comparing {
                        tools = tools.push(
                            iced::widget::checkbox(d.nonzero)
                                .label(tr("Скрыть нули"))
                                .size(16)
                                .text_size(13)
                                .on_toggle(|v| Msg::Nc(E::Nonzero(v))),
                        );
                    }
                    let tag = if params {
                        format!("PRMV 1/{}", d.current[6])
                    } else if tool {
                        "TSET".into()
                    } else {
                        "WRM1".into()
                    };
                    tools = tools.push(badge(format!("{tag} · CRC32 ✓"), GREEN, color!(0xeaf8f1)));
                }
                body = body.push(tools);
                if extended {
                    let mut groups = Row::new().spacing(5);
                    for (i, key) in crate::nc::GROUPS.iter().enumerate() {
                        let active = d.group == i;
                        let title = match i {
                            0 => tr("Все группы"),
                            1 | 2 => tr("Оси"),
                            3 => tr("Числа"),
                            4 => tr("Биты"),
                            _ => tr("Шпиндели"),
                        };
                        let fg = if active { VIOLET } else { SUB };
                        groups = groups.push(
                            button(bold(format!("{title} {key}"), 12., fg))
                                .padding([6, 8])
                                .style(btn(
                                    if active { TINT } else { SOFT },
                                    TINT,
                                    LINE_COLOR,
                                    fg,
                                    7.,
                                ))
                                .on_press(Msg::Nc(E::Group(i))),
                        );
                    }
                    groups = groups.push(
                        iced::widget::checkbox(d.labelled)
                            .label(tr("Только с описанием"))
                            .size(16)
                            .text_size(13)
                            .on_toggle(|v| Msg::Nc(E::Labelled(v))),
                    );
                    body = body.push(groups.align_y(Center).wrap());
                    body = body.push(txt(
                        tr("≈ Предполагаемый номер параметра 980MDi. Сверьте его с панелью ЧПУ."),
                        12.,
                        SUB,
                    ));
                }
                let axes = if params {
                    let start = 48 + 5500 + 24 * if extended { 38 } else { 27 };
                    d.current[start..start + 24]
                        .chunks_exact(4)
                        .enumerate()
                        .map(|(i, x)| {
                            let n = u32::from_le_bytes(x.try_into().unwrap());
                            if (65..=90).contains(&n) {
                                (n as u8 as char).to_string()
                            } else {
                                format!("A{}", i + 1)
                            }
                        })
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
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
                if tool {
                    for title in [tr("Коррекция"), tr("Износ")] {
                        for key in ["H", "D"] {
                            head = head.push(bold(format!("{title} {key}"), 12., SUB).width(Fill));
                        }
                    }
                } else {
                    if comparing {
                        head = head.push(bold(tr("Было"), 12., SUB).width(Fill))
                    }
                    head = head.push(
                        bold(
                            if comparing {
                                tr("В выбранном файле")
                            } else if pitch {
                                tr("Компенсация шага")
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
                }
                body = body.push(
                    container(head.spacing(8))
                        .padding([7, 10])
                        .style(fill(SOFT, 6.)),
                );
                let mut lines = Column::new().spacing(1);
                for e in entries {
                    let mut line_row = row![bold(e.id.clone(), 13., VIOLET).width(72)].spacing(8);
                    if tool {
                        let before = e.old.split('\t').collect::<Vec<_>>();
                        let after = e.value.split('\t').collect::<Vec<_>>();
                        for i in 0..4 {
                            let now = after.get(i).copied().unwrap_or("—");
                            let old = before.get(i).copied().unwrap_or("—");
                            let changed = comparing && old != now;
                            let mut cell = Column::new().width(Fill).spacing(3);
                            if changed {
                                cell = cell.push(txt(format!("{}  {old}", tr("Было")), 11., SUB));
                            }
                            cell = cell.push(
                                txt(
                                    now.to_owned(),
                                    13.,
                                    if changed {
                                        GREEN
                                    } else if now.parse::<f64>() == Ok(0.) {
                                        SUB
                                    } else {
                                        INK
                                    },
                                )
                                .font(rows::MONO),
                            );
                            line_row = line_row.push(cell);
                        }
                    } else {
                        let val = |v: &str, c| -> El<'_> {
                            let parts = v.split("  ").collect::<Vec<_>>();
                            if params && matches!(parts.len(), 3 | 6) {
                                let mut group = Row::new().spacing(3).width(Fill);
                                for (i, x) in parts.iter().enumerate() {
                                    let key = if parts.len() == 6 {
                                        axes[i].clone()
                                    } else {
                                        format!("S{}", i + 1)
                                    };
                                    let text = if e.id == "AW038" || e.id == "225" {
                                        x.parse::<u32>()
                                            .ok()
                                            .and_then(char::from_u32)
                                            .filter(char::is_ascii_uppercase)
                                            .map(|ch| format!("{ch} ({x})"))
                                            .unwrap_or_else(|| x.to_string())
                                    } else {
                                        x.to_string()
                                    };
                                    group = group.push(
                                        container(
                                            column![
                                                bold(key, 11., VIOLET),
                                                txt(text, 12., c).font(rows::MONO)
                                            ]
                                            .spacing(2),
                                        )
                                        .padding(4)
                                        .width(Fill)
                                        .style(fill(SOFT, 5.)),
                                    );
                                }
                                group.into()
                            } else if params
                                && v.len() == 8
                                && v.bytes().all(|n| matches!(n, b'0' | b'1'))
                                && (e.id.starts_with('B') || e.label.starts_with('b'))
                            {
                                let mut bits = Row::new().spacing(4).width(Fill);
                                for (i, ch) in v.chars().enumerate() {
                                    let on = ch == '1';
                                    bits = bits.push(
                                        container(column![
                                            txt(format!("b{}", 7 - i), 10., SUB),
                                            bold(
                                                ch.to_string(),
                                                13.,
                                                if on { VIOLET } else { SUB }
                                            )
                                        ])
                                        .padding(4)
                                        .style(fill(if on { TINT } else { SOFT }, 5.)),
                                    );
                                }
                                bits.into()
                            } else {
                                txt(
                                    if v.is_empty() {
                                        "—".to_owned()
                                    } else {
                                        v.to_owned()
                                    },
                                    13.,
                                    c,
                                )
                                .font(rows::MONO)
                                .width(Fill)
                                .into()
                            }
                        };
                        if comparing {
                            line_row = line_row.push(val(&e.old, SUB));
                        }
                        line_row =
                            line_row.push(val(&e.value, if comparing { GREEN } else { INK }));
                    }
                    let mut info = column![line_row].spacing(4);
                    if !e.label.is_empty() {
                        info = info.push(txt(e.label, 13., INK));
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
                            } else if d.kind == 3
                                && !d.raw
                                && d.current.len() == 4000
                                && d.current.iter().all(|&b| b == 0)
                            {
                                tr("В файле макропеременных все байты равны нулю.")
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
