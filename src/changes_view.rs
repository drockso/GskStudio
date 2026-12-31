use super::*;
use crate::{
    changes::{Event as E, Scope},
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

use crate::changes::label;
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
fn bit_description(bit: usize, note: Option<&crate::nc::Note>) -> String {
    let Some(n) = note else {
        return format!("#{bit}  ·  {}", tr("Нет описания для этой модели и версии справочника"));
    };
    if n.code == "-" {
        format!("#{bit}  ·  {}", n.text)
    } else {
        format!("#{bit}  ·  {}  ·  {}", n.code, n.text)
    }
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
                && let Some(n) = crate::nc::guide_notes(model).find(|n| {
                    n.number.parse::<u16>() == Ok(number) && n.bit.is_none()
                })
            {
                summary = summary.push(txt(n.text, 13., SUB));
            }
            return summary.into();
        }

        let found = p.parameter_groups(model);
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
        for (i, group) in found.into_iter().enumerate() {
            let number = group.number;
            let current = selected.is_some() && selected == number.parse::<u16>().ok();
            let has_bits = !group.children.is_empty();
            let bg = if current { TINT } else if i % 2 == 0 { SOFT } else { WHITE };
            let mut cells = row![bold(number, 13., VIOLET).font(rows::MONO).width(46)]
                .align_y(Center)
                .spacing(8);
            let mut details = Column::new().spacing(2).width(Fill);
            if let Some(n) = &group.parent {
                if n.code != "-" {
                    details = details.push(bold(n.code, 12., SUB));
                }
                details = details.push(txt(n.text, 13., INK).width(Fill));
            } else {
                let codes = group.children.iter().filter(|n| n.code != "-")
                    .map(|n| n.code).collect::<Vec<_>>().join("   ");
                details = details.push(bold(
                    if codes.is_empty() { tr("Битовый").to_string() } else { codes },
                    13., INK,
                ));
            }
            cells = cells.push(details);
            if has_bits {
                cells = cells.push(badge(
                    format!("{} · {}", tr("Биты"), group.visible_bits().count()), VIOLET, TINT,
                ));
            }
            if let Some(n) = group.parent.as_ref().or(group.children.first())
                && !n.scope.is_empty()
            {
                cells = cells.push(badge(n.scope_label(), SUB, WHITE));
            }
            let mut parent = Row::new().align_y(Center);
            if has_bits {
                parent = parent.push(
                    button(icon(if group.open { "down" } else { "right" }, 15., VIOLET))
                        .padding(8)
                        .style(btn(bg, LILAC, Color::TRANSPARENT, VIOLET, 6.))
                        .on_press(edit(E::ExpandParameter(number, !group.open))),
                );
            } else {
                parent = parent.push(space::horizontal().width(31));
            }
            let click = if current && has_bits {
                E::ExpandParameter(number, !group.open)
            } else {
                E::PickParameter(number, None)
            };
            parent = parent.push(
                button(cells).width(Fill).padding([7, 6])
                    .style(btn(bg, TINT, Color::TRANSPARENT, INK, 7.))
                    .on_press_maybe((!current || has_bits).then_some(edit(click))),
            );
            items = items.push(container(parent).width(Fill).style(fill(bg, 7.)));
            if !group.open {
                continue;
            }
            for n in group.visible_bits() {
                let Some(b) = n.bit else { continue };
                let active = current && Some(b) == p.bit.parse().ok().or(p.hint_bit);
                let mut detail = column![].spacing(2).width(Fill);
                if n.code != "-" {
                    detail = detail.push(bold(n.code, 12., VIOLET));
                }
                detail = detail.push(txt(n.text, 13., INK).width(Fill));
                let child = button(
                    row![
                        txt(format!("{number}.{b}"), 12., SUB).font(rows::MONO).width(55),
                        detail,
                    ].spacing(8).align_y(Center),
                )
                .padding([6, 9]).width(Fill)
                .style(btn(if active { TINT } else { WHITE }, SOFT,
                    if active { LILAC } else { Color::TRANSPARENT }, INK, 7.))
                .on_press_maybe((!active).then_some(edit(E::PickParameter(number, Some(b)))));
                items = items.push(
                    row![space::horizontal().width(47), txt("└", 14., SUB), child]
                        .spacing(5).align_y(Center),
                );
            }
        }
        container(
            column![
                header,
                line(LINE_COLOR),
                list(items)
                    .id("change-parameters")
                    .height(Fill)
            ]
            .spacing(6),
        )
        .width(Fill)
        .padding(8)
        .style(|_| panel(WHITE, 10., EDGE))
        .into()
    }

    pub(super) fn changes_view(&self) -> El<'_> {
        iced::widget::responsive(move |size| self.changes_form(size.height)).into()
    }

    fn changes_form(&self, available: f32) -> El<'_> {
        let p = &self.changes;
        let k = p.kind;
        let scope = p.scope();
        let manual = scope == Scope::Manual;
        let parameter = if k.parameter() {
            Kind::SetParamValue
        } else {
            k
        };
        let expanded = k.parameter() && p.review.is_none() && !p.parameters_hidden;
        let journal = || action(
            tr("Журнал изменений"),
            "history",
            false,
            Msg::Workspace(Route::Journal(2)),
        );
        let mut form = column![
            row![
                bold(label(parameter), 17., INK).width(Fill),
                badge(
                    if !k.parameter() {
                        "GSKRM".to_owned()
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
        if k.variable() {
            form = form.push(action(
                tr("К списку переменных"),
                "macro",
                false,
                Msg::Page(Page::Macros),
            ));
        }
        if let Some(review) = &p.review {
            let change = review.change;
            let number = change.target.address();
            form = form.push(bold(tr("Подтверждение записи"), 16., INK));
            if let Some(b) = change.target.bit {
                let notes = crate::nc::bit_notes(self.lib.model, change.target.index);
                form = form.push(txt(bit_description(b as usize, notes[b as usize].as_ref()), 14., INK));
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
            // Keep the picker in a stable slot as optional parameter controls appear.
            let mut inputs = Column::new().spacing(12);
            if k.column().is_none() {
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

                inputs = inputs.push(
                    fields.push(
                        action(tr("Прочитать"), "refresh", false, edit(E::Read))
                            .on_press_maybe(p.read_target().is_ok().then_some(edit(E::Read))),
                    ),
                );
            } else {
                inputs = inputs.push(bold(format!("{}  ·  {}", label(k), p.index), 15., VIOLET));
            }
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
                    inputs = inputs.push(options);
                    if manual {
                        inputs = inputs.push(txt(tr("Общий параметр — 0. Для шпинделя используйте номер без учёта буквы."),12.,SUB));
                    }
                }
                form = form.push(inputs).push(self.parameter_picker());
            } else {
                form = form.push(inputs);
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
            let mut readout = row![
                txt(tr("Текущее значение"), 13., SUB),
                bold(current, 17., INK).font(rows::MONO)
            ]
            .spacing(8)
            .align_y(Center);
            if k.parameter() {
                readout = readout.push(space::horizontal()).push(journal().padding([5, 10]));
            }
            form = form.push(
                container(readout)
                    .padding([if k.parameter() { 5 } else { 10 }, 14])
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
                let notes = p.index.trim().trim_start_matches('#').parse().ok()
                    .map(|number| crate::nc::bit_notes(self.lib.model, number))
                    .unwrap_or_default();
                let mut bits = Row::new().spacing(5);
                for b in (0..8).rev() {
                    let active = p.bit == b.to_string();
                    let hint = p.hint_bit == Some(b) && p.bit.is_empty();
                    let color = if active || hint { VIOLET } else { INK };
                    let val = match byte.map(|v| (v >> b) & 1) {
                        Some(old) if active => format!("{old} → {}", p.value),
                        Some(old) => old.to_string(),
                        None => "—".to_owned(),
                    };
                    let note = notes[b].as_ref();
                    let code = note.map(|n| n.code).filter(|s| *s != "-")
                        .unwrap_or(if note.is_some() { "•" } else { "—" });
                    let key = button(
                        column![
                            txt(format!("#{b}"), 11., SUB),
                            bold(code, 11., if note.is_some() { VIOLET } else { SUB }),
                            bold(val, 16., color).font(rows::MONO)
                        ]
                        .align_x(Center)
                        .spacing(2)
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
                    .on_press_maybe(byte.map(|_| edit(E::Bit(b.to_string()))));
                    bits = bits.push(
                        tooltip(
                            key,
                            container(txt(bit_description(b, note), 13., WHITE))
                                .max_width(360)
                                .padding([9, 12])
                                .style(fill(INK, 7.)),
                            tooltip::Position::FollowCursor,
                        )
                        .gap(12),
                    );
                }
                form = form.push(bits);
                // Keep the eight click targets stationary as the description
                // changes. Two lines fit here; longer translations can scroll.
                let (description, color) = match p.bit.parse().ok().or(p.hint_bit) {
                    Some(b @ 0..=7) => {
                        let note = notes[b].as_ref();
                        (bit_description(b, note), if note.is_some() { INK } else { AMBER })
                    }
                    _ => (tr("Наведите на бит, чтобы увидеть его назначение").to_owned(), SUB),
                };
                form = form.push(
                    list(container(txt(description, 14., color).width(Fill))
                        .padding(iced::Padding::default().right(10)))
                        .width(Fill)
                        .height(38),
                );
                if byte.is_none() {
                    next = next.push(space::horizontal());
                } else if p.bit.is_empty() {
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
        let mut controls = Column::new().spacing(12).padding(2);
        if k.column().is_some() && p.review.is_none() {
            controls = controls.push(self.tool_card(available));
        }
        if k.column().is_none() || !p.index.is_empty() || p.result.is_some() {
            let mut pane = container(form).padding(18).width(Fill).style(card);
            if expanded {
                // A vertical Scrollable gives its child unbounded height. Constrain
                // the form to the actual viewport so the list can take the rest
                // after iced measures the controls, including wrapped bit labels.
                let mut minimum = 504.;
                if !p.index.trim().is_empty() {
                    minimum += if manual { 76. } else { 44. };
                }
                if k == Kind::SetParamBitValue {
                    minimum += 124.;
                }
                if p.result.is_some() {
                    minimum += 60.;
                }
                pane = pane.height((available - 4.).max(minimum));
            }
            controls = controls.push(pane);
        }
        if !k.parameter() || p.review.is_some() {
            controls = controls.push(journal());
        }
        list(controls).into()
    }
}
