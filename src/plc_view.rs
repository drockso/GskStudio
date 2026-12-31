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
                badge(tr("Только чтение"), GREEN, SOFT)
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
        } else if let Some((at, data)) = &p.samples[bank as usize] {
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
            if bank == Bank::K {
                for bit in (0..8).rev() {
                    header = header.push(
                        bold(format!(".{bit}"), 13., SUB)
                            .align_x(Center)
                            .width(Fill),
                    );
                }
            }
            let size = if bank == Bank::K {
                Length::Fixed(76.)
            } else {
                Fill
            };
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
                if bank == Bank::K {
                    for bit in (0..8).rev() {
                        let on = value & (1 << bit) != 0;
                        let digit = bold(
                            if on { "1" } else { "0" },
                            14.,
                            if on { WHITE } else { MUTED },
                        )
                        .width(Fill)
                        .align_x(Center);
                        cells = cells.push(
                            container(digit)
                                .width(Fill)
                                .padding([3, 0])
                                .style(fill(if on { PURPLE } else { Color::TRANSPARENT }, 6.)),
                        );
                    }
                }
                let hex = if bank == Bank::K {
                    format!("0x{value:02X}")
                } else {
                    format!("0x{value:08X}")
                };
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
