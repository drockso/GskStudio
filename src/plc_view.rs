use super::workspace_view::chip;
use super::*;
use crate::plc::{Bank, Event};
use iced::widget::column;

fn msg(e: Event) -> Msg {
    Msg::Workspace(Route::Plc(e))
}

const PER_PAGE: usize = 100;

impl Studio {
    pub(super) fn plc_view(&self) -> El<'_> {
        let p = &self.workspace.plc;
        let bank = p.bank;
        let mut groups = Row::new().align_y(Center).spacing(5);
        for (b, label) in [
            (Bank::K, tr("K · Биты")),
            (Bank::D, tr("D · Регистры")),
            (Bank::T, tr("T · Таймеры")),
            (Bank::C, tr("C · Счётчики")),
        ] {
            groups = groups.push(chip(label, b == bank, msg(Event::Bank(b))));
        }
        groups = groups.push(space::horizontal()).push(action(
            tr("Прочитать"),
            "refresh",
            true,
            msg(Event::Read),
        ));
        let range = format!("{} – {}", bank.address(0), bank.address(bank.last()));
        let source = format!("{}  ·  {}", bank.source(), self.lib.net[0]);
        let mut body = column![
            groups,
            row![
                badge(range, VIOLET, TINT),
                txt(source, 13., SUB),
                space::horizontal(),
                if bank == Bank::K {
                    badge(format!("{} · K0010–K0079", tr("Изменить")), VIOLET, TINT)
                } else {
                    badge(tr("Только чтение"), GREEN, SOFT)
                }
            ]
            .spacing(10)
            .align_y(Center),
            line(LINE_COLOR)
        ]
        .spacing(10);
        if matches!(bank, Bank::T | Bank::C) {
            body = body.push(txt(
                tr("T и C — регистры Modbus. Соответствие уставкам DT и DC не подтверждено."),
                13.,
                AMBER,
            ));
        }
        if let Some(e) = &p.error {
            body = body.push(txt(e.as_str(), 14., RED));
        } else if let Some(sample) = &p.samples[bank as usize] {
            if bank == Bank::K {
                return container(body.push(k_guide(p, sample)))
                    .style(card)
                    .padding(18)
                    .height(Fill)
                    .width(Fill)
                    .into();
            }
            let at = &sample.at;
            let data = &sample.values;
            let q = p.query.trim().to_ascii_uppercase();
            let indices: Vec<_> = data
                .iter()
                .enumerate()
                .filter(|(i, v)| {
                    if p.nonzero && **v == 0 {
                        return false;
                    }
                    if q.is_empty() {
                        return true;
                    }
                    let digits = q.strip_prefix(bank.code()).unwrap_or(&q);
                    digits.is_empty() || digits.parse::<usize>() == Ok(*i)
                })
                .collect();
            let count = indices.len();
            let pages = count.div_ceil(PER_PAGE).max(1);
            let page = p.page.min(pages - 1);
            body = body.push(
                row![
                    field(tr("Поиск по адресу"), &p.query, |s| msg(
                        Event::Query(s)
                    ))
                    .width(184)
                    .padding([8, 10]),
                    chip(tr("Скрыть нули"), p.nonzero, msg(Event::Nonzero)),
                    badge(format!("{count} / {}", data.len()), VIOLET, TINT),
                    space::horizontal(),
                    txt(at.as_str(), 12., SUB)
                ]
                .spacing(8)
                .align_y(Center),
            );
            let mut header = row![bold(tr("Адрес"), 13., SUB).width(78)]
                .spacing(6)
                .align_y(Center);
            let size = Fill;
            header = header
                .push(bold(tr("Значение"), 13., SUB).width(size).align_x(Center))
                .push(bold("HEX", 13., SUB).width(size).align_x(Center));
            body = body.push(header.padding(iced::Padding::default().left(8).right(18)));
            let mut table = Column::new()
                .spacing(2)
                .padding(iced::Padding::default().right(10));
            if count == 0 {
                table = table.push(txt(tr("Нет совпадений"), 14., SUB))
            }
            for (row_index, (n, &value)) in indices
                .into_iter()
                .skip(page * PER_PAGE)
                .take(PER_PAGE)
                .enumerate()
            {
                let bg = if row_index % 2 == 0 { SOFT } else { WHITE };
                let mut cells = row![
                    txt(bank.address(n as u16), 14., VIOLET)
                        .font(rows::MONO)
                        .width(78)
                ]
                .align_y(Center)
                .spacing(6);
                let hex = format!("0x{value:08X}");
                cells = cells
                    .push(
                        txt(value.to_string(), 14., INK)
                            .font(rows::MONO)
                            .width(size)
                            .align_x(Center),
                    )
                    .push(
                        txt(hex, 13., SUB)
                            .font(rows::MONO)
                            .width(size)
                            .align_x(Center),
                    );
                table = table.push(
                    container(cells)
                        .padding([6, 8])
                        .width(Fill)
                        .style(fill(bg, 7.)),
                );
            }
            body = body.push(list(table).id("plc-table"));
            if pages > 1 {
                body = body.push(
                    row![
                        space::horizontal(),
                        chip("←", false, msg(Event::Page(page.saturating_sub(1)))),
                        txt(format!("{} / {pages}", page + 1), 13., SUB),
                        chip("→", false, msg(Event::Page((page + 1).min(pages - 1))))
                    ]
                    .spacing(10)
                    .align_y(Center),
                );
            }
        } else {
            body = body.push(center(txt(
                tr("Нажмите «Прочитать», чтобы загрузить выбранную группу."),
                14.,
                SUB,
            )));
        }
        container(body)
            .style(card)
            .padding(18)
            .height(Fill)
            .width(Fill)
            .into()
    }
}

fn k_guide<'a>(p: &'a crate::plc::Panel, sample: &'a crate::plc::Sample) -> El<'a> {
    let ld = sample.ladder.as_ref().and_then(|r| r.as_ref().ok());
    let mut body = Column::new().spacing(8);
    match &sample.ladder {
        Some(Ok(ld)) => {
            body = body.push(
                row![
                    icon("ladder", 15., VIOLET),
                    bold(tr("Активная схема"), 12., SUB),
                    txt(ld.path.rsplit('/').next().unwrap_or_default(), 13., INK),
                    badge(
                        format!("{} · {}", tr("Описания"), ld.bits.len()),
                        VIOLET,
                        TINT
                    ),
                    space::horizontal(),
                    txt(sample.at.as_str(), 12., SUB)
                ]
                .spacing(7)
                .align_y(Center),
            );
        }
        Some(Err(e)) => {
            body = body.push(txt(
                format!("{} · {e}", tr("Не удалось прочитать описания из LD2")),
                13.,
                AMBER,
            ))
        }
        None => (),
    }
    let mut header = row![
        bold(tr("Справочник параметров"), 12., INK),
        field(
            tr("Номер, код или описание"),
            &p.query,
            |s| msg(Event::Query(s))
        )
        .size(13)
        .padding(7)
        .width(Fill)
    ]
    .spacing(6)
    .align_y(Center);
    if !p.query.is_empty() {
        header = header.push(small(
            "x",
            tr("Очистить"),
            msg(Event::Query(String::new())),
            false,
        ));
    }
    let searching = !p.query.trim().is_empty() && !p.query.trim().eq_ignore_ascii_case("K");
    let mut items = Column::new()
        .spacing(2)
        .width(Fill)
        .padding(iced::Padding::default().right(8));
    let mut count = 0;
    for (n, &value) in sample.values.iter().enumerate() {
        let n = n as u16;
        let mask = p.visible_bits(n, value, ld);
        if mask == 0 {
            continue;
        }
        let open = p.expanded.get(&n).copied().unwrap_or(searching);
        let bg = if open {
            TINT
        } else if count % 2 == 0 {
            SOFT
        } else {
            WHITE
        };
        count += 1;
        let byte = ld
            .and_then(|l| l.bytes.get(&n))
            .map(|s| s.text())
            .filter(|s| !s.eq_ignore_ascii_case(&format!("K{n}")));
        let codes = ld
            .into_iter()
            .flat_map(|l| l.bits.range((n, 0)..=(n, 7)))
            .filter_map(|(_, s)| (!s.code.is_empty()).then_some(s.code.as_str()))
            .collect::<Vec<_>>()
            .join("   ");
        let mut detail = Column::new().spacing(2).width(Fill);
        if let Some(text) = byte {
            detail = detail.push(txt(text, 13., INK).width(Fill))
        }
        if !codes.is_empty() {
            detail = detail.push(bold(codes, 12., SUB).width(Fill));
        }
        let mut cells = row![
            icon(if open { "down" } else { "right" }, 15., VIOLET),
            bold(format!("K{n:04}"), 13., VIOLET)
                .font(rows::MONO)
                .width(62),
            detail,
        ]
        .spacing(8)
        .align_y(Center);
        for bit in (0u8..8).rev() {
            let on = value & (1 << bit) != 0;
            let digit = container(
                bold(
                    if on { "1" } else { "0" },
                    12.,
                    if on { WHITE } else { MUTED },
                )
                .align_x(Center)
                .width(18),
            )
            .padding([3, 0])
            .style(fill(if on { PURPLE } else { Color::TRANSPARENT }, 5.));
            let addr = format!("K{n:04}.{bit}");
            let label = match ld.and_then(|l| l.bits.get(&(n, bit))) {
                Some(s) => format!("{addr} · {}", s.text()),
                None => addr,
            };
            cells = cells.push(
                tooltip(
                    digit,
                    container(txt(label, 13., WHITE))
                        .max_width(360)
                        .padding([9, 12])
                        .style(fill(INK, 7.)),
                    tooltip::Position::FollowCursor,
                )
                .gap(12),
            );
        }
        cells = cells
            .push(bold(value.to_string(), 13., INK).width(34).align_x(Center))
            .push(
                txt(format!("0x{value:02X}"), 12., SUB)
                    .font(rows::MONO)
                    .width(42),
            );
        items = items.push(
            button(cells)
                .width(Fill)
                .padding([7, 9])
                .style(btn(bg, LILAC, Color::TRANSPARENT, INK, 7.))
                .on_press(msg(Event::Expand(n, !open))),
        );
        if !open {
            continue;
        }
        for bit in 0u8..8 {
            if mask & (1 << bit) == 0 {
                continue;
            }
            let on = value & (1 << bit) != 0;
            let mut details = Column::new().width(Fill).spacing(2);
            if let Some(s) = ld.and_then(|l| l.bits.get(&(n, bit))) {
                if !s.code.is_empty() {
                    details = details.push(bold(s.code.as_str(), 12., VIOLET));
                }
                if !s.description.is_empty() {
                    details = details.push(txt(s.description.as_str(), 13., INK).width(Fill));
                }
            } else {
                details = details.push(txt(tr("Нет описания в LD2"), 12., MUTED));
            }
            items = items.push(
                row![
                    space::horizontal().width(36),
                    txt("└", 14., SUB),
                    txt(format!("K{n:04}.{bit}"), 12., SUB)
                        .font(rows::MONO)
                        .width(68),
                    badge(
                        if on { "1" } else { "0" },
                        if on { WHITE } else { SUB },
                        if on { PURPLE } else { SOFT }
                    ),
                    details,
                    if n >= 10 {
                        chip(tr("Изменить"), false, msg(Event::Edit(n, bit))).into()
                    } else {
                        badge(tr("Только чтение"), SUB, SOFT)
                    }
                ]
                .spacing(8)
                .align_y(Center)
                .padding([6, 9]),
            );
        }
    }
    if count == 0 {
        items = items.push(container(txt(tr("Нет совпадений"), 13., SUB)).padding(10));
    }
    header = header
        .push(chip(tr("Скрыть нули"), p.nonzero, msg(Event::Nonzero)))
        .push(badge(
            format!("{count} / {}", sample.values.len()),
            VIOLET,
            TINT,
        ));
    let mut titles = row![
        space::horizontal().width(15),
        bold(tr("Адрес"), 12., SUB).width(62),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Center)
    .padding(iced::Padding::default().left(9).right(17));
    for bit in (0..8).rev() {
        titles = titles.push(bold(format!(".{bit}"), 12., SUB).width(18).align_x(Center));
    }
    titles = titles
        .push(bold("DEC", 12., SUB).width(34).align_x(Center))
        .push(bold("HEX", 12., SUB).width(42));
    body.push(
        container(
            column![
                header,
                line(LINE_COLOR),
                titles,
                list(items).id("plc-table")
            ]
            .spacing(6),
        )
        .width(Fill)
        .height(Fill)
        .padding(8)
        .style(|_| panel(WHITE, 10., EDGE)),
    )
    .into()
}
