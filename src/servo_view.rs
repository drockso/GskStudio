use super::workspace_view::chip;
use super::*;
use crate::servo::{Event, Panel};
use iced::widget::column;
fn go(e: Event) -> Msg {
    Msg::Workspace(Route::Servo(e))
}
fn num(v: Option<f32>) -> String {
    v.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}
impl Studio {
    pub(super) fn servo_view(&self) -> El<'_> {
        let p = &self.workspace.servo;
        let mut body = column![
            row![
                chip(
                    tr("На станке"),
                    !p.files && !p.guide,
                    go(Event::Files(false))
                ),
                chip("GR-L · PA", p.guide, go(Event::Guide)),
                chip(tr("Копии и сравнение"), p.files, go(Event::Files(true))),
                space::horizontal(),
                if p.guide {
                    El::from(
                        field(
                            tr("Номер, код или описание"),
                            &p.query,
                            |s| go(Event::Search(s)),
                        )
                        .width(200)
                        .size(13)
                        .padding(7),
                    )
                } else {
                    El::from(action(
                        if p.files {
                            tr("Обновить каталог")
                        } else {
                            tr("Прочитать")
                        },
                        "refresh",
                        true,
                        go(Event::Read),
                    ))
                }
            ]
            .spacing(8)
            .align_y(Center),
            line(LINE_COLOR)
        ]
        .spacing(10);
        if let Some(e) = &p.error {
            body = body.push(txt(e.as_str(), 13., RED))
        }
        let mut content = Column::new()
            .spacing(10)
            .padding(iced::Padding::default().right(10));
        if p.guide {
            let query = p.query.trim().to_lowercase();
            let entries = crate::servo::guide()
                .filter(|(id, label)| {
                    format!("PA{id} PA{id:03} {label}")
                        .to_lowercase()
                        .contains(&query)
                })
                .collect::<Vec<_>>();
            content=content.push(row![bold("GR-L · 2024",15.,INK),badge(entries.len().to_string(),VIOLET,TINT),space::horizontal(),badge(tr("Только чтение"),GREEN,SOFT)].align_y(Center).spacing(8))
            .push(txt(tr("Справочник GR-L. Модель привода не подтверждена. Значения A и B берутся только из импортированных таблиц."),13.,AMBER));
            let mut head =
                row![bold(tr("Номер"), 12., SUB).width(70), space::horizontal()].spacing(8);
            for (i, t) in p.tables.iter().enumerate() {
                if let Some(t) = t {
                    head = head.push(
                        bold(
                            format!("{} · {}", if i == 0 { "A" } else { "B" }, t.name),
                            12.,
                            SUB,
                        )
                        .width(130),
                    );
                }
            }
            content = content.push(head.padding([0, 8]));
            if entries.is_empty() {
                content = content.push(txt(tr("Нет совпадений"), 13., SUB));
            }
            for (i, (n, label)) in entries.into_iter().enumerate() {
                let mut row = row![
                    bold(format!("PA{n}"), 13., VIOLET).width(70),
                    txt(label, 13., INK).width(Fill)
                ]
                .spacing(8);
                for t in p.tables.iter().flatten() {
                    row = row.push(
                        txt(t.data.get(&n).map_or("—", |v| v.0.as_str()), 13., INK)
                            .font(rows::MONO)
                            .width(130),
                    );
                }
                content = content.push(
                    container(row)
                        .padding(8)
                        .style(fill(if i % 2 == 0 { SOFT } else { WHITE }, 7.)),
                );
            }
        } else if p.files {
            content=content.push(row![icon("folder",17.,VIOLET),bold("/user/SERVO",15.,INK),badge("SPR",VIOLET,TINT)].spacing(8).align_y(Center))
          .push(txt(tr("Сохраните копию для нужной оси на стойке в /user/SERVO и обновите каталог. Файлы SPR можно скачать без расшифровки."),13.,SUB));
            if let Some(files) = &p.backups {
                if files.is_empty() {
                    content = content.push(txt(tr("Нет данных"), 13., SUB))
                }
                for (i, b) in files.iter().enumerate() {
                    content = content.push(
                        row![
                            txt(b.path.as_str(), 13., INK).width(Fill),
                            txt(format!("{} B", b.bytes), 12., SUB),
                            chip(tr("Скачать копию"), true, go(Event::Download(i)))
                        ]
                        .align_y(Center)
                        .spacing(10),
                    );
                }
            }
            content=content.push(line(LINE_COLOR)).push(bold(tr("Таблицы параметров"),15.,INK))
           .push(txt(tr("CSV или TSV в UTF-8. Одна строка на параметр, например 0001;122;Модель двигателя. Третий столбец необязателен."),13.,SUB));
            let mut files = Row::new().spacing(10);
            for (i, table) in p.tables.iter().enumerate() {
                files = files.push(
                    button(
                        row![
                            badge(if i == 0 { "A" } else { "B" }, VIOLET, TINT),
                            bold(
                                table
                                    .as_ref()
                                    .map_or(tr("Выбрать файл"), |t| t.name.as_str()),
                                13.,
                                INK
                            )
                            .width(Fill),
                            icon("folder", 16., VIOLET)
                        ]
                        .spacing(8)
                        .align_y(Center),
                    )
                    .style(btn(WHITE, SOFT, EDGE, INK, 9.))
                    .padding(10)
                    .width(Fill)
                    .on_press(go(Event::Import(i))),
                );
            }
            content = content.push(files);
            if p.tables.iter().any(Option::is_some) {
                content = content.push(comparison(p))
            }
        } else if let Some(s) = &p.live {
            content = content.push(
                row![
                    button(
                        row![
                            icon(if p.collapsed { "right" } else { "down" }, 15., VIOLET),
                            bold(tr("Оборудование"), 15., INK)
                        ]
                        .spacing(6)
                        .align_y(Center)
                    )
                    .padding([3, 5])
                    .style(btn(WHITE, TINT, Color::TRANSPARENT, INK, 7.))
                    .on_press(go(Event::Collapse)),
                    badge("Modbus TCP", VIOLET, TINT),
                    space::horizontal(),
                    txt(format!("{} · {}", self.lib.net[0], s.at), 12., SUB)
                ]
                .spacing(8)
                .align_y(Center),
            );
            for w in &s.warnings {
                content = content.push(txt(w.as_str(), 12., AMBER))
            }
            if !s.drives.is_empty() && !p.collapsed {
                content = content.push(
                    row![
                        bold(tr("Ось"), 12., SUB).width(55),
                        bold(tr("Сервопривод"), 12., SUB).width(Fill),
                        bold(tr("Двигатель"), 12., SUB).width(iced::Length::FillPortion(2)),
                        bold(tr("Нагрузка"), 12., SUB).width(98),
                        bold(tr("Люфт"), 12., SUB).width(80)
                    ]
                    .spacing(8)
                    .padding([0, 9]),
                );
                for (i, d) in s.drives.iter().enumerate() {
                    let axis = d
                        .axis
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| d.slot.clone());
                    content = content.push(
                        container(
                            row![
                                bold(axis, 14., VIOLET).width(55),
                                txt(d.drive.as_deref().unwrap_or("—"), 13., SUB).width(Fill),
                                bold(d.motor.as_deref().unwrap_or("—"), 13., INK)
                                    .width(iced::Length::FillPortion(2)),
                                txt(num(d.load), 13., INK).font(rows::MONO).width(98),
                                txt(num(d.backlash), 13., INK).font(rows::MONO).width(80)
                            ]
                            .spacing(8)
                            .align_y(Center),
                        )
                        .padding([7, 9])
                        .style(fill(if i % 2 == 0 { SOFT } else { WHITE }, 7.)),
                    );
                }
                content=content.push(txt(tr("Нагрузка и люфт показаны без пересчёта единиц. # обозначает слот без подтверждённой оси."),12.,SUB));
            }
            if !s.axes.is_empty() {
                content = content.push(line(LINE_COLOR)).push(
                    row![
                        bold(tr("Настройки осей ЧПУ"), 15., INK),
                        badge("GSKRM", VIOLET, TINT),
                        space::horizontal(),
                        field(
                            tr("Номер, код или описание"),
                            &p.query,
                            |s| go(Event::Search(s))
                        )
                        .width(225)
                        .size(13)
                        .padding(7)
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
                content=content.push(txt(tr("Нажмите значение, чтобы перечитать параметр ЧПУ и открыть его для изменения."),13.,SUB));
                let mut head =
                    row![bold(tr("Номер"), 12., SUB).width(58), space::horizontal()].spacing(7);
                for axis in &s.axes {
                    head = head.push(
                        bold(axis.name.to_string(), 13., VIOLET)
                            .align_x(Center)
                            .width(72),
                    )
                }
                content = content.push(head.padding([0, 8]));
                let q = p.query.trim().to_lowercase();
                let mut shown = 0;
                for note in nc::mdi_notes() {
                    let Ok(n) = note.number.parse::<u16>() else {
                        continue;
                    };
                    if !matches!(
                        crate::changes::mdi_spec(n),
                        Some((_, crate::changes::Scope::Axis))
                    ) || !format!("P{} {} {}", note.number, note.code, note.text)
                        .to_lowercase()
                        .contains(&q)
                    {
                        continue;
                    }
                    let mut row = row![
                        bold(format!("P{n:04}"), 13., VIOLET).width(58),
                        txt(note.text, 13., INK).width(Fill)
                    ]
                    .spacing(7)
                    .align_y(Center);
                    for axis in &s.axes {
                        if let Some(value) = axis.parameters.get(&n) {
                            row = row.push(
                                button(
                                    txt(value.to_string(), 13., VIOLET)
                                        .font(rows::MONO)
                                        .width(Fill)
                                        .align_x(Center),
                                )
                                .padding([5, 0])
                                .width(72)
                                .style(btn(
                                    Color::TRANSPARENT,
                                    TINT,
                                    Color::TRANSPARENT,
                                    VIOLET,
                                    6.,
                                ))
                                .on_press(go(Event::Edit(n, axis.index))),
                            );
                        } else {
                            row = row.push(txt("—", 13., SUB).width(72).align_x(Center));
                        }
                    }
                    content = content.push(
                        container(row)
                            .padding(8)
                            .style(fill(if shown % 2 == 0 { SOFT } else { WHITE }, 7.)),
                    );
                    shown += 1;
                }
                if shown == 0 {
                    content = content.push(txt(tr("Нет совпадений"), 13., SUB))
                }
            }
        } else {
            content=content.push(container(column![icon("cnc",36.,VIOLET),bold(tr("Параметры сервоприводов"),18.,INK),txt(tr("Прочитайте модели двигателей, нагрузку, люфт и настройки осей ЧПУ. Внутренние параметры приводов доступны для сравнения из таблиц."),14.,SUB).align_x(Center),badge(format!("{}   ·   Modbus TCP   ·   GSKRM",self.lib.net[0]),VIOLET,TINT)].spacing(15).align_x(Center)).max_width(500).center_x(Fill).padding(24));
        }
        container(body.push(list(content).id("servo")))
            .width(Fill)
            .height(Fill)
            .padding(18)
            .style(card)
            .into()
    }
}
fn comparison(p: &Panel) -> El<'_> {
    let mut head = row![
        field(
            tr("Номер, код или описание"),
            &p.query,
            |s| go(Event::Search(s))
        )
        .padding(7)
        .size(13)
    ]
    .spacing(6)
    .align_y(Center);
    if p.tables.iter().all(Option::is_some) {
        head = head.push(chip(tr("Только различия"), p.differences, go(Event::Diff)))
    }
    let mut rows = column![
        head,
        row![
            bold(tr("Номер"), 12., SUB).width(62),
            space::horizontal(),
            bold("A", 13., VIOLET).width(110),
            bold("B", 13., VIOLET).width(110)
        ]
        .spacing(8)
        .padding([0, 8])
    ]
    .spacing(5);
    let mut count = 0;
    for number in p
        .tables
        .iter()
        .flatten()
        .flat_map(|t| t.data.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let [a, b] = p
            .tables
            .each_ref()
            .map(|t| t.as_ref().and_then(|t| t.data.get(number)));
        let different = a.map(|v| &v.0) != b.map(|v| &v.0);
        let desc = a
            .filter(|v| !v.1.is_empty())
            .or(b)
            .map_or("", |v| v.1.as_str());
        if (p.differences && !different)
            || !format!("{number:04} {desc}")
                .to_lowercase()
                .contains(&p.query.trim().to_lowercase())
        {
            continue;
        }
        let mut cells = row![
            bold(format!("{number:04}"), 13., VIOLET).width(62),
            txt(desc, 13., INK).width(Fill)
        ]
        .spacing(8);
        for v in [a, b] {
            cells = cells.push(
                txt(v.map_or("—", |x| x.0.as_str()), 13., INK)
                    .font(rows::MONO)
                    .width(110),
            )
        }
        rows = rows.push(container(cells).padding(8).style(fill(
            if different && p.tables.iter().all(Option::is_some) {
                TINT
            } else {
                SOFT
            },
            7.,
        )));
        count += 1;
    }
    if count == 0 {
        rows = rows.push(txt(tr("Нет совпадений"), 13., SUB))
    }
    rows.into()
}
