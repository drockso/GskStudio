use super::*;
use crate::dashboard::{Dashboard, Event as E, Probe, Section};
use crate::gskrm::telemetry::{AlarmItem, Snapshot};
use iced::widget::{column, pick_list};

const DARK: Color = color!(0x192341);
const TEAL: Color = color!(0x00766a);
const MINT: Color = color!(0x90f4d8);
const FAINT: Color = color!(0xc2cdea);
const GAP: f32 = 12.;
fn msg(e: E) -> Msg {
    Msg::Dashboard(e)
}
fn val<T: ToString>(x: Option<T>) -> String {
    x.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}
fn number(x: f32) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
fn num(x: Option<f32>) -> String {
    val(x.map(number))
}
fn pct(x: Option<f32>) -> String {
    val(x.map(|v| format!("{}%", number(v))))
}
fn total_minutes(raw: u32, seconds: bool) -> u32 {
    raw / if seconds { 60 } else { 60_000 }
}
fn clock(x: Option<u32>, seconds: bool) -> String {
    val(x.map(|raw| {
        let mins = total_minutes(raw, seconds);
        format!("{} {} {:02} {}", mins / 60, tr("ч"), mins % 60, tr("мин"))
    }))
}
#[test]
fn cumulative_machine_time() {
    assert_eq!(total_minutes(522_347_000, false), 145 * 60 + 5);
    assert_eq!(total_minutes(90_119, true), 25 * 60 + 1);
    assert_eq!(total_minutes(59_999, false), 0);
    assert_eq!(clock(None, false), "—");
}
fn mode(v: Option<u32>) -> String {
    val(v.map(|n| {
        crate::dashboard::mode_label(n)
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("#{n}"))
    }))
}
fn state(v: Option<u32>) -> String {
    val(v.map(|n| {
        crate::dashboard::state_label(n)
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("#{n}"))
    }))
}
fn section<'a>(content: impl Into<El<'a>>) -> El<'a> {
    container(content)
        .width(Fill)
        .padding(16)
        .style(card)
        .into()
}
fn heading<'a>(key: &str, label: &'static str) -> Row<'a, Msg> {
    row![icon(key, 18., VIOLET), bold(label, 15., INK)]
        .spacing(8)
        .align_y(Center)
}
fn bars<'a>(v: Option<f32>, accent: Color) -> El<'a> {
    let Some(value) = v else {
        return container(space::horizontal())
            .height(6)
            .style(fill(LINE_COLOR, 3.))
            .into();
    };
    let n = (value.clamp(0., 100.) * 10.) as u16;
    let mut r = Row::new().height(6);
    if n > 0 {
        r = r.push(
            container(space::horizontal())
                .height(6)
                .width(Length::FillPortion(n))
                .style(fill(accent, 3.)),
        )
    }
    if n < 1000 {
        r = r.push(space::horizontal().width(Length::FillPortion(1000 - n)))
    }
    container(r).width(Fill).style(fill(LINE_COLOR, 3.)).into()
}
fn spark(d: &Dashboard, k: usize) -> Option<svg::Handle> {
    let mut series: Vec<_> = d
        .points
        .iter()
        .rev()
        .map(|p| p[k])
        .map_while(|v| v)
        .collect();
    if series.len() < 2 {
        return None;
    }
    series.reverse();
    let max = series.iter().map(|x| x.abs()).fold(1f32, f32::max);
    let points = series
        .iter()
        .enumerate()
        .map(|(i, x)| {
            format!(
                "{:.1},{:.1}",
                1. + (i as f32) * 94. / (series.len() - 1) as f32,
                27. - x.abs() / max * 24.
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let c = if k == 0 { "#594bd5" } else { "#008572" };
    let y = 27. - series.last()?.abs() / max * 24.;
    Some(svg::Handle::from_memory(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="32" viewBox="0 0 100 32"><polygon points="1,30 {points} 95,30" fill="{c}" fill-opacity="0.10"/><polyline points="{points}" fill="none" stroke="{c}" stroke-width="2" stroke-linejoin="round"/><circle cx="95" cy="{y}" r="3" fill="{c}"/></svg>"#).into_bytes()))
}
fn rate<'a>(d: &Dashboard, s: &Snapshot, k: usize, wide: bool) -> El<'a> {
    let (label, key, base, c, bg) = if k == 0 {
        (tr("Подача"), "feed", 0, VIOLET, TINT)
    } else {
        (tr("Шпиндель"), "spindle", 3, TEAL, color!(0xe1f6f1))
    };
    let unit = if k == 1 {
        tr("об/мин")
    } else {
        match (
            s.g.contains(&20),
            s.g.contains(&21),
            s.g.contains(&95),
            s.g.contains(&94),
        ) {
            (false, true, false, true) => tr("мм/мин"),
            (false, true, true, false) => tr("мм/об"),
            (true, false, false, true) => "in/min",
            (true, false, true, false) => "in/rev",
            _ => "F",
        }
    };
    let actual = num(s.rates[base + 1]);
    let mut title = row![
        tile(key, 30., c, bg),
        bold(label, 14., INK),
        space::horizontal()
    ]
    .spacing(8)
    .align_y(Center);
    if let Some(chart) = spark(d, k) {
        title = title.push(svg(chart).width(if wide { 94 } else { 62 }).height(30))
    }
    let measure = row![
        bold(
            actual.clone(),
            if actual.len() > 8 { 20. } else { 27. },
            INK
        ),
        txt(unit, 13., SUB)
    ]
    .spacing(7)
    .align_y(iced::Alignment::End);
    let ov = s.rates[base + 2];
    let detail = row![
        txt(format!("{} {}", tr("Задано"), num(s.rates[base])), 12., SUB),
        space::horizontal(),
        bold(pct(ov), 13., c)
    ]
    .align_y(Center);
    section(column![title, measure, detail, bars(ov, c)].spacing(9))
}
fn key_value<'a>(label: &'static str, v: String) -> El<'a> {
    row![
        txt(label, 13., SUB).width(Fill),
        txt(v, 14., INK).font(rows::MONO)
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}
fn axes<'a>(s: &Snapshot, wide: bool) -> El<'a> {
    let mut c = column![heading("axes", tr("Координаты")), line(LINE_COLOR)].spacing(8);
    let mut columns = row![txt(tr("Ось"), 12., SUB).width(62)].spacing(5);
    for title in [
        tr("Станок"),
        tr("Абсолютные"),
        tr("Относительные"),
        tr("Остаток"),
    ] {
        columns = columns.push(
            txt(title, 12., SUB)
                .width(Fill)
                .align_x(iced::Alignment::End),
        );
    }
    c = c.push(container(columns).padding([0, 8]));
    let mut count = 0;
    for (i, &axis) in s.axes.iter().enumerate() {
        if !axis.is_ascii_alphabetic() {
            continue;
        }
        let unit = match s.units.get(i) {
            Some(0) => tr("мм"),
            Some(1) => "in",
            Some(2) => "°",
            _ => "",
        };
        let axis_name = row![
            bold((axis as char).to_string(), 16., VIOLET),
            txt(unit, 11., SUB)
        ]
        .spacing(6)
        .align_y(Center)
        .width(62);
        let mut r = row![axis_name].align_y(Center).spacing(5);
        for col in [2, 0, 1, 3] {
            let value = s.coord[col]
                .get(i)
                .map(|&x| format!("{:.*}", s.precision.unwrap_or(3), x))
                .unwrap_or_else(|| "—".into());
            let px = if value.len() > 10 {
                13.
            } else if wide {
                17.
            } else {
                15.
            };
            r = r.push(
                txt(value, px, if col == 0 { VIOLET } else { INK })
                    .font(rows::MONO)
                    .width(Fill)
                    .align_x(iced::Alignment::End),
            );
        }
        c = c.push(
            container(r)
                .width(Fill)
                .padding(8)
                .style(fill(if count % 2 == 0 { SOFT } else { WHITE }, 7.)),
        );
        count += 1;
    }
    if count == 0 {
        c = c.push(txt("—", 16., SUB))
    }
    section(c)
}
fn work_offsets<'a>(d: &Dashboard, s: &Snapshot) -> El<'a> {
    let mut head = heading("axes", tr("Рабочие смещения"))
        .push(badge("G54–G59", VIOLET, TINT))
        .push(space::horizontal());
    if let Some(w) = &d.work {
        head = head.push(txt(w.at.clone(), 12., SUB))
    }
    if !d.busy {
        head = head.push(small("refresh", tr("Обновить"), msg(E::ReloadWork), false))
    }
    let mut body = column![head, line(LINE_COLOR)].spacing(4);
    let Some(w) = &d.work else {
        return section(body.push(txt(
            if d.busy || d.watch {
                tr("Чтение со стойки…")
            } else {
                tr("Нет данных")
            },
            14.,
            SUB,
        )));
    };
    if w.axes.is_empty() {
        return section(body.push(txt(tr("Нет данных"), 14., SUB)));
    }
    let mut header = row![space::horizontal().width(60)];
    for axis in &w.axes {
        header = header.push(
            bold(axis.to_string(), 13., SUB)
                .width(Fill)
                .align_x(iced::Alignment::End),
        )
    }
    body = body.push(container(header).padding([2, 10]));
    for (i, values) in w.values.iter().enumerate() {
        let g = 54 + i as u16;
        let active = s.g.contains(&g);
        let fg = if active { VIOLET } else { INK };
        let mut r = row![bold(format!("G{g}"), 14., fg).width(60)];
        for v in values {
            let value = v
                .map(|x| format!("{:.*}", s.precision.unwrap_or(3), x))
                .unwrap_or_else(|| "—".into());
            r = r.push(
                txt(value, 15., fg)
                    .font(rows::MONO)
                    .width(Fill)
                    .align_x(iced::Alignment::End),
            )
        }
        body = body.push(container(r).width(Fill).padding([6, 10]).style(fill(
            if active {
                TINT
            } else if i % 2 == 0 {
                SOFT
            } else {
                WHITE
            },
            7.,
        )));
    }
    section(body)
}
fn alarm_line<'a>(item: &'a AlarmItem) -> El<'a> {
    let color = if item.warning { AMBER } else { RED };
    let mut r = row![
        icon("warn", 16., color),
        bold(format!("#{}", item.number), 13., color),
        txt(item.message.as_str(), 14., INK).width(Fill)
    ]
    .spacing(10)
    .align_y(Center);
    if let Some(t) = item
        .epoch
        .and_then(|ts| chrono::DateTime::from_timestamp(ts as i64, 0))
    {
        r = r.push(txt(
            t.with_timezone(&chrono::Local)
                .format("%d.%m.%Y %H:%M")
                .to_string(),
            12.,
            SUB,
        ))
    }
    r.into()
}
fn code_group<'a>(s: &'a Snapshot, width: f32) -> El<'a> {
    let mut items = column![heading("code", tr("Активные G- и M-коды"))].spacing(8);
    let tokens =
        s.g.iter()
            .map(|v| format!("G{v:02}"))
            .chain(s.m.iter().map(|v| format!("M{v:02}")))
            .collect::<Vec<_>>();
    let n = (((width - 36.) / 65.) as usize).max(3);
    for chunk in tokens.chunks(n) {
        let mut r = Row::new().spacing(6);
        for token in chunk {
            let g = token.starts_with('G');
            let desc = crate::explain::describe(token, Model::Mdi);
            let name = desc.first().map_or("", |x| x.1);
            let pill =
                container(txt(token.clone(), 13., if g { VIOLET } else { TEAL }).font(rows::MONO))
                    .center_x(56)
                    .padding([5, 2])
                    .style(fill(if g { TINT } else { color!(0xe1f6f1) }, 6.));
            r = r.push(tip(pill, name));
        }
        items = items.push(r)
    }
    if tokens.is_empty() {
        items = items.push(txt("—", 16., SUB))
    }
    section(items)
}
pub(super) fn guide<'a>(model:Model,close: Msg) -> El<'a> {
    if model!=Model::Mdi{return section(column![workspace_view::connection_help(model),action(tr("Закрыть"),"x",false,close)].spacing(12))}
    let text=workspace::instructions(model,false);
    let mut bits = row![txt("0780", 15., INK).font(rows::MONO)]
        .spacing(6)
        .align_y(Center);
    for bit in (0..=7).rev() {
        let (fg, bg) = if bit == 4 {
            (WHITE, VIOLET)
        } else {
            (SUB, SOFT)
        };
        let label = if bit == 4 {
            "BIT4 · GLINK".to_owned()
        } else {
            format!("BIT{bit}")
        };
        bits = bits.push(badge(label, fg, bg));
    }
    let steps=column![
        heading("info",tr("Как включить GSKRM")).push(space::horizontal()).push(small("x",tr("Закрыть"),close,false)),
        txt(text[1],14.,INK),
        row![badge("1",VIOLET,TINT),bold(text[0],14.,INK)].spacing(9).align_y(Center),
        row![badge("2",VIOLET,TINT),txt(text[2],14.,INK)].spacing(9).align_y(Center),
        bits,
        txt(text[3],14.,INK),
        row![badge("3",VIOLET,TINT),txt(text[4],14.,INK).width(Fill)].spacing(9).align_y(Center),
        txt(text[5],13.,AMBER)
    ].spacing(10);
    section(steps)
}

fn banner<'a>(s: &Snapshot, wide: bool) -> El<'a> {
    let state_color = match s.state {
        Some(2) => MINT,
        Some(3) => color!(0xffd690),
        _ => WHITE,
    };
    let name = s
        .program
        .as_deref()
        .filter(|v| !v.is_empty())
        .unwrap_or("—");
    let status = row![
        badge(mode(s.mode), WHITE, color!(0x424e7a)),
        bold(state(s.state), 14., state_color)
    ]
    .spacing(9)
    .align_y(Center);
    let mut program = column![
        status,
        bold(short(name, if wide { 24 } else { 15 }), 25., WHITE)
    ]
    .spacing(8);
    if let Some(main) = s
        .main
        .as_ref()
        .filter(|m| !m.is_empty() && m.as_str() != name)
    {
        program = program.push(txt(
            format!("{}  {}", tr("Главная УП"), short(main, 20)),
            12.,
            FAINT,
        ));
    }
    let metric = |label: &'static str, value: String| {
        column![
            txt(label, 12., FAINT),
            txt(value, 20., WHITE).font(rows::MONO)
        ]
        .spacing(9)
    };
    let mut hero = Row::new()
        .align_y(Center)
        .spacing(if wide { 26 } else { 16 });
    if wide {
        hero = hero.push(svg(art::mill()).width(130).height(72))
    }
    let (a, b) = s
        .alarms
        .map_or(("—".to_string(), "—".to_string()), |(a, b)| {
            (a.to_string(), b.to_string())
        });
    let alert = s.alarms.is_some_and(|(a, b)| a > 0 || b > 0) || s.emergency == Some(1);
    let color = if alert {
        color!(0xffb5aa)
    } else if s.alarms.is_some() {
        MINT
    } else {
        FAINT
    };
    let alarm = button(
        column![
            row![
                icon(if alert { "warn" } else { "info" }, 15., color),
                bold(tr("Аварии"), 13., color),
                icon("right", 13., FAINT)
            ]
            .spacing(6)
            .align_y(Center),
            txt(format!("{}   ·   {} {}", a, b, tr("предупр.")), 13., WHITE)
        ]
        .spacing(8),
    )
    .padding([11, 14])
    .style(btn(
        color!(0x293655),
        color!(0x374568),
        color!(0x414f6c),
        WHITE,
        10.,
    ))
    .on_press(msg(E::Section(Section::Alarms)));
    hero = hero
        .push(program.width(Fill))
        .push(metric(tr("Строка"), val(s.line)))
        .push(metric(tr("Кадр"), val(s.block.map(|n| format!("N{n}")))))
        .push(metric(
            tr("Инструмент"),
            val(s.tool.map(|(t, _)| format!("T{t:02}"))),
        ))
        .push(alarm);
    container(hero)
        .padding([16, 20])
        .width(Fill)
        .style(fill(DARK, 16.))
        .into()
}
fn stats<'a>(s: &Snapshot) -> El<'a> {
    let mut rows = column![
        heading("history", tr("Счётчики")),
        line(LINE_COLOR),
        key_value(tr("Детали"), val(s.parts)),
        key_value(tr("Корректор"), val(s.tool.map(|(_, h)| h))),
        key_value(tr("Группа инструмента"), val(s.group))
    ]
    .spacing(10);
    if let Some(v) = s.groups {
        rows = rows.push(key_value(tr("Групп"), v.to_string()));
    }
    section(rows)
}
fn overrides<'a>(s: &Snapshot) -> El<'a> {
    section(
        column![
            heading("filter", tr("Коррекции")),
            key_value(tr("Быстрый ход"), pct(s.rates[6])),
            bars(s.rates[6], VIOLET),
            key_value("JOG", pct(s.rates[7])),
            key_value(
                tr("Маховик"),
                val(s.rates[8].map(|v| format!("×{}", number(v))))
            )
        ]
        .spacing(9),
    )
}
fn times<'a>(s: &Snapshot, seconds: bool) -> El<'a> {
    section(
        column![
            heading("history", tr("Время")),
            line(LINE_COLOR),
            key_value(tr("Работа"), clock(s.runtime, seconds)),
            key_value(tr("Резание"), clock(s.cutting, seconds))
        ]
        .spacing(10),
    )
}
fn field_name(field: crate::gskrm::telemetry::Field) -> &'static str {
    use crate::gskrm::telemetry::Field::*;
    match field {
        Mode => tr("Режим ЧПУ"),
        State => tr("Статус ЧПУ"),
        Emergency => tr("Аварийный останов"),
        Main => tr("Главная УП"),
        Program | Running => tr("Текущая УП"),
        Line => tr("Строка"),
        Block => tr("Кадр"),
        Names | AxisCount => tr("Оси"),
        Precision => tr("Точность координат"),
        Units => tr("Единицы осей"),
        Work(..) => tr("Рабочие смещения"),
        Position(0) => tr("Абсолютные"),
        Position(1) => tr("Относительные"),
        Position(2) => tr("Станок"),
        Position(_) => tr("Остаток"),
        Parts => tr("Детали"),
        Tool => tr("Инструмент"),
        Runtime => tr("Работа"),
        Cutting => tr("Резание"),
        Rate(0..=2) => tr("Подача"),
        Rate(3..=5) => tr("Шпиндель"),
        Rate(6) => tr("Быстрый ход"),
        Rate(7) => "JOG",
        Rate(_) => tr("Маховик"),
        G => "G",
        M => "M",
        Alarms | Alarm(_) => tr("Активные аварии"),
        LogCount | Log(_) => tr("История аварий"),
        OffsetCount | Offset(..) => tr("Корректоры"),
        Group | GroupLife(_) | Used(..) | ToolState(..) => tr("Группа инструмента"),
        Groups => tr("Групп"),
        ToolsPerGroup => tr("Инструменты"),
        Access => tr("Права GSKRM"),
        Files => tr("Файлы на станке"),
        PitchCount | Pitch(_) => tr("Компенсация шага"),
        Param(..) => tr("Параметр ЧПУ"),
        Diagnostic(..) => tr("Диагностический номер"),
        Plc(..) | PlcK | PanelBank(_) => tr("Регистр PLC"),
    }
}

fn diagnostics<'a>(d: &'a Dashboard, s: &'a Snapshot) -> El<'a> {
    let perm = match s.access {
        Some(0) => tr("Нет доступа"),
        Some(1) => tr("Только чтение"),
        Some(2) => tr("Чтение и запись"),
        _ => "—",
    };
    let mut meta = column![
        heading("machine", tr("Контроллер")),
        line(LINE_COLOR),
        key_value(tr("Модель"), s.model.clone()),
        key_value(tr("Права GSKRM"), perm.to_string()),
        key_value(tr("Файлы на станке"), val(s.files)),
        key_value(tr("Корректоры"), val(s.offsets)),
        key_value(tr("Компенсация шага"), val(s.pitch_count)),
        key_value("EMG", val(s.emergency)),
        key_value(
            tr("Время чтения"),
            val(d
                .sample
                .as_ref()
                .map(|x| format!("{} ms", x.elapsed.as_millis())))
        )
    ]
    .spacing(10);
    if let Some(period) = d.sample.as_ref().and_then(|sample| sample.interval) {
        meta = meta.push(key_value(
            tr("Интервал обновления"),
            format!("{} ms", period.as_millis()),
        ));
    }
    let mut form = column![
        heading("search", tr("Чтение по номеру")),
        line(LINE_COLOR),
        pick_list(&[Probe::Diagnostic, Probe::Plc][..], Some(d.probe), |p| msg(E::Select(p)))
            .style(pick_style)
            .menu_style(pick_menu)
            .font(ui_font())
            .text_size(14)
            .padding(10)
            .width(Fill)
    ]
    .spacing(10);
    let mut fields = row![
        field(tr("Номер"), &d.index, |x| msg(E::Index(x)))
            .on_submit(msg(E::Inspect))
            .width(Fill)
    ]
    .spacing(8);
    if let Some(label) = d.probe.extra() {
        fields = fields.push(
            field(
                if matches!(d.probe, Probe::Parameter | Probe::Diagnostic) {
                    "0"
                } else {
                    label
                },
                &d.extra,
                |x| msg(E::Extra(x)),
            )
            .on_submit(msg(E::Inspect))
            .width(Fill),
        );
        form = form.push(txt(format!("{}   /   {label}", tr("Номер")), 13., SUB))
    }
    form = form.push(fields);
    if d.watch {
        form = form.push(txt(
            tr("Приостановите наблюдение для разового запроса."),
            13.,
            AMBER,
        ));
    } else {
        let ready = !d.busy && d.field().is_some();
        form = form.push(
            action(tr("Прочитать"), "download", ready, msg(E::Inspect))
                .on_press_maybe(ready.then_some(msg(E::Inspect))),
        );
    }
    if let Some(answer) = &d.answer {
        form = form.push(bold(answer.as_str(), 16., VIOLET));
    }
    form = form.push(txt(
        tr("Значения в единицах контроллера. Для PLC укажите числовой тип адреса из SDK."),
        12.,
        SUB,
    ));
    let mut body = column![
        row![
            section(
                meta.push(line(LINE_COLOR)).push(
                    heading("history", tr("Единицы счётчиков"))
                        .push(space::horizontal())
                        .push(tip(
                            workspace_view::chip("s", d.raw_seconds, msg(E::Scale(true))),
                            tr("Исходные значения в секундах")
                        ))
                        .push(tip(
                            workspace_view::chip("ms", !d.raw_seconds, msg(E::Scale(false))),
                            tr("Исходные значения в миллисекундах")
                        ))
                )
            ),
            section(form)
        ]
        .spacing(GAP)
    ]
    .spacing(GAP);
    if !s.unavailable.is_empty() {
        let mut missing =
            column![heading("info", tr("Недоступные функции")), line(LINE_COLOR)].spacing(8);
        let mut seen = std::collections::HashSet::new();
        for (f, reason) in &s.unavailable {
            let label = field_name(*f);
            if seen.insert((label, reason)) {
                missing = missing.push(key_value(label, reason.clone()));
            }
        }
        body = body.push(section(missing));
    }
    body.into()
}
fn alarms<'a>(d: &'a Dashboard, s: &'a Snapshot) -> El<'a> {
    let mut active = column![heading("warn", tr("Активные аварии")), line(LINE_COLOR)].spacing(12);
    if s.alarms == Some((0, 0)) {
        active = active.push(bold(tr("Нет активных аварий"), 14., GREEN))
    } else if let Some((a, w)) = s.alarms {
        let total = a.saturating_add(w);
        if total > s.messages.len() as u32 {
            active = active.push(txt(
                format!("{}   {} / {}", tr("Показано"), s.messages.len(), total),
                14.,
                AMBER,
            ));
        }
    } else {
        active = active.push(txt(tr("Нет данных"), 14., SUB))
    }
    for item in &s.messages {
        active = active.push(alarm_line(item))
    }
    let mut head = heading("history", tr("История аварий"))
        .push(badge(val(s.log_count), VIOLET, TINT))
        .push(space::horizontal());
    if !d.busy && !d.watch {
        head = head.push(action(tr("Прочитать"), "refresh", false, msg(E::History)))
    }
    let mut history = column![head, line(LINE_COLOR)].spacing(12);
    if d.watch {
        history = history.push(txt(
            tr("Приостановите наблюдение для разового запроса."),
            13.,
            SUB,
        ))
    } else if d.log_sample.is_none() && d.log_progress.is_none() {
        history = history.push(txt(tr("Загрузить весь журнал аварий ЧПУ."), 13., SUB))
    }
    if let Some((n, total)) = d.log_progress {
        history = history
            .push(txt(format!("{n} / {total}"), 14., VIOLET))
            .push(bars(Some(100. * n as f32 / total.max(1) as f32), VIOLET));
    }
    if let Some(saved) = &d.log_sample {
        const PAGE: usize = 50;
        let items = &saved.data.log;
        let total = saved.data.log_count.unwrap_or_default() as usize;
        let pages = items.len().div_ceil(PAGE).max(1);
        let page = d.log_page.min(pages - 1);
        let mut nav = row![
            txt(
                format!("{}   ·   {} / {}", saved.at, items.len(), total),
                14.,
                if items.len() == total { SUB } else { AMBER }
            ),
            space::horizontal()
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        if page > 0 {
            nav = nav.push(action("‹", "", false, msg(E::LogPage(page - 1))))
        }
        if pages > 1 {
            nav = nav.push(txt(format!("{} / {}", page + 1, pages), 14., INK))
        }
        if page + 1 < pages {
            nav = nav.push(action("›", "", false, msg(E::LogPage(page + 1))))
        }
        history = history.push(nav);
        for item in items.iter().skip(page * PAGE).take(PAGE) {
            history = history.push(alarm_line(item))
        }
    }
    column![section(active), section(history)]
        .spacing(GAP)
        .into()
}

impl Studio {
    pub(super) fn status_view(&self) -> El<'_> {
        let d = &self.dashboard;
        let width = self.width - self.sidebar_width() - 56.;
        let wide = width >= 950.;
        let stale = d.watch
            && d.sample
                .as_ref()
                .is_some_and(|x| x.received.elapsed() >= crate::dashboard::STALE_AFTER);
        let (label, fg, bg) = if d.error.is_some() {
            (
                if d.sample.is_some() {
                    tr("Последний снимок")
                } else {
                    tr("Ошибка чтения")
                },
                RED,
                color!(0xffe6eb),
            )
        } else if d.busy {
            (tr("Чтение со стойки…"), VIOLET, TINT)
        } else if stale {
            (tr("Данные устарели"), AMBER, color!(0xffedd5))
        } else if d.watch {
            (tr("Наблюдение"), GREEN, color!(0xd8f7ed))
        } else if d.sample.is_some() {
            (tr("Снимок"), SUB, color!(0xe4e9f4))
        } else {
            (tr("Нет данных"), SUB, SOFT)
        };
        let mut status = row![
            badge(label, fg, bg),
            txt(format!("{}:6000", self.lib.net[0]), 13., INK).font(rows::MONO)
        ]
        .spacing(10)
        .align_y(Center);
        if let Some(sample) = &d.sample {
            status = status.push(txt(sample.at.as_str(), 13., SUB).font(rows::MONO));
            if wide {
                status = status.push(bold(sample.data.model.as_str(), 13., INK))
            }
        }
        status = status.push(space::horizontal());
        if d.watch || d.busy {
            status = status.push(action(
                if d.watch {
                    tr("Приостановить")
                } else {
                    tr("Отмена")
                },
                "pause",
                false,
                msg(E::Stop),
            ));
        } else {
            status = status
                .push(action("F5", "refresh", false, msg(E::Read)))
                .push(action(tr("Наблюдать"), "pulse", true, msg(E::Watch)));
        }
        let mut content = Column::new().spacing(GAP).width(Fill).padding(2);
        if d.guide {
            content = content.push(guide(self.lib.model,msg(E::Guide)))
        }
        if let Some(err) = &d.error {
            content = content.push(
                container(
                    row![
                        icon("warn", 18., RED),
                        txt(err.as_str(), 14., RED).width(Fill)
                    ]
                    .spacing(9),
                )
                .padding(12)
                .width(Fill)
                .style(fill(color!(0xffedef), 10.)),
            );
        }
        let Some(sample) = &d.sample else {
            if !d.guide {
                content=content.push(container(column![svg(art::mill()).width(215).height(112),
                    bold(if d.busy{tr("Чтение со стойки…")}else{tr("Статус ЧПУ")},23.,WHITE),
                    txt(tr("F5 — разовый снимок. В режиме наблюдения основные данные обновляются примерно раз в секунду."),14.,FAINT),
                    action(tr("Как включить GSKRM"),"info",false,msg(E::Guide))
                ].spacing(16).align_x(Center)).center_x(Fill).padding(36).style(fill(DARK,16.)));
            }
            return column![status, list(content).id("status-list")]
                .spacing(GAP)
                .into();
        };
        let s = &sample.data;
        if s.emergency == Some(1) {
            content = content.push(bold(tr("Аварийный останов"), 17., RED));
        }
        content = content.push(banner(s, wide));
        match d.section {
            Section::Overview => {
                if let Some(item) = s.messages.first() {
                    content = content.push(section(alarm_line(item)))
                }
                content = content.push(
                    row![rate(d, s, 0, wide), rate(d, s, 1, wide), overrides(s)].spacing(GAP),
                );
                if wide {
                    let left = column![axes(s, wide), work_offsets(d, s)]
                        .width(Length::FillPortion(2))
                        .spacing(GAP);
                    let right = column![
                        stats(s),
                        times(s, d.raw_seconds),
                        code_group(s, width * 0.32)
                    ]
                    .width(Fill)
                    .spacing(GAP);
                    content = content.push(row![left, right].spacing(GAP));
                } else {
                    content = content
                        .push(axes(s, wide))
                        .push(work_offsets(d, s))
                        .push(code_group(s, width))
                        .push(row![stats(s), times(s, d.raw_seconds)].spacing(GAP))
                }
            }
            Section::Alarms => content = content.push(alarms(d, s)),
            Section::Details => content = content.push(diagnostics(d, s)),
        }
        content = content.push(txt(
            tr("Показания получены последовательно. Состояние станка проверяйте на панели ЧПУ."),
            12.,
            SUB,
        ));
        column![status, list(content).id("status-list")]
            .spacing(10)
            .into()
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a graphics adapter; draws only synthetic data"]
fn dashboard_preview() {
    use iced_core::{
        Rectangle, Size,
        layout::{Layout, Limits},
        mouse::Cursor,
        renderer::{Headless, Renderer as _, Style},
        widget::Tree,
    };
    let mut r = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        REG,
        iced::Pixels(14.),
        None,
    ))
    .unwrap();
    let mut app = Studio {
        page: Page::Status,
        ..Default::default()
    };
    app.lib.net[0] = "192.0.2.1".into();
    app.lib.model = Model::Mdi;
    let d = &mut app.dashboard;
    let mut data = Snapshot {
        model: "GSK980MDi".into(),
        program: Some("O1006".into()),
        line: Some(128),
        block: Some(730),
        axes: b"XYZ".to_vec(),
        tool: Some((7, 7)),
        state: Some(2),
        mode: Some(1),
        parts: Some(794),
        runtime: Some(522_347_000),
        cutting: Some(3_370_000),
        alarms: Some((0, 0)),
        rates: [
            Some(800.),
            Some(720.),
            Some(90.),
            Some(6000.),
            Some(6000.),
            Some(100.),
            Some(75.),
            Some(150.),
            Some(1.),
        ],
        g: vec![90, 15, 69, 21, 40, 49, 94, 98, 50, 0, 150, 55, 64, 105],
        m: vec![3, 8],
        ..Default::default()
    };
    data.coord = [
        vec![40.002, 70.004, 267.],
        vec![0.215, 0.630, -1.03],
        vec![131.13, -195.66, -0.047],
        vec![0., 0., 12.403],
    ];
    d.sample = Some(Arc::new(crate::dashboard::Sample {
        data,
        at: "18:54:01".into(),
        received: std::time::Instant::now(),
        elapsed: std::time::Duration::from_millis(352),
        interval: Some(std::time::Duration::from_millis(1001)),
    }));
    d.work = Some(Arc::new(crate::dashboard::WorkOffsets {
        axes: vec!['X', 'Y', 'Z'],
        at: "18:54:01".into(),
        values: std::array::from_fn(|i| {
            vec![Some(-350. + i as f32 * 45.), Some(-124.328), Some(0.)]
        }),
    }));
    d.watch = true;
    for i in 0..27 {
        d.points.push_back([
            Some(300. + (i as f32 * 0.7).sin() * 165. + i as f32 * 8.),
            Some(if i < 7 { 560. * i as f32 } else { 6000. }),
        ]);
    }
    let mut bit_bounds = None;
    for (name, width, height) in [
        ("overview", 1440, 940),
        ("compact", 1060, 660),
        ("details", 1200, 850),
        ("guide", 1180, 800),
        ("offline", 1060, 660),
        ("mcpoff", 1060, 660),
        ("mcpon", 1290, 875),
        ("panel", 1360, 830),
        ("panelsmall", 1060, 660),
        ("panelraw", 1240, 880),
        ("programmenu", 1280, 800),
        ("localmenu", 1280, 800),
        ("remotetab", 1280, 800),
        ("changes", 1360, 830),
        ("changessmall",1060,660),
        ("changesreview",1060,720),
        ("changesbits",1060,720),
        ("changesguide",1360,890),
        ("changestallidle",1400,1150),
        ("changestall",1400,1150),
        ("changestallother",1400,1150),
        ("changescompact",1060,660),
        ("tools",1060,660),
        ("plc",1060,660),
        ("plcbits",1060,660),
        ("plcwrite",1060,660),
        ("plct",1060,660),
        ("servo",1060,660),
        ("servoguide",1060,660),
        ("servobackup",1060,660),
        ("journal",1060,660),
        ("macros",1060,660),
        ("settings",1060,660),
        ("snapshots",1060,660),
        ("favoritesempty",1060,660),
        ("favorites",1360,830),
        ("favoritesoff",1060,660),
    ] {
        if name.starts_with("panel") {
            app.page = Page::Panel;
            app.cnc_panel.raw = name == "panelraw";
            app.cnc_panel.watch = true;
            app.cnc_panel.sample = Some(Arc::new(crate::cnc_panel::Sample {
                data: crate::gskrm::telemetry::PanelData {
                    mode: 0,
                    state: 1,
                    x: [0; 128],
                    y: { let mut y = [0; 128]; y[18..30].copy_from_slice(&[1, 0, 10, 0, 2, 128, 0, 7, 2, 0, 0, 0]); y },
                },
                at: "13:12:34.120".into(),
                received: std::time::Instant::now(),
                interval: Some(std::time::Duration::from_secs(1)),
            }));
        }
        if name.starts_with("mcp") {
            app.page = Page::Mcp;
            app.mcp.port = "8765".into();
            if name == "mcpon" {
                app.mcp.mock_online();
            }
        }
        if name=="programmenu" {
            let entries=(1001..1015).map(|i|gsk::client::DirEntry{name:format!("O{i}.CNC"),size:16000,mode:0x100600}).collect();
            app.remote=Some([(MachineDir::Programs,Ok(entries))].into_iter().collect());
            let _=app.navigate(Page::Machine);
            let _=app.update(Msg::ProgramMenu(5,iced::Point::new(495.,510.)));
        }
        if name=="localmenu" {
            app.page=Page::All;
            app.modal=Dialog::File(iced::Point::new(495.,510.));
        }
        if name=="remotetab" {
            app.modal=Dialog::None;
            app.editor.show_remote(editor::remote_edit::Source{net:app.lib.net.clone(),name:"O1006.CNC".into()},b"%\nO1006 (TEST)\nM30\n%".to_vec()).unwrap();
        }
        if name.starts_with("changes") {
            app.editor.active = false;
            app.page = Page::Changes;
            app.modal = Dialog::None;
            use crate::{changes::{Entry, Origin, Sample, Status}, gskrm::data::{Kind, Scalar, Target}};
            let bit_preview = name.starts_with("changestall")
                || matches!(name, "changesbits" | "changesguide" | "changesreview" | "changescompact");
            if bit_preview {
                app.lib.model = Model::Mdi;
                let _ = app.change_event(crate::changes::Event::Kind(Kind::SetParamValue));
                let _ = app.change_event(crate::changes::Event::Index("0701".into()));
            }
            let p = &mut app.changes;
            let sample = Sample {
                ip: [192,0,2,1].into(), model:"980MDi-H".into(), at:std::time::Instant::now(),
                target: Target{kind:Kind::SetParamBitValue,index:if bit_preview {701} else {777},axis:Some(if bit_preview {0} else {2}),bit:Some(3)},
                raw: Scalar::Integer(117),
            };
            p.rows = [Origin::MCP, Origin::GUI].into_iter().enumerate().map(|(i,source)| Entry {
                id: i.to_string(), time:format!("2026-12-01T10:0{}:00+00:00",5-i), source,
                ip:sample.ip, model:sample.model.clone(),
                target:Target{kind:Kind::SetMacroValue,index:501-i as u16,axis:None,bit:None},
                before:"2.5".into(), requested:"1.25".into(), observed:Some("1.25".into()),
                raw_before:None,raw_expected:None,raw_observed:None,status:Status::Verified,error:None,
            }).collect();
            p.kind = sample.target.kind;
            if !bit_preview {
                p.index = "0777".into();
                p.axis = 2;
            }
            p.parameters_hidden = name == "changesbits";
            p.bit = "3".into();
            p.value = "1".into();
            p.review = (name=="changesreview").then(||sample.review("1").unwrap());
            p.sample = Some(sample);
            if name == "changescompact" || name.starts_with("changestall") {
                p.parameter_query.clear();
            }
            if name == "changestallidle" {
                p.bit.clear();
                p.value.clear();
            } else if name == "changestallother" {
                p.bit = "7".into();
            }
            if name == "changesguide" {
                p.sample = None;
                p.bit.clear();
                p.value.clear();
            }
        }
        match name{
            "tools"=>{
                app.changes.review=None;
                app.changes.sample=None;
                app.changes.index.clear();
                app.changes.kind=crate::gskrm::data::Kind::SetToolOffsetL;
                app.workspace.tool=Some((1..=32).map(|number| workspace::ToolRow{
                    number,group:None,values:if number==3 {["102.287","0.001","1.2","-0.01"]} else {["0","0","0","0"]}.map(str::to_string).to_vec(),at:"18:54:01".into()
                }).collect());
            }
            "plc" | "plcbits" | "plcwrite" | "plct" => {
                app.modal=Dialog::None;
                app.page = Page::Plc;
                app.lib.model = Model::Mdi;
                let b = if name=="plct" {crate::plc::Bank::T} else {crate::plc::Bank::K};
                app.workspace.plc.bank = b;
                let mut ld = crate::ld2::Ladder {path:"/user/LDFILE/SAMPLE.LD2".into(),..Default::default()};
                for (i,key) in ["RESB","RSJG","MTCC","OVRI","SPVO","SDST","MTSS","SPDR"].iter().enumerate(){
                    ld.bits.insert((10,i as u8),crate::ld2::Symbol{code:key.to_string(),description:format!("Sample ladder comment for bit {i}")});
                }
                app.workspace.plc.query=if matches!(name,"plcbits"|"plcwrite") {"K10".into()}else{String::new()};
                app.workspace.plc.samples[b as usize] = Some(crate::plc::Sample{
                    at:"12:20:00".into(),values:(0..=b.last()).map(|i|i32::from(i)*5%256).collect(),ladder:Some(Ok(ld))
                });
                if name=="plcwrite" {let _=app.plc_event(crate::plc::Event::Edit(10,3));}
            }
            "servo" | "servoguide" | "servobackup"=>{
                use crate::servo::{Axis,Drive,Snapshot};
                app.page=Page::Servo;
                app.workspace.servo.guide=name=="servoguide";
                app.workspace.servo.files=name=="servobackup";
                app.workspace.servo.live=Some(Snapshot{at:"12:20:00".into(),warnings:vec![],
                    drives:"XYZ".chars().map(|axis|Drive{slot:String::new(),axis:Some(axis),drive:None,motor:Some("130SJT-M060D(A9II)".into()),load:Some(0.00348),backlash:Some(0.005)}).collect(),
                    axes:"XYZACB".chars().enumerate().map(|(i,name)|Axis{index:i as u8,name,parameters:[15,16,22,23,24,31,32,34,42,43].into_iter().zip([2097152,625,10000,100,400,10000,200,5,100,15000]).collect()}).collect()
                });
            }
            "journal"=>app.page=Page::History,
            "macros"=>{
                app.page=Page::Macros;
                app.macros.result=Some(Ok(("GSK980MDi".into(),vec![Ok(Some(2.969)),Ok(Some(-298.701)),Ok(None)])));
            }
            "settings"=>{let _=app.modal(Dialog::Settings);}
            "snapshots"=>{app.modal=Dialog::None;app.page=Page::Data;}
            "favoritesempty" | "favorites" | "favoritesoff" => {
                let mut demo = Studio::default();
                demo.lib.model = Model::Mdi;
                let id = demo.lib.create(0, "Top milling".into());
                demo.lib.folders[0].custom_name = true;
                demo.lib.folders[0].files = (1000..1015)
                    .map(|n| PathBuf::from(format!("O{n}.CNC")))
                    .collect();
                if name != "favoritesempty" {
                    demo.lib.stars.insert("O1006.CNC".into());
                    demo.lib.stars.insert("O1007.CNC".into());
                }
                demo.workspace.favorites = name != "favoritesoff";
                let _ = demo.navigate(Page::Folder(id));
                app = demo;
            }
            _=>()
        }
        app.width = width as f32;
        app.height = height as f32;
        app.dashboard.section = if name == "details" {
            Section::Details
        } else {
            Section::Overview
        };
        if name == "offline" {
            app.dashboard.sample = None;
            app.dashboard.error = Some("TCP connect · timeout".into());
        }
        app.dashboard.guide = matches!(name, "guide" | "offline");
        app.dashboard.watch = matches!(name, "overview" | "details");
        let size = Size::new(app.width, app.height);
        let bounds = Rectangle::with_size(size);
        r.reset(bounds);
        let mut el = app.view();
        let mut tree = Tree::new(el.as_widget());
        let node = el
            .as_widget_mut()
            .layout(&mut tree, &r, &Limits::new(size, size));
        let mut events = Vec::new();
        el.as_widget_mut().update(
            &mut tree,
            &iced::Event::Window(iced::window::Event::RedrawRequested(
                iced::time::Instant::now(),
            )),
            Layout::new(&node),
            Cursor::Unavailable,
            &r,
            &mut iced_core::clipboard::Null,
            &mut iced_core::Shell::new(&mut events),
            &bounds,
        );
        el.as_widget().draw(
            &tree,
            &mut r,
            &Theme::Light,
            &Style::default(),
            Layout::new(&node),
            Cursor::Unavailable,
            &bounds,
        );
        if matches!(name,"programmenu"|"localmenu") {
            for key in [iced::mouse::Button::Left,iced::mouse::Button::Right] {
                events.clear();
                el.as_widget_mut().update(
                    &mut tree,
                    &iced::Event::Mouse(iced::mouse::Event::ButtonPressed(key)),
                    Layout::new(&node),
                    Cursor::Available(iced::Point::new(324.,355.)),
                    &r,&mut iced_core::clipboard::Null,
                    &mut iced_core::Shell::new(&mut events),&bounds,
                );
                assert!(matches!(events.as_slice(),[Msg::DismissMenu]),"{name} {key:?} {events:?}");
            }
        }
        if name.starts_with("changestall") {
            fn find_bits(layout: Layout<'_>) -> Option<Rectangle> {
                let rect = layout.bounds();
                if rect.height < 90. && rect.width > 600. && layout.children().count() == 8 {
                    return Some(rect);
                }
                layout.children().find_map(find_bits)
            }
            let rect = find_bits(Layout::new(&node)).expect("bit buttons");
            assert_eq!(rect, *bit_bounds.get_or_insert(rect), "{name}");
        }
        let rgba = Headless::screenshot(&mut r, Size::new(width, height), 1., Color::WHITE);
        assert_eq!(rgba.len(), (width * height * 4) as usize);
        std::fs::write(format!("target/{name}-{width}-{height}.rgba"), rgba).unwrap();
        if matches!(name, "changescompact" | "plc") {
            use iced_core::widget::{Id, Operation, operation::{Scrollable, scrollable::AbsoluteOffset}};
            struct CheckScroll { id:Id, offset:Option<f32>, set:bool }
            impl Operation for CheckScroll {
                fn traverse(&mut self, f:&mut dyn FnMut(&mut dyn Operation)){f(self)}
                fn scrollable(&mut self,id:Option<&Id>,_:Rectangle,_:Rectangle,translation:iced_core::Vector,state:&mut dyn Scrollable){
                    if id==Some(&self.id){
                        self.offset=Some(translation.y);
                        if self.set {state.scroll_to(AbsoluteOffset{x:None,y:Some(360.)});}
                    }
                }
            }
            let mut check=CheckScroll{id:Id::new(if name=="plc" {"plc-table"}else{"change-parameters"}),offset:None,set:true};
            el.as_widget_mut().operate(&mut tree,Layout::new(&node),&r,&mut check);
            drop(el);
            check.set=false;
            let saved = app.changes.sample.take();
            for busy in [true,false] {
                app.busy=busy.then(||(Action::Stat,Arc::new(AtomicBool::new(false)),tr("Прочитать").into()));
                if !busy {app.changes.sample=saved.clone();}
                let mut updated=app.view();
                tree.diff(updated.as_widget());
                let layout=updated.as_widget_mut().layout(&mut tree,&r,&Limits::new(size,size));
                check.offset=None;
                updated.as_widget_mut().operate(&mut tree,Layout::new(&layout),&r,&mut check);
                assert_eq!(check.offset,Some(360.),"{name}, busy={busy}");
            }
        }
    }
}
