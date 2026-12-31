use super::*;
use crate::{
    changes::{Event as E, Origin, Scope, Status},
    gskrm::data::Kind,
};
use Msg::Changes as edit;
use iced::widget::{column, pick_list};

#[derive(Clone, Copy, PartialEq, Eq)]
struct AxisSlot(u8, Option<char>);

impl std::fmt::Display for AxisSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)?;
        if let Some(name) = self.1 {
            write!(f, "   ·   {} {name}", tr("Ось"))?;
        }
        Ok(())
    }
}

fn label(kind: Kind) -> &'static str {
    use Kind::*;
    tr(match kind {
        SetMacroValue => "Записать переменную",
        SetMacroEmpty => "Очистить переменную",
        SetParamValue => "Параметр ЧПУ",
        SetParamBitValue => "Бит параметра",
        SetToolOffsetL => "Длина инструмента",
        SetToolOffsetR => "Радиус инструмента",
        SetToolAbrL => "Износ по длине",
        SetToolAbrR => "Износ по радиусу",
        SetWormOffset => "Компенсация шага",
    })
}
fn status_color(status: Status) -> Color {
    match status {
        Status::Verified => GREEN,
        Status::Blocked | Status::Pending => AMBER,
        _ => RED,
    }
}
fn tab<'a>(s: &'static str, on: bool, e: E) -> Button<'a, Msg> {
    button(bold(s, 12., if on { VIOLET } else { SUB }))
        .padding([7, 10])
        .style(btn(
            if on { TINT } else { WHITE },
            SOFT,
            if on { TINT } else { EDGE },
            INK,
            8.,
        ))
        .on_press(edit(e))
}
fn input<'a>(title: &'static str, hint: &str, v: &'a str, msg: fn(String) -> E) -> Column<'a, Msg> {
    column![
        txt(tr(title), 12., SUB),
        field(hint, v, move |s| edit(msg(s)))
            .padding(9)
            .on_submit(edit(E::Read))
    ]
    .spacing(5)
    .width(Fill)
}
impl Studio {
    fn parameter_picker(&self) -> El<'_> {
        let p = &self.changes;
        let model = self.lib.model;
        let selected = p.index.trim().trim_start_matches('#').parse::<u16>().ok();
        let toggle = button(
            row![
                icon(
                    if p.parameters_hidden { "right" } else { "down" },
                    15.,
                    VIOLET
                ),
                bold(tr("Справочник параметров"), 12., INK),
                txt(model.name(), 12., SUB)
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([6, 4])
        .style(btn(Color::TRANSPARENT, TINT, Color::TRANSPARENT, INK, 6.))
        .on_press(edit(E::ToggleParameters));

        if p.parameters_hidden {
            let mut summary = column![toggle].spacing(4);
            if let Some(number) = selected
                && let Some(n) =
                    crate::nc::guide_notes(model).find(|n| {
                        n.number.parse::<u16>() == Ok(number)
                            && (n.bit.is_none() || n.bit == p.bit.parse().ok().or(p.hint_bit))
                    })
            {
                summary = summary.push(txt(n.text, 13., SUB));
            }
            return summary.into();
        }

        let found = p.parameters(model);
        let mut header = row![
            toggle,
            field(
                tr("Номер, код или описание"),
                &p.parameter_query,
                |q| edit(E::ParameterQuery(q))
            )
            .size(13)
            .padding(7)
            .width(Fill),
        ]
        .spacing(6)
        .align_y(Center);
        if !p.parameter_query.is_empty() {
            header = header.push(small(
                "x",
                tr("Очистить"),
                edit(E::ParameterQuery(String::new())),
                false,
            ));
        }
        header = header.push(badge(found.len().to_string(), VIOLET, TINT));

        let mut items = Column::new()
            .spacing(2)
            .width(Fill)
            .padding(iced::Padding::default().right(8));
        if found.is_empty() {
            items = items.push(container(txt(tr("Нет совпадений"), 13., SUB)).padding(10));
        }
        for (i, n) in found.into_iter().enumerate() {
            let active = selected.is_some() && selected == n.number.parse::<u16>().ok()
                && (n.bit.is_none() || n.bit == p.bit.parse().ok().or(p.hint_bit));
            let id = n.bit.map_or_else(|| n.number.to_owned(), |b| format!("{}.{}", n.number, b));
            let mut details = column![].spacing(2).width(Fill);
            if n.code != "-" {
                details = details.push(bold(n.code, 12., SUB));
            }
            details = details.push(txt(n.text, 13., INK).width(Fill));
            let mut cells = row![bold(id, 13., VIOLET).font(rows::MONO).width(56), details]
                .align_y(Center).spacing(8);
            if !n.scope.is_empty() {
                cells = cells.push(badge(n.scope_label(), VIOLET, TINT));
            }
            items = items.push(
                button(cells)
                .width(Fill)
                .padding([7, 9])
                .style(btn(
                    if active {
                        TINT
                    } else if i % 2 == 0 {
                        SOFT
                    } else {
                        WHITE
                    },
                    TINT,
                    if active { LILAC } else { Color::TRANSPARENT },
                    INK,
                    7.,
                ))
                .on_press_maybe((!active).then_some(edit(E::PickParameter(n.number, n.bit)))),
            );
        }
        container(
            column![
                header,
                line(LINE_COLOR),
                list(items)
                    .id("change-parameters")
                    .height((self.height * 0.21).clamp(124., 236.))
            ]
            .spacing(6),
        )
        .width(Fill)
        .padding(8)
        .style(|_| panel(WHITE, 10., EDGE))
        .into()
    }

    pub(super) fn changes_view(&self) -> El<'_> {
        let p = &self.changes;
        let k = p.kind;
        let mut choices = Column::new().spacing(3);
        let scope = p.scope();
        let manual = scope == Scope::Manual;
        let parameter = if k.parameter() {
            Kind::SetParamValue
        } else {
            k
        };
        for kind in Kind::ALL {
            if kind == Kind::SetParamBitValue {
                continue;
            }
            if matches!(
                kind,
                Kind::SetParamValue | Kind::SetToolOffsetL | Kind::SetWormOffset
            ) {
                choices = choices.push(line(LINE_COLOR));
            }
            let active = kind == parameter;
            let color = if active { VIOLET } else { INK };
            let glyph = if kind.variable() {
                "macro"
            } else if kind.parameter() {
                "settings"
            } else if kind.column().is_some() {
                "spindle"
            } else {
                "axes"
            };
            choices = choices.push(
                button(
                    row![
                        icon(glyph, 16., if active { VIOLET } else { SUB }),
                        txt(label(kind), 13., color)
                            .font(menu_font(active))
                            .width(Fill)
                    ]
                    .align_y(Center)
                    .spacing(10),
                )
                .width(Fill)
                .padding([9, 10])
                .style(btn(
                    if active { TINT } else { WHITE },
                    SOFT,
                    Color::TRANSPARENT,
                    color,
                    8.,
                ))
                .on_press(edit(E::Kind(kind))),
            );
        }
        let menu = container(choices)
            .width(if self.width < 1180. { 223. } else { 249. })
            .padding(10)
            .style(card);
        let mut form = column![
            row![
                bold(label(parameter), 17., INK).width(Fill),
                badge(
                    if !k.parameter() {
                        format!("{k:?}")
                    } else if manual && !p.manual_mode {
                        tr("Выберите тип параметра").into()
                    } else if k == Kind::SetParamBitValue {
                        tr("Битовый").into()
                    } else {
                        tr("Числовой").into()
                    },
                    VIOLET,
                    TINT
                )
            ]
            .align_y(Center)
            .spacing(8),
            row![
                icon("cnc", 17., SUB),
                txt(
                    format!(
                        "{}   ·   {}:6000   ·   GSKRM",
                        p.sample
                            .as_ref()
                            .map_or(self.lib.model.name(), |s| s.model.as_str()),
                        self.lib.net[0]
                    ),
                    13.,
                    SUB
                )
            ]
            .spacing(8)
            .align_y(Center),
            line(LINE_COLOR)
        ]
        .spacing(12);
        if let Some(review) = &p.review {
            let change = review.change;
            let number = change.target.address();
            form = form.push(bold(tr("Подтверждение записи"), 16., INK));
            if change.target.bit.is_some() {
                form = form.push(txt(
                    format!(
                        "{}   {} → {}",
                        tr("Значение параметра целиком"),
                        review.sample.raw,
                        change.expected()
                    ),
                    13.,
                    SUB,
                ));
            }
            if k.column().is_some() {
                form = form.push(txt(
                    tr("Запись коррекций H/D не проверена на реальном станке."),
                    13.,
                    AMBER,
                ));
            }
            form = form
                .push(
                    container(
                        row![
                            bold(number, 16., WHITE).font(rows::MONO),
                            bold(change.before.to_string(), 17., PALE).font(rows::MONO),
                            icon("right", 18., LILAC),
                            bold(change.after.to_string(), 17., WHITE).font(rows::MONO)
                        ]
                        .spacing(12)
                        .align_y(Center),
                    )
                    .width(Fill)
                    .padding(18)
                    .style(fill(NIGHT, 11.)),
                )
                .push(txt(
                    tr("Проверьте адрес и значение. Изменение повлияет на работу станка."),
                    14.,
                    AMBER,
                ))
                .push(
                    row![
                        action(tr("Отмена"), "", false, edit(E::Cancel)),
                        space::horizontal(),
                        action_button(tr("Записать"), "save", edit(E::Confirm), true)
                    ]
                    .align_y(Center)
                    .spacing(8),
                );
        } else {
            let mut fields = row![input("Номер", "", &p.index, E::Index)]
                .align_y(iced::Bottom)
                .spacing(10);
            if k.parameter() && scope.indexed() && !p.index.trim().is_empty() {
                let slots: Vec<_> = p
                    .axis_names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        AxisSlot(i as u8, if scope == Scope::Spindle { None } else { *name })
                    })
                    .collect();
                let selected = slots.get(p.axis as usize).copied();
                fields = fields.push(
                    column![
                        txt(
                            match scope {
                                Scope::Axis => tr("Ось"),
                                Scope::Spindle => tr("Шпиндель"),
                                _ => tr("Ось / шпиндель"),
                            },
                            12.,
                            SUB
                        ),
                        pick_list(slots, selected, |slot| edit(E::Axis(slot.0)))
                            .style(pick_style)
                            .menu_style(pick_menu)
                            .font(ui_font())
                            .text_size(14)
                            .padding(9)
                            .width(Fill)
                    ]
                    .spacing(5)
                    .width(Fill),
                );
            }

            form = form.push(
                fields.push(
                    action(tr("Прочитать"), "refresh", false, edit(E::Read))
                        .on_press_maybe(p.read_target().is_ok().then_some(edit(E::Read))),
                ),
            );
            if k.parameter() {
                if !p.index.trim().is_empty() {
                    let mut options = row![
                        tab(tr("Авто"), !p.manual_mode, E::ParameterMode(None)),
                        tab(
                            tr("Числовой"),
                            p.manual_mode && k == Kind::SetParamValue,
                            E::ParameterMode(Some(Kind::SetParamValue))
                        ),
                        tab(
                            tr("Битовый"),
                            p.manual_mode && k == Kind::SetParamBitValue,
                            E::ParameterMode(Some(Kind::SetParamBitValue))
                        )
                    ]
                    .align_y(Center)
                    .spacing(5);
                    if manual || scope == Scope::Axis {
                        options = options.push(space::horizontal()).push(small(
                            "axes",
                            tr("Имена осей"),
                            edit(E::LoadAxes),
                            false,
                        ));
                    }
                    if scope == Scope::Channel {
                        options = options.push(badge(format!("{} 0", tr("Канал")), VIOLET, TINT));
                    }
                    form = form.push(options);
                    if manual {
                        form = form.push(txt(tr("Общий параметр — 0. Для шпинделя используйте номер без учёта буквы."),12.,SUB));
                    }
                }
                form = form.push(self.parameter_picker());
            } else {
                let hint = if k.variable() {
                    "#100–199   /   #500–999"
                } else if k.column().is_some() {
                    "H / D   ·   FLOAT32"
                } else {
                    tr("Значение без пересчёта единиц")
                };
                form = form.push(txt(hint, 12., SUB));
            }
            let current = p
                .sample
                .as_ref()
                .map(|s| s.raw.to_string())
                .unwrap_or("—".into());
            let readout = row![
                txt(tr("Текущее значение"), 13., SUB),
                bold(current, 17., INK).font(rows::MONO)
            ]
            .spacing(8)
            .align_y(Center);
            form = form.push(
                container(readout)
                    .padding([10, 14])
                    .style(fill(SOFT, 10.))
                    .width(Fill),
            );
            let mut next = Row::new().spacing(10).align_y(Center);
            if k.parameter() && manual && !p.manual_mode {
                next = next.push(txt(tr("Выберите тип параметра"), 13., SUB).width(Fill));
            } else if k == Kind::SetMacroEmpty {
                next = next
                    .push(bold(format!("∅  {}", tr("Пусто")), 14., AMBER))
                    .push(space::horizontal());
            } else if k == Kind::SetParamBitValue {
                let byte = p.sample.as_ref().and_then(|s| match s.raw {
                    crate::gskrm::data::Scalar::Integer(v) => Some(v as u8),
                    _ => None,
                });
                let mut bits = Row::new().spacing(5);
                for b in (0..8).rev() {
                    let active = p.bit == b.to_string();
                    let hint = p.hint_bit == Some(b) && p.bit.is_empty();
                    let color = if active || hint { VIOLET } else { INK };
                    let val = if active {
                        p.value.clone()
                    } else {
                        byte.map_or("—".to_owned(), |v| ((v >> b) & 1).to_string())
                    };
                    bits = bits.push(
                        button(
                            column![
                                txt(format!("#{b}"), 11., SUB),
                                bold(val, 16., color).font(rows::MONO)
                            ]
                            .align_x(Center)
                            .spacing(3)
                            .width(Fill),
                        )
                        .width(Fill)
                        .padding([6, 1])
                        .style(btn(
                            if active { TINT } else { WHITE },
                            SOFT,
                            if active || hint { VIOLET } else { EDGE },
                            color,
                            8.,
                        ))
                        .on_press_maybe(byte.map(|_| edit(E::Bit(b.to_string())))),
                    );
                }
                form = form.push(bits);
                if p.bit.is_empty() {
                    next = next
                        .push(txt(tr("Выберите бит для изменения"), 13., SUB))
                        .push(space::horizontal());
                } else {
                    next = next
                        .push(txt(
                            format!("{} {} · {}", tr("Бит"), p.bit, tr("Новое значение")),
                            13.,
                            SUB,
                        ))
                        .push(bold(p.value.as_str(), 16., VIOLET))
                        .push(space::horizontal());
                }
            } else {
                next = next.push(
                    field(tr("Новое значение"), &p.value, |s| {
                        edit(E::Value(s))
                    })
                    .on_submit(edit(E::Review))
                    .width(Fill),
                );
            }
            let ready =
                p.sample.is_some() && (k == Kind::SetMacroEmpty || !p.value.trim().is_empty());
            form = form.push(
                next.push(
                    action(tr("Проверить"), "right", true, edit(E::Review))
                        .on_press_maybe(ready.then_some(edit(E::Review))),
                ),
            );
            form = form.push(
                row![
                    icon("shield", 15., AMBER),
                    txt(tr("Требуется STOP без аварий"), 12., AMBER)
                ]
                .spacing(7)
                .align_y(Center),
            );
        }
        if let Some(result) = &p.result {
            let (s, c) = match result {
                Ok(s) => (s, GREEN),
                Err(e) => (e, RED),
            };
            form = form.push(bold(s.as_str(), 13., c));
        }
        let controls = row![menu, container(form).padding(18).width(Fill).style(card)].spacing(14);
        let mut journal = column![
            row![
                bold(tr("Журнал изменений"), 16., INK),
                space::horizontal(),
                tab(tr("Все"), p.filter.is_none(), E::Filter(None)),
                tab(
                    "GUI",
                    p.filter == Some(Origin::GUI),
                    E::Filter(Some(Origin::GUI))
                ),
                tab(
                    "MCP",
                    p.filter == Some(Origin::MCP),
                    E::Filter(Some(Origin::MCP))
                ),
                small("refresh", tr("Обновить"), edit(E::Refresh), false)
            ]
            .align_y(Center)
            .spacing(6),
            line(LINE_COLOR)
        ]
        .spacing(9);
        let rows: Vec<_> = p
            .rows
            .iter()
            .filter(|r| p.filter.is_none_or(|f| r.source == f))
            .collect();
        let pages = rows.len().div_ceil(20).max(1);
        let page = p.page.min(pages - 1);
        if let Some(e) = &p.journal_error {
            journal = journal.push(txt(e.as_str(), 13., RED))
        }
        if rows.is_empty() {
            journal = journal.push(txt(tr("Здесь появятся записи из Studio и MCP."), 13., SUB))
        }
        for r in rows.iter().skip(20 * page).take(20) {
            let mut info = column![
                row![
                    badge(
                        format!("{:?}", r.source),
                        if r.source == Origin::GUI {
                            VIOLET
                        } else {
                            GREEN
                        },
                        SOFT
                    ),
                    bold(
                        format!("{}  ·  {}", label(r.target.kind), r.target.address()),
                        13.,
                        INK
                    )
                    .width(iced::Length::Fixed(245.)),
                    bold(format!("{} → {}", r.before, r.requested), 13., INK)
                        .font(rows::MONO)
                        .width(Fill),
                    bold(r.status.title(), 12., status_color(r.status))
                ]
                .spacing(12)
                .align_y(Center),
                txt(
                    format!(
                        "{}   ·   {}   ·   {}   ·   {:?}",
                        r.time.get(..19).unwrap_or(&r.time).replace('T', " "),
                        r.ip,
                        r.model,
                        r.target.kind
                    ),
                    12.,
                    SUB
                )
            ]
            .spacing(5);
            if let (Some(a), Some(b)) = (&r.raw_before, &r.raw_expected) {
                let mut summary = format!("{}   {} → {}", tr("Значение параметра целиком"), a, b);
                if let Some(v) = &r.raw_observed
                    && v != b
                {
                    summary.push_str(&format!("   ·   {} {}", tr("Текущее значение"), v));
                }
                info = info.push(txt(summary, 12., SUB));
            }
            if let Some(err) = &r.error {
                info = info.push(txt(crate::changes::describe(err), 12., RED));
            }
            if r.status == Status::Mismatch && r.raw_before.is_none() {
                info = info.push(txt(
                    format!(
                        "{} · {}",
                        tr("Текущее значение"),
                        r.observed.as_deref().unwrap_or("—")
                    ),
                    13.,
                    RED,
                ));
            }
            journal = journal.push(info).push(line(LINE_COLOR));
        }
        if pages > 1 {
            journal = journal.push(
                row![
                    space::horizontal(),
                    tab("←", false, E::Page(page.saturating_sub(1))),
                    txt(format!("{} / {}", page + 1, pages), 13., SUB),
                    tab("→", false, E::Page((page + 1).min(pages - 1)))
                ]
                .spacing(9)
                .align_y(Center),
            );
        }
        list(
            column![
                controls,
                container(journal).padding(16).width(Fill).style(card)
            ]
            .spacing(14)
            .padding(2),
        )
        .into()
    }
}
