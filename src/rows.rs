use crate::i18n::tr;
// Fixed-height table and code view. Scroll events stay in Iced's scrollable.
use super::{Msg, Page, Preview, Studio, art, library, view::*};
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer,
    svg::{Handle, Renderer as _, Svg},
    text,
    text::Renderer as _,
    widget::{Tree, tree},
};
use iced::{Color, Event, Fill, Font, Length, Rectangle, Renderer, Size, Theme, color};
use std::time::{Duration, Instant};

pub const HEIGHT: f32 = 52.;
const LINE: f32 = 23.;
pub const MONO: Font = Font::with_name("Cascadia Mono");

fn visible(b: Rectangle, v: &Rectangle, step: f32, count: usize) -> std::ops::Range<usize> {
    let y = v.y - b.y;
    (((y / step).floor() as usize).min(count))
        ..((((y + v.height) / step).ceil() as usize).min(count))
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width: w,
        height: h,
    }
}
fn block(r: &mut Renderer, bounds: Rectangle, c: Color, radius: f32) {
    r.fill_quad(
        renderer::Quad {
            bounds,
            border: iced::border::rounded(radius),
            ..Default::default()
        },
        c,
    )
}
fn label(r: &mut Renderer, b: Rectangle, s: &str, font: Font, size: f32, ink: Color) {
    if s.is_empty() || b.width < 1. {
        return;
    }
    r.fill_text(
        text::Text {
            content: s.to_owned(),
            bounds: b.size(),
            size: iced::Pixels(size),
            line_height: text::LineHeight::Absolute(iced::Pixels(b.height)),
            font,
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: if s.is_ascii() {
                text::Shaping::Basic
            } else {
                text::Shaping::Advanced
            },
            wrapping: text::Wrapping::None,
        },
        b.position(),
        ink,
        b,
    );
}
fn draw_icon(r: &mut Renderer, h: &Handle, ink: Color, x: f32, y: f32, w: f32) {
    let b = rect(x, y, w, w);
    r.draw_svg(Svg::new(h.clone()).color(ink), b, b)
}
#[derive(Default)]
struct Click {
    modifiers: iced::keyboard::Modifiers,
    last: Option<(usize, Instant)>,
}
pub struct Files<'a>(pub &'a Studio);
impl Files<'_> {
    fn height(&self) -> f32 {
        self.0.items.len() as f32 * HEIGHT
    }
    fn hit(&self, b: Rectangle, cursor: mouse::Cursor) -> Option<(usize, f32)> {
        let p = cursor.position_in(b)?;
        let i = (p.y / HEIGHT) as usize;
        (i < self.0.items.len() && p.x < b.width - 6.).then_some((i, b.width - p.x))
    }
}
impl Widget<Msg, Theme, Renderer> for Files<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Click>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Click::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Length::Fixed(self.height()))
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(limits.max().width, self.height()))
    }
    fn update(
        &mut self,
        state: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        match event {
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
                state.state.downcast_mut::<Click>().modifiers = *m
            }
            Event::Window(iced::window::Event::Unfocused) => {
                state.state.downcast_mut::<Click>().modifiers = Default::default()
            }
            _ => {}
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(key)) = event
            && matches!(key, mouse::Button::Left | mouse::Button::Right)
            && let Some((i, edge)) = self.hit(layout.bounds(), cursor)
        {
            let click = state.state.downcast_mut::<Click>();
            let prev = click.last.take();
            let double = prev.is_some_and(|(j, time)| i == j && time.elapsed() < Duration::from_millis(380));
            let menu_position=|| {
                let mut at=cursor.position().unwrap_or_default();
                at.y-=viewport.y-layout.bounds().y;
                at
            };
            let action = if self.0.page == Page::Machine {
                let programs=self.0.machine_dir==crate::MachineDir::Programs;
                if *key == mouse::Button::Right && programs {
                    Msg::ProgramMenu(i,menu_position())
                }
                else if *key == mouse::Button::Right { Msg::AskDelete(Some(i)) }
                else if !programs || click.modifiers.control() || click.modifiers.shift() {
                    Msg::Extend(i, click.modifiers.control(), click.modifiers.shift())
                } else if double {
                    Msg::ProgramDoubleClick(i)
                } else {
                    click.last = Some((i, Instant::now()));
                    Msg::Pick(i)
                }
            } else if *key == mouse::Button::Right {
                Msg::More(i,menu_position())
            } else if edge < 48. {
                Msg::Star(i)
            } else if click.modifiers.control() || click.modifiers.shift() {
                Msg::Extend(i, click.modifiers.control(), click.modifiers.shift())
            } else if double {
                Msg::Preview(i)
            } else {
                click.last = Some((i, Instant::now()));
                Msg::Pick(i)
            };
            shell.publish(action);
            shell.capture_event()
        }
        if matches!(
            event,
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)
        ) {
            shell.request_redraw()
        }
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.hit(layout.bounds(), cursor).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
    fn draw(
        &self,
        _: &Tree,
        r: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let app = self.0;
        let b = layout.bounds();
        let hovered = self.hit(b, cursor);
        let x = b.x;
        let w = b.width;
        let doc = art::glyph("file");
        let star = art::glyph("star");
        let fav = art::glyph("fav");
        let warning = art::glyph("warn");
        let remote = app.page == Page::Machine;
        let wide = app.wide();
        for i in visible(b, viewport, HEIGHT, app.items.len()) {
            let f = &app.items[i];
            let y = b.y + i as f32 * HEIGHT;
            let selected = app.selection.paths.contains(&f.path);
            let hover = hovered.filter(|(j, _)| *j == i);
            let changed = f.meta.as_ref().and_then(|m| m.changed) == Some(true);
            if changed {
                let bg = if selected {
                    color!(0xffe6b2)
                } else if hover.is_some() {
                    color!(0xffefd1)
                } else {
                    color!(0xfff6e5)
                };
                block(r, rect(x, y, w, HEIGHT), bg, 0.);
                block(
                    r,
                    rect(x, y + 5., 4., HEIGHT - 10.),
                    if selected { PURPLE } else { color!(0xf09b21) },
                    2.,
                );
            } else if selected || hover.is_some() {
                block(
                    r,
                    rect(x, y, w, HEIGHT),
                    if selected { TINT } else { SOFT },
                    0.,
                );
                if selected {
                    block(r, rect(x, y + 6., 3., HEIGHT - 12.), PURPLE, 1.5)
                }
            }
            block(
                r,
                rect(x + 16., y + HEIGHT - 1., w - 32., 1.),
                LINE_COLOR,
                0.,
            );
            let missing = f.meta.as_ref().is_some_and(|m| m.missing);
            let cnc = f.name.to_ascii_lowercase().ends_with(".cnc");
            let (fg, bg) = if changed {
                (AMBER, color!(0xffe1a3))
            } else if missing {
                (AMBER, color!(0xfff1de))
            } else if !cnc {
                (SUB, color!(0xe9eff5))
            } else if selected {
                (PURPLE, color!(0xdddafe))
            } else {
                (PURPLE, color!(0xf1efff))
            };
            block(r, rect(x + 16., y + 11., 30., 30.), bg, 8.);
            draw_icon(
                r,
                if missing || changed { &warning } else { &doc },
                fg,
                x + 22.,
                y + 17.,
                18.,
            );
            let cols = app.columns(w);
            let l = |r: &mut Renderer, dx: f32, width: f32, s: &str, font: Font, c: Color| {
                label(r, rect(x + dx, y, width, HEIGHT), s, font, 13., c)
            };
            let name = short(&f.name, ((cols.0 - 64.) / 8.) as usize);
            let ink = if changed {
                AMBER
            } else if selected {
                VIOLET
            } else {
                INK
            };
            if wide || remote {
                l(r, 56., cols.0 - 62., &name, SEMI, ink);
            } else {
                label(
                    r,
                    rect(x + 56., y + 6., cols.0 - 62., 20.),
                    &name,
                    SEMI,
                    13.,
                    ink,
                );
                label(
                    r,
                    rect(x + 56., y + 26., cols.0 - 62., 18.),
                    &f.project,
                    REG,
                    11.5,
                    SUB,
                );
            }
            if !remote {
                if wide {
                    l(
                        r,
                        cols.0,
                        cols.1 - cols.0 - 5.,
                        &short(&f.project, ((cols.1 - cols.0 - 6.) / 8.) as usize),
                        REG,
                        SUB,
                    );
                }
                draw_icon(
                    r,
                    if f.favorite { &fav } else { &star },
                    if f.favorite || hover.is_some_and(|(_, d)| d < 48.) {
                        color!(0xf2a425)
                    } else {
                        color!(0x7785a0)
                    },
                    x + w - 34.,
                    y + 18.,
                    16.,
                );
            }
            let size = match &f.meta {
                Some(m) if m.missing => tr("Нет файла").into(),
                Some(m) => library::size(m.bytes),
                None => "…".into(),
            };
            l(
                r,
                cols.1,
                cols.2 - cols.1 - 3.,
                &size,
                REG,
                if missing { AMBER } else { SUB },
            );
            if !remote {
                let stamp = f
                    .meta
                    .as_ref()
                    .map_or("…", |m| if m.missing { "—" } else { &m.date });
                if let Some((date, time)) = stamp.split_once("  ") {
                    label(r, rect(x + cols.2, y + 6., 94., 20.), date, REG, 13., SUB);
                    label(r, rect(x + cols.2, y + 26., 94., 18.), time, MONO, 12., SUB);
                } else {
                    l(r, cols.2, 94., stamp, REG, SUB);
                }
            }
        }
    }
}

pub struct Code<'a>(pub &'a Preview);
impl Code<'_> {
    fn height(&self) -> f32 {
        self.0.lines.len() as f32 * LINE + 22.
    }
}
impl Widget<Msg, Theme, Renderer> for Code<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Fixed(self.height()))
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.0.width as f32 * 7.62 + 72., self.height()))
    }
    fn draw(
        &self,
        _: &Tree,
        r: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let body = rect(b.x, b.y + 11., b.width, b.height);
        for i in visible(body, viewport, LINE, self.0.lines.len()) {
            let y = body.y + i as f32 * LINE;
            let s = &self.0.lines[i];
            label(
                r,
                rect(b.x + 7., y, 40., LINE),
                &format!("{:>4}", i + 1),
                MONO,
                11.5,
                color!(0xa4b2d0),
            );
            let x = b.x + 51.;
            let mut off = 0.;
            for word in s.split_inclusive(char::is_whitespace) {
                let width = word.chars().count() as f32 * 7.62;
                if x + off > viewport.x + viewport.width {
                    break;
                }
                if x + off + width >= viewport.x && !word.trim().is_empty() {
                    let ink = if s.trim_start().starts_with(['(', ';']) {
                        color!(0x85a197)
                    } else {
                        match word.as_bytes()[0] {
                            b'O' | b'%' => color!(0xffc48a),
                            b'G' => color!(0xb6a2ff),
                            b'M' | b'T' => color!(0xff9cae),
                            b'X' | b'Y' | b'Z' | b'R' | b'I' | b'J' => color!(0x80e8d4),
                            b'N' => color!(0x91baff),
                            b'S' | b'F' | b'P' => color!(0xffd18c),
                            _ => color!(0xdce6fa),
                        }
                    };
                    label(r, rect(x + off, y, width + 5., LINE), word, MONO, 13., ink);
                }
                off += width;
            }
        }
    }
}
