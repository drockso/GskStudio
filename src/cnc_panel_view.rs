use super::*;
use crate::{
    cnc_panel::{self as map, Event as E, Panel, Signal},
    dashboard::{mode_label, state_label},
};
use iced::widget::column;

const GAP: f32 = 10.;
const ACTIVE: Color = color!(0x03735e);
const MINT: Color = color!(0xd8f7ed);
const DARK: Color = color!(0x192341);

fn msg(e: E) -> Msg {
    Msg::Panel(e)
}
fn dot(c: Color) -> El<'static> {
    container(space::horizontal())
        .width(9)
        .height(9)
        .style(fill(c, 5.))
        .into()
}
fn tab(title: &'static str, selected: bool, e: E) -> Button<'static, Msg> {
    let (bg, fg) = if selected {
        (color!(0xe4e0ff), VIOLET)
    } else {
        (Color::TRANSPARENT, SUB)
    };
    button(bold(title, 13., fg))
        .padding([8, 10])
        .style(btn(bg, color!(0xe9e6ff), Color::TRANSPARENT, fg, 8.))
        .on_press(msg(e))
}
fn block<'a>(content: impl Into<El<'a>>) -> El<'a> {
    container(content)
        .width(Fill)
        .padding([9, 13])
        .style(card)
        .into()
}
fn caption<'a>(key: &str, title: &'static str) -> Row<'a, Msg> {
    row![icon(key, 17., VIOLET), bold(tr(title), 14., INK)]
        .spacing(8)
        .align_y(Center)
}
fn signal(p: &Panel, s: Signal) -> El<'static> {
    let sample = p.sample.as_ref();
    let lit = sample.zip(s.y).is_some_and(|(v, b)| b.on(&v.data.y));
    let input = sample.zip(s.x).is_some_and(|(v, b)| b.on(&v.data.x));
    let (bg, fg, edge) = if input {
        (TINT, VIOLET, color!(0x9688ff))
    } else if lit {
        (MINT, GREEN, color!(0x9be2cc))
    } else {
        (
            SOFT,
            if sample.is_some() { INK } else { MUTED },
            color!(0xe8ecf5),
        )
    };
    let label = bold(tr(s.name), 13., fg).width(Fill).align_x(Center);
    let lamp = if lit { ACTIVE } else { color!(0xa7b2c7) };
    let mut tile = row![].align_y(Center).spacing(4);
    if s.y.is_some() {
        tile = tile.push(dot(lamp))
    }
    tile = tile.push(label);
    if input {
        tile = tile.push(icon("kbd", 15., VIOLET))
    }
    let cell = container(tile)
        .padding([5, 6])
        .center_y(32)
        .width(Fill)
        .style(move |_| panel(bg, 8., edge));
    let mut desc = Vec::new();
    if let Some(b) = s.x {
        desc.push(format!(
            "{}  {}",
            b.address('X'),
            sample.map_or("—", |v| if b.on(&v.data.x) { "1" } else { "0" })
        ))
    }
    if let Some(b) = s.y {
        desc.push(format!(
            "{}  {}",
            b.address('Y'),
            sample.map_or("—", |v| if b.on(&v.data.y) { "1" } else { "0" })
        ))
    }
    tooltip(
        cell,
        container(txt(desc.join("     "), 12., WHITE).font(rows::MONO))
            .padding([7, 10])
            .style(fill(INK, 8.)),
        tooltip::Position::FollowCursor,
    )
    .gap(10)
    .into()
}
fn strip(p: &Panel, signals: &[Signal], cols: usize) -> Column<'static, Msg> {
    let mut rows = Column::new().spacing(6);
    for chunk in signals.chunks(cols) {
        let mut r = Row::new().spacing(6);
        for &s in chunk {
            r = r.push(signal(p, s))
        }
        rows = rows.push(r)
    }
    rows
}
fn group(p: &Panel, icon: &str, title: &'static str, cells: &[Signal], cols: usize) -> El<'static> {
    block(column![caption(icon, title), strip(p, cells, cols)].spacing(7))
}
fn banner(p: &Panel, ip: &str, wide: bool) -> El<'static> {
    let sample = p.sample.as_ref();
    let mut out = row![
        tile("kbd", 42., LILAC, color!(0x334067)),
        column![
            bold("GSK 980MDi", 17., WHITE),
            txt(format!("{ip}:6000"), 12., PALE).font(rows::MONO)
        ]
        .spacing(4),
        space::horizontal()
    ]
    .align_y(Center)
    .spacing(10);
    for lamp in map::STATUS {
        let on = sample.is_some_and(|s| lamp.y.unwrap().on(&s.data.y));
        let alarm = lamp.name == "ALM";
        let (bg, fg) = if on && alarm {
            (color!(0x742d42), color!(0xffbfcd))
        } else if on {
            (color!(0x114f49), color!(0x88fada))
        } else {
            (color!(0x2a3656), color!(0xc2cde4))
        };
        out = out.push(
            container(
                row![
                    dot(if on { fg } else { color!(0x667492) }),
                    bold(lamp.name, 13., fg)
                ]
                .spacing(7)
                .align_y(Center),
            )
            .padding([9, if wide { 15 } else { 9 }])
            .style(fill(bg, 9.)),
        );
    }
    let mode = sample.and_then(|s| mode_label(s.data.mode)).unwrap_or("—");
    let state = sample
        .and_then(|s| state_label(s.data.state))
        .unwrap_or("—");
    out = out.push(space::horizontal()).push(
        column![
            bold(format!("{mode}   ·   {state}"), 17., WHITE),
            txt(
                sample.map_or_else(|| "—".into(), |s| s.at.clone()),
                12.,
                PALE
            )
            .font(rows::MONO)
        ]
        .spacing(4)
        .align_x(iced::Right),
    );
    container(out)
        .width(Fill)
        .padding([12, 18])
        .style(fill(DARK, 15.))
        .into()
}
fn summary(p: &Panel, width: f32) -> El<'static> {
    let mut out = Column::new().spacing(GAP);
    out = out.push(group(p, "kbd", "Режим ЧПУ", &map::MODES, 7));
    let cycle = group(p, "pulse", "Цикл", &map::cycle(p.standard), 3);
    let refs = group(p, "axes", "Референс осей", &map::REFS, 5);
    out = out.push(row![cycle, refs].spacing(GAP));
    let opts = group(p, "code", "Обработка", &map::OPTIONS, 3);
    let aux = group(
        p,
        "machine",
        "Оборудование",
        p.aux(),
        if p.standard { 2 } else { 3 },
    );
    if width > 945. {
        out = out.push(row![opts, aux].spacing(GAP))
    } else {
        out = out.push(opts).push(aux)
    }
    let steps = group(p, "feed", "Шаг / быстрый ход", &map::STEP, 4);
    let spindle = group(p, "spindle", "Шпиндель", &map::SPINDLE, 4);
    if width > 945. {
        out = out.push(row![steps, spindle].spacing(GAP))
    } else {
        out = out.push(steps).push(spindle)
    }
    let jog = group(p, "axes", "Клавиши осей", &map::JOG, 5);
    let adjust = group(
        p,
        "filter",
        "Корректоры подачи и оборотов",
        &map::OVERRIDES,
        3,
    );
    out = out.push(row![adjust, jog].spacing(GAP));
    out.into()
}
fn registers(p: &Panel, bank: char, names: &HashMap<String, &str>) -> El<'static> {
    let input = bank == 'X';
    let mut out = column![caption(
        if input { "kbd" } else { "pulse" },
        if input {
            "Входы X"
        } else {
            "Выходы Y"
        }
    )]
    .spacing(6);
    let mut header = row![space::horizontal().width(44)].spacing(4);
    for bit in (0..8).rev() {
        header = header.push(txt(bit.to_string(), 12., SUB).width(Fill).align_x(Center))
    }
    out = out.push(header.push(txt("HEX", 12., SUB).width(38).align_x(Center)));
    let bank_data = p
        .sample
        .as_ref()
        .map(|s| if input { &s.data.x } else { &s.data.y });
    for i in p.first..p.first + 16 {
        let value = bank_data.map(|bytes| bytes[i]);
        let mut r = row![
            txt(format!("{bank}{i}"), 13., INK)
                .font(rows::MONO)
                .width(44)
        ]
        .align_y(Center)
        .spacing(4);
        for bit in (0..8).rev() {
            let on = value.is_some_and(|v| v & (1 << bit) != 0);
            let (bg, fg) = if !on {
                (SOFT, SUB)
            } else if input {
                (TINT, VIOLET)
            } else {
                (MINT, GREEN)
            };
            let address = format!("{bank}{i}.{bit}");
            let name = names.get(&address).copied().unwrap_or("");
            let cell = container(bold(
                if value.is_none() {
                    "—"
                } else if on {
                    "1"
                } else {
                    "0"
                },
                13.,
                fg,
            ))
            .center_x(Fill)
            .center_y(24)
            .style(fill(bg, 6.));
            r = r.push(
                tooltip(
                    cell,
                    container(txt(format!("{address}  {name}"), 12., WHITE))
                        .padding([6, 9])
                        .style(fill(INK, 7.)),
                    tooltip::Position::FollowCursor,
                )
                .gap(8),
            )
        }
        out = out.push(
            r.push(
                txt(
                    value.map_or_else(|| "—".into(), |v| format!("{v:02X}")),
                    13.,
                    INK,
                )
                .font(rows::MONO)
                .align_x(Center)
                .width(38),
            ),
        );
    }
    block(out)
}
fn raw(p: &Panel) -> El<'static> {
    let mut changes = column![caption("history", "Последние изменения")].spacing(8);
    if p.changes.is_empty() {
        changes = changes.push(txt(tr("Изменений пока нет"), 13., SUB))
    }
    let mut names = HashMap::new();
    for s in p.mapped() {
        if let Some(b) = s.x {
            names.insert(b.address('X'), tr(s.name));
        }
        if let Some(b) = s.y {
            names.insert(b.address('Y'), tr(s.name));
        }
    }
    for (time, address, on) in &p.changes {
        let name = names.get(address).copied().unwrap_or("");
        changes = changes.push(
            row![
                txt(time.clone(), 13., SUB).font(rows::MONO).width(125),
                txt(address.clone(), 13., INK).font(rows::MONO).width(85),
                bold(name, 13., INK).width(Fill),
                badge(
                    if *on { "0 → 1" } else { "1 → 0" },
                    if *on { GREEN } else { SUB },
                    if *on { MINT } else { SOFT }
                )
            ]
            .align_y(Center),
        )
    }
    let mut ranges = Row::new().spacing(4);
    for first in (0..128).step_by(16) {
        let (bg, fg) = if first == p.first { (VIOLET, WHITE) } else { (WHITE, INK) };
        ranges = ranges.push(
            button(bold(format!("{first}–{}", first + 15), 12., fg).width(Fill).align_x(Center))
                .width(Fill)
                .padding([8, 1])
                .style(btn(bg, if first == p.first { VIOLET } else { TINT }, EDGE, fg, 7.))
                .on_press(msg(E::Range(first))),
        );
    }
    column![
        ranges,
        row![registers(p, 'X', &names), registers(p, 'Y', &names)].spacing(GAP),
        block(changes)
    ]
    .spacing(GAP)
    .into()
}
impl Studio {
    pub(super) fn cnc_panel_view(&self) -> El<'_> {
        let p = &self.cnc_panel;
        let width = self.width - self.sidebar_width() - 56.;
        let (label, fg, bg) = if p.error.is_some() {
            (
                if p.sample.is_some() {
                    tr("Последний снимок")
                } else {
                    tr("Ошибка чтения")
                },
                RED,
                color!(0xffe6eb),
            )
        } else if p.busy {
            (tr("Чтение со стойки…"), VIOLET, TINT)
        } else if p.watch && p.stale() {
            (tr("Данные устарели"), AMBER, color!(0xffedd5))
        } else if p.watch {
            (tr("Наблюдение"), GREEN, MINT)
        } else if p.sample.is_some() {
            (tr("Снимок"), SUB, color!(0xe4e9f4))
        } else {
            (tr("Нет данных"), SUB, SOFT)
        };
        let mut tools = row![
            badge(label, fg, bg),
            icon("shield", 15., GREEN),
            txt(tr("Только чтение"), 12., GREEN)
        ]
        .spacing(8)
        .align_y(Center);
        if width > 930.
            && p.watch
            && let Some(delta) = p.sample.as_ref().and_then(|s| s.interval)
        {
            tools = tools.push(txt(
                format!("{} {}", delta.as_millis(), tr("мс")),
                12.,
                SUB,
            ))
        }
        tools = tools.push(space::horizontal());
        if p.watch || p.busy {
            tools = tools.push(action(
                if p.watch {
                    tr("Приостановить")
                } else {
                    tr("Отмена")
                },
                "pause",
                false,
                msg(E::Stop),
            ))
        } else {
            tools = tools
                .push(action("F5", "refresh", false, msg(E::Read)))
                .push(action(tr("Наблюдать"), "pulse", true, msg(E::Watch)))
        }
        let mut tabs = row![
            tab(tr("Обзор"), !p.raw, E::Raw(false)),
            tab(tr("Сигналы PLC"), p.raw, E::Raw(true)),
            space::horizontal()
        ]
        .align_y(Center)
        .spacing(7);
        if width > 895. {
            tabs = tabs
                .push(dot(ACTIVE))
                .push(txt(tr("Лампа"), 13., GREEN))
                .push(icon("kbd", 16., VIOLET))
                .push(txt(tr("Вход активен"), 13., VIOLET))
                .push(space::horizontal());
        }
        tabs = tabs
            .push(txt(tr("Раскладка"), 12., SUB))
            .push(tab("980MDi-H", !p.standard, E::Standard(false)))
            .push(tab("980MDi", p.standard, E::Standard(true)));
        let mut content = Column::new().width(Fill).spacing(10).padding(2);
        if p.guide {
            content = content.push(dashboard_view::guide(self.lib.model,msg(E::Guide)))
        }
        if let Some(err) = &p.error {
            content = content.push(
                container(
                    row![
                        icon("warn", 17., RED),
                        txt(err.as_str(), 14., RED).width(Fill)
                    ]
                    .spacing(8),
                )
                .width(Fill)
                .padding(10)
                .style(fill(color!(0xffecf0), 10.)),
            );
        }
        if p.sample.is_some() {
            content = content
                .push(banner(p, &self.lib.net[0], width > 920.))
                .push(tabs);
            if width <= 895. {
                content = content.push(
                    row![
                        dot(ACTIVE),
                        txt(tr("Лампа"), 13., GREEN),
                        icon("kbd", 16., VIOLET),
                        txt(tr("Вход активен"), 13., VIOLET)
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
            }
            content = content.push(if p.raw { raw(p) } else { summary(p, width) });
            content=content.push(txt(tr("Короткие нажатия между опросами могут быть пропущены. Назначение сигналов зависит от Ladder."),13.,SUB).width(Fill))
        } else if !p.guide {
            content=content.push(container(column![tile("kbd",55.,LILAC,NIGHT2),bold("GSK 980MDi  /  980MDi-H",21.,WHITE),
                txt(format!("{}:6000",self.lib.net[0]),14.,PALE),
                txt(tr("F5 — разовый снимок. В режиме наблюдения основные данные обновляются примерно раз в секунду."),14.,PALE)
            ].spacing(13).align_x(Center)).center_x(Fill).padding(36).style(fill(DARK,16.)));
        }
        column![tools, list(content).id("panel-list")]
            .spacing(10)
            .into()
    }
}
