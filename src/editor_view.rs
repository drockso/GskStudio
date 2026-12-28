use super::*;
use crate::editor::{Event as E, Tool};
use crate::nc_text as text_editor;
use Msg::Ed;
use iced::{advanced::text::Highlighter, widget::column};

struct GCode(usize);
impl Highlighter for GCode {
    type Settings = usize;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(std::ops::Range<usize>, Color)>;
    fn new(_: &usize) -> Self {
        Self(0)
    }
    fn update(&mut self, _: &usize) {
        self.0 = 0
    }
    fn current_line(&self) -> usize {
        self.0
    }
    fn change_line(&mut self, line: usize) {
        self.0 = self.0.min(line)
    }
    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        self.0 += 1;
        let mut spans = Vec::new();
        let mut i = 0;
        let b = line.as_bytes();
        while i < b.len() {
            let start = i;
            let c = b[i].to_ascii_uppercase();
            i += 1;
            let color = match c {
                b'(' | b';' => {
                    i = if c == b';' {
                        b.len()
                    } else {
                        line[i..].find(')').map_or(b.len(), |j| i + j + 1)
                    };
                    color!(0x85ae96)
                }
                b'A'..=b'Z' | b'#' | b'%' => {
                    while i < b.len()
                        && (b[i].is_ascii_digit() || matches!(b[i], b'.' | b'+' | b'-'))
                    {
                        i += 1
                    }
                    match c {
                        b'N' => DIM,
                        b'G' => color!(0xbba5ff),
                        b'M' => color!(0xff90bc),
                        b'%' | b'O' | b'T' => color!(0xffbf72),
                        b'F' | b'S' => color!(0x6ad8c4),
                        b'#' => color!(0xffe185),
                        b'X' | b'Y' | b'Z' => color!(0x94d7ff),
                        _ => PALE,
                    }
                }
                _ => continue,
            };
            spans.push((start..i, color))
        }
        spans.into_iter()
    }
}

fn control(label: &'static str, hint: &'static str, event: E) -> El<'static> {
    tip(
        button(bold(label, 13., SUB))
            .padding([9, 10])
            .style(plain)
            .on_press(Ed(event)),
        hint,
    )
}

impl Studio {
    pub(super) fn editor_view(&self) -> El<'_> {
        let w = &self.editor;
        let Some(doc) = w.current() else {
            return self.library_view();
        };
        let mut tabs = Row::new().align_y(Center).spacing(4);
        // Keep the active tab visible even when the CAM job has many outputs.
        let visible = ((self.width - 328.) / 224.).floor().max(1.) as usize;
        let start = (w.index + 1).saturating_sub(visible);
        for (i, d) in w.docs.iter().enumerate().skip(start).take(visible) {
            let mut label = short(&d.name(), 16);
            if d.dirty {
                label.insert_str(0, "• ")
            }
            if d.conflict {
                label.insert_str(0, "! ")
            }
            let fg=if i==w.index {WHITE}else{PALE};
            let mut title=Row::new().align_y(Center).spacing(6);
            if d.remote.is_some(){ title=title.push(icon("cnc",19.,fg)).push(bold("CNC",11.,fg)); }
            let tab = button(title.push(bold(label, 13., fg)))
                .style(side_btn(i == w.index))
                .padding([9, 13])
                .on_press(Ed(E::Tab(i)));
            tabs = tabs.push(
                container(
                    row![tab, small("x", tr("Закрыть"), Ed(E::CloseTab(i)), true)].align_y(Center),
                )
                .style(fill(if i == w.index { PURPLE } else { NIGHT2 }, 9.)),
            )
        }
        let head = row![
            button(
                row![
                    icon("library", 17., PALE),
                    bold(tr("Все файлы"), 13., WHITE)
                ]
                .spacing(9)
                .align_y(Center)
            )
            .style(side_btn(false))
            .padding(9)
            .on_press(Ed(E::Leave)),
            small("up", "←", Ed(E::Tab(w.index.saturating_sub(1))), true),
            tabs,
            space::horizontal(),
            small(
                "down",
                "→",
                Ed(E::Tab((w.index + 1).min(w.docs.len() - 1))),
                true
            ),
            small("plus", "Ctrl + N", Ed(E::New), true),
            container(space::vertical())
                .height(22)
                .width(1)
                .style(fill(color!(0x414968), 0.)),
            tip(
                button(icon("x", 19., WHITE))
                    .padding(7)
                    .style(btn(NIGHT2, RED, Color::TRANSPARENT, WHITE, 8.))
                    .on_press(Ed(E::Leave)),
                tr("Закрыть редактор")
            ),
        ]
        .spacing(6)
        .align_y(Center)
        .padding([10, 14]);
        let bar = row![
            small("open", tr("Открыть файл"), Ed(E::Open), false),
            action(if doc.remote.is_some(){tr("Сохранить на станке")}else{tr("Сохранить")}, "save", true, Ed(E::Save(false))),
            control(tr("Сохранить как…"), "Ctrl + Shift + S", E::Save(true)),
            control("↶", "Ctrl + Z", E::History(false)),
            control("↷", "Ctrl + Y", E::History(true)),
            small("search", tr("Найти"), Ed(E::Tool(Tool::Find)), false),
            control(tr("Заменить"), "Ctrl + H", E::Tool(Tool::Replace)),
            small(
                "folder",
                tr("Структура программы"),
                Ed(E::ToggleOutline),
                false
            ),
            control("N10", tr("Нумерация кадров"), E::Tool(Tool::Blocks)),
            control("−", "Ctrl + −", E::Zoom(-1)),
            control("+", "Ctrl + +", E::Zoom(1)),
            space::horizontal(),
            control("SolidCAM", "SolidCAM", E::Tool(Tool::Cam)),
            if doc.remote.is_some(){icon("cnc",20.,PURPLE)}else{tip(
                action(tr("Отправить на станок"), "send", false, Ed(E::Send)),
                "Ctrl + Space"
            )}
        ]
        .spacing(4)
        .align_y(Center)
        .padding([9, 16]);
        let mut layout = column![
            container(head).style(fill(NIGHT, 0.)),
            container(bar).style(fill(WHITE, 0.))
        ];
        if w.tool != Tool::None {
            let mut tools = Row::new().spacing(9).padding([10, 18]).align_y(Center);
            match w.tool{
                Tool::Cam=>{
                    tools=tools.push(column![
                        bold("SolidCAM   /   GCode Generation   /   GCode Editing",13.,INK),
                        txt("Editor for GCode files (*.tap)    ·    Open generated GCode    ·    Multi-document editor",12.,SUB)
                    ].spacing(5)).push(space::horizontal()).push(action(tr("Копировать путь"),"copy",true,Ed(E::CopyPath)))
                }
                Tool::Blocks=>{
                    tools=tools.push(bold(tr("Нумерация кадров"),14.,INK)).push(txt("N10   N20   N30   …",13.,SUB))
                        .push(action(tr("Перенумеровать"),"",true,Ed(E::Number(true))))
                        .push(action(tr("Убрать номера"),"",false,Ed(E::Number(false)))).push(space::horizontal())
                }
                _=>{
                    let goto=w.tool==Tool::Line;
                    tools=tools.push(text_input(if goto{tr("Номер строки")}else{tr("Найти")},&w.query)
                        .id("nc-find").on_input(|s|Ed(E::Query(s))).on_submit(Ed(E::Next(false))).style(input_style).padding(10));
                    if !goto{
                        tools=tools.push(small("up","Shift + F3",Ed(E::Next(true)),false));
                    }
                    tools=tools.push(small(if goto{"right"}else{"down"},"Enter",Ed(E::Next(false)),false));
                    if w.tool==Tool::Replace{
                        tools=tools.push(text_input(tr("Заменить на"),&w.replacement).on_input(|s|Ed(E::Replacement(s))).on_submit(Ed(E::Replace(false))).style(input_style).padding(10))
                            .push(action(tr("Заменить"),"",false,Ed(E::Replace(false))))
                            .push(action(tr("Заменить всё"),"",true,Ed(E::Replace(true))))
                    }else if !goto{tools=tools.push(control(tr("Заменить"),"Ctrl + H",E::Tool(Tool::Replace)))}
                }
            }
            layout = layout.push(
                container(tools.push(small("x", "Esc", Ed(E::Tool(Tool::None)), false)))
                    .style(fill(SOFT, 0.)),
            )
        }
        if doc.conflict {
            layout = layout.push(
                container(
                    row![
                        icon("warn", 17., AMBER),
                        bold(tr("Файл изменён на диске. Сохраните копию."), 13., AMBER),
                        space::horizontal(),
                        action(tr("Сохранить как…"), "save", false, Ed(E::Save(true)))
                    ]
                    .spacing(10)
                    .align_y(Center),
                )
                .padding([7, 20])
                .style(fill(color!(0xfff4db), 0.)),
            )
        }
        let pos = doc.content.cursor().position;
        let col = doc
            .content
            .line(pos.line)
            .and_then(|l| l.text.get(..pos.column).map(|p| p.chars().count()))
            .unwrap_or(0);
        let mut code = text_editor::TextEditor::<_, Msg, Theme, iced::Renderer>::new(&doc.content)
            .scrollbar(|e| {
                let b = e.buffer();
                let scroll = b.scroll();
                let h = b.metrics().line_height;
                (
                    scroll.line as f32 + scroll.vertical / h,
                    b.size().1.unwrap_or(0.) / h,
                )
            })
            .id("nc-edit")
            .height(Fill)
            .padding(iced::Padding::from([16, 24]))
            .font(rows::MONO)
            .size(16. + w.zoom as f32)
            .highlight_with::<GCode>(w.index, |color, _| {
                iced::advanced::text::highlighter::Format {
                    color: Some(*color),
                    font: None,
                }
            })
            .key_binding(|event| {
                let ctrl = event.modifiers.command();
                let binding = text_editor::Binding::from_key_press(event);
                if ctrl && matches!(binding, Some(text_editor::Binding::Insert(_))) {
                    None
                } else {
                    binding
                }
            })
            .style(|_, _| text_editor::Style {
                background: INK.into(),
                border: Border::default(),
                placeholder: DIM,
                value: WHITE,
                selection: color!(0x4a5188),
            });
        if !w.closing && self.modal == Dialog::None && self.busy.is_none() {
            code = code.on_action(|a| Ed(E::Edit(a)))
        }
        let status = row![
            icon(if doc.remote.is_some() {"cnc"}else{"code"}, 16., LILAC),
            txt(
                short(
                    &doc.path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| doc.remote.as_ref().map(|s|s.location()).unwrap_or_else(||doc.name())),
                    ((self.width - 515.) / 8.) as usize
                ),
                12.,
                PALE
            ),
            space::horizontal(),
            tip(
                button(bold(
                    format!(
                        "{} {} / {}   ·   {}",
                        tr("Строка"),
                        pos.line + 1,
                        doc.content.line_count(),
                        col + 1
                    ),
                    12.,
                    WHITE
                ))
                .style(side_btn(false))
                .on_press(Ed(E::Tool(Tool::Line))),
                "Ctrl + G"
            ),
            txt(doc.encoding(), 12., DIM)
        ]
        .padding([7, 18])
        .spacing(12)
        .align_y(Center);
        let mut body = row![code].height(Fill);
        if !w.hide_outline && !doc.outline.is_empty() {
            let width = self.panels.outline_width(self.width);
            let visible = doc
                .outline_items(self.panels.hide_comments)
                .collect::<Vec<_>>();
            let active = visible.iter().rposition(|(n, _, _)| *n <= pos.line);
            let mut list = Column::new().spacing(4).padding([6, 10]);
            for (i, (n, name, note)) in visible.into_iter().enumerate() {
                let selected = active == Some(i);
                let header: El = if name.is_empty() {
                    icon("info", 15., if selected { WHITE } else { color!(0x85ae96) })
                } else {
                    bold(name.as_str(), 14., if selected { WHITE } else { LILAC })
                        .font(rows::MONO)
                        .into()
                };
                let mut label = column![
                    row![
                        header,
                        space::horizontal(),
                        txt((n + 1).to_string(), 12., if selected { WHITE } else { DIM })
                    ]
                    .align_y(Center)
                ]
                .spacing(4);
                if !note.is_empty() {
                    label = label.push(txt(
                        short(note, ((width - 64.) / 7.) as usize * 3),
                        12.,
                        if selected { WHITE } else { PALE },
                    ))
                }
                let item = button(label)
                    .width(Fill)
                    .padding([9, 12])
                    .style(side_btn(selected))
                    .on_press(Ed(E::Go(*n)));
                list = list.push(if note.is_empty() {
                    El::from(item)
                } else {
                    tooltip(
                        item,
                        container(txt(note.as_str(), 13., INK))
                            .max_width(420)
                            .padding(10)
                            .style(card),
                        tooltip::Position::FollowCursor,
                    )
                    .gap(10)
                    .into()
                });
            }
            let title = row![
                bold(tr("Структура программы"), 12., PALE),
                space::horizontal(),
                small("x", tr("Закрыть"), Ed(E::ToggleOutline), true)
            ]
            .align_y(Center)
            .padding([8, 12]);
            let comments = container(
                checkbox(!self.panels.hide_comments)
                    .label(tr("Блоки комментариев"))
                    .size(15)
                    .text_size(12)
                    .text_shaping(iced::advanced::text::Shaping::Advanced)
                    .style(|_, status| checkbox::Style {
                        text_color: Some(PALE),
                        ..checkbox::primary(&Theme::Dark, status)
                    })
                    .on_toggle(|v| Ed(E::ShowComments(v))),
            )
            .padding([5, 13]);
            body = body.push(self.divider(panels::Side::Outline)).push(
                container(column![
                    title,
                    comments,
                    scrollable(list).id("nc-outline").height(Fill)
                ])
                .height(Fill)
                .width(width)
                .style(fill(NIGHT, 0.)),
            )
        }
        layout = layout.push(body);
        let mut hints = Row::new().spacing(7);
        if let Some(current) = doc.content.line(pos.line) {
            let decoded = explain::describe(&current.text, self.lib.model);
            if decoded.is_empty() && current.text.trim_start().starts_with(['(', ';']) {
                hints = hints.push(txt(explain::label("note"), 13., DIM));
            }
            for (word, meaning) in decoded {
                hints = hints.push(
                    container(
                        row![
                            bold(word, 13., color!(0xffce8a)).font(rows::MONO),
                            txt(meaning, 13., WHITE)
                        ]
                        .spacing(8)
                        .align_y(Center),
                    )
                    .padding([6, 10])
                    .style(fill(NIGHT2, 6.)),
                )
            }
        }
        layout = layout.push(
            container(
                row![
                    column![
                        bold(format!("{} {}", tr("Строка"), pos.line + 1), 13., LILAC),
                        txt(self.lib.model.to_string(), 12., DIM)
                    ]
                    .spacing(6)
                    .width(117),
                    scrollable(hints.wrap())
                        .id("nc-hints")
                        .width(Fill)
                        .height(72)
                ]
                .spacing(10),
            )
            .padding([10, 18])
            .style(fill(NIGHT, 0.)),
        );

        if !w.message.is_empty() && !w.closing {
            layout = layout.push(container(txt(&w.message, 13., color!(0xffce8a))).padding([6, 22]))
        }
        let base = container(layout.push(container(status).style(fill(NIGHT, 0.))))
            .height(Fill)
            .style(fill(INK, 0.));
        if !w.closing {
            return base.into();
        }
        let mut prompt = column![
            bold(tr("Сохранить изменения?"), 19., INK),
            txt(doc.remote.as_ref().map(|s|s.location()).unwrap_or_else(||doc.name()), 14., SUB)
        ]
        .spacing(15);
        if !w.message.is_empty() {
            prompt = prompt.push(txt(&w.message, 13., RED))
        }
        let buttons = row![
            action(tr("Отмена"), "", false, Ed(E::Cancel)),
            action(tr("Не сохранять"), "", false, Ed(E::Discard)),
            action(
                if doc.remote.is_some() {
                    tr("Сохранить на станке")
                } else if doc.conflict {
                    tr("Сохранить как…")
                } else {
                    tr("Сохранить")
                },
                "save",
                true,
                Ed(E::Save(doc.conflict))
            )
        ]
        .spacing(10);
        let dialog = container(prompt.push(buttons)).style(card).padding(24);
        stack![
            base,
            opaque(center(dialog).style(fill(color!(0x0d152b, 0.68), 0.)))
        ]
        .into()
    }
}
