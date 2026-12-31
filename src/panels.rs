use crate::{El, Msg, Studio, library};
use iced::{
    Color, Event, Fill, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer,
        widget::{Tree, tree},
    },
    color, window,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Navigation,
    Projects,
    Preview,
    Outline,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Panels {
    navigation: Option<f32>,
    left: Option<f32>,
    right: Option<f32>,
    outline: Option<f32>,
    pub hide_comments: bool,
    normal_size: Option<[f32; 2]>,
    pub maximized: bool,
}
pub const MIN_SIZE: Size = Size::new(1060., 660.);
pub const GUTTER: f32 = 18.;
const TABLE_MIN: f32 = 396.;
const RIGHT_MIN: f32 = 314.;
const LEFT_MIN: f32 = 211.;
const MARGINS: f32 = 48. + GUTTER;

impl Panels {
    pub fn window_size(&self) -> Size {
        let [w, h] = self.normal_size.unwrap_or([1360., 830.]);
        Size::new(w.max(MIN_SIZE.width), h.max(MIN_SIZE.height))
    }

    pub fn remember_window(&mut self, size: Size, maximized: bool) {
        // A minimized window can report a zero client area.
        if size.width <= 0. || size.height <= 0. {
            return;
        }
        self.maximized = maximized;
        if !maximized {
            self.normal_size = Some([size.width, size.height]);
        }
    }

    pub fn load() -> Self {
        library::save_path()
            .ok()
            .and_then(|path| std::fs::read(path.with_file_name("panels.json")).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = library::save_path()?.with_file_name("panels.json");
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    fn widths(&self, w: f32) -> (f32, f32) {
        let max = w - MARGINS - TABLE_MIN;
        let left = self
            .left
            .unwrap_or(if w < 1200. { 211. } else { 240. })
            .clamp(LEFT_MIN, (max - RIGHT_MIN).clamp(LEFT_MIN, 480.));
        let right = self
            .right
            .unwrap_or((w * 0.274).clamp(RIGHT_MIN, 432.))
            .clamp(RIGHT_MIN, (max - left).max(RIGHT_MIN));
        (left, right)
    }
    fn limit_outline(w: f32, width: f32) -> f32 {
        width.round().clamp(220., (w - GUTTER - 480.).max(220.))
    }
    pub fn outline_width(&self, w: f32) -> f32 {
        Self::limit_outline(w, self.outline.unwrap_or(222.))
    }
    pub fn reset_layout(&mut self) {
        self.left=None; self.right=None; self.outline=None; self.navigation=None;
    }
    pub fn navigation_height(&self, h: f32) -> f32 {
        let default = if h < 740. { 169. } else if h < 810. { 189. } else { 209. };
        // Reserve room for branding, project header, tree and footer.
        self.navigation
            .unwrap_or(default)
            .clamp(84., (h - 332.).max(84.))
    }
    fn change(&mut self, extent: f32, side: Side, desired: Option<f32>) {
        let w = extent;
        let (left, right) = self.widths(w);
        let max = w - MARGINS - TABLE_MIN;
        match side {
            Side::Navigation => {
                self.navigation = desired.map(|v| v.round().clamp(84., (extent - 332.).max(84.)))
            }
            Side::Outline => self.outline = desired.map(|width| Self::limit_outline(w, width)),
            Side::Projects => {
                self.left = desired.map(|n| {
                    n.round()
                        .clamp(LEFT_MIN, (max - right).clamp(LEFT_MIN, 480.))
                })
            }
            Side::Preview => {
                self.right =
                    desired.map(|n| n.round().clamp(RIGHT_MIN, (max - left).max(RIGHT_MIN)))
            }
        }
    }
}

impl Studio {
    pub fn sidebar_width(&self) -> f32 {
        self.panels.widths(self.width).0
    }
    pub fn inspector_width(&self) -> f32 {
        self.panels.widths(self.width).1
    }
    pub fn files_width(&self) -> f32 {
        self.width - self.sidebar_width() - self.inspector_width() - MARGINS
    }
    pub fn resize_panel(&mut self, side: Side, width: Option<f32>, commit: bool) {
        self.panels.change(
            if side == Side::Navigation {
                self.height
            } else {
                self.width
            },
            side,
            width,
        );
        if !self.headless
            && commit
            && let Err(e) = self.panels.save()
        {
            self.notice = crate::i18n::render("Не удалось сохранить ширину панелей. {e}", &[&e])
        }
    }
    pub fn divider(&self, side: Side) -> El<'static> {
        let width = match side {
            Side::Navigation => self.panels.navigation_height(self.height),
            Side::Projects => self.sidebar_width(),
            Side::Preview => self.inspector_width(),
            Side::Outline => self.panels.outline_width(self.width),
        };
        El::new(Divider { side, width })
    }
}

struct Divider {
    side: Side,
    width: f32,
}
#[derive(Default)]
struct State {
    start: Option<(f32, f32)>,
    last_press: Option<Instant>,
    moved: Option<f32>,
    hover: bool,
}
impl Widget<Msg, Theme, Renderer> for Divider {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        if self.side == Side::Navigation {
            Size::new(Fill, Length::Fixed(GUTTER))
        } else {
            Size::new(Length::Fixed(GUTTER), Fill)
        }
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.size().width, self.size().height, Size::ZERO))
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let hover = cursor.is_over(layout.bounds());
        if hover != state.hover {
            state.hover = hover;
            shell.request_redraw()
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if hover => {
                if state
                    .last_press
                    .take()
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(380))
                {
                    shell.publish(Msg::PanelWidth(self.side, None, true));
                } else if let Some(p) = cursor.position() {
                    state.start = Some((
                        if self.side == Side::Navigation {
                            p.y
                        } else {
                            p.x
                        },
                        self.width,
                    ));
                    state.last_press = Some(Instant::now());
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.start.is_some() => {
                // Absolute pointer movement remains accurate beyond the narrow handle.
                let (origin, width) = state.start.unwrap();
                let delta = if self.side == Side::Navigation {
                    position.y
                } else {
                    position.x
                } - origin;
                if delta.abs() > 2. {
                    state.last_press = None
                }
                let next = if matches!(self.side, Side::Projects | Side::Navigation) {
                    width + delta
                } else {
                    width - delta
                };
                state.moved = Some(next);
                shell.publish(Msg::PanelWidth(self.side, Some(next), false));
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(window::Event::Unfocused)
                if state.start.is_some() =>
            {
                state.start = None;
                if let Some(next) = state.moved.take() {
                    shell.publish(Msg::PanelWidth(self.side, Some(next), true))
                }
            }
            _ => return,
        }
        shell.capture_event();
        shell.request_redraw()
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) || tree.state.downcast_ref::<State>().start.is_some() {
            if self.side == Side::Navigation {
                mouse::Interaction::ResizingVertically
            } else {
                mouse::Interaction::ResizingHorizontally
            }
        } else {
            mouse::Interaction::None
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        r: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        let b = layout.bounds();
        let active = tree.state.downcast_ref::<State>().start.is_some() || cursor.is_over(b);
        let mut bar = |width: f32, height: f32, ink: Color| {
            let bounds = Rectangle {
                x: (b.center_x() - width / 2.).round(),
                y: (b.center_y() - height / 2.).round(),
                width,
                height,
            };
            r.fill_quad(
                renderer::Quad {
                    bounds,
                    border: iced::border::rounded(3.),
                    ..Default::default()
                },
                ink,
            );
        };
        if self.side == Side::Navigation {
            bar(
                b.width,
                1.,
                if active {
                    color!(0x938aff)
                } else {
                    color!(0x374360)
                },
            );
            bar(
                if active { 52. } else { 36. },
                4.,
                if active {
                    color!(0xb3aaff)
                } else {
                    color!(0x7886aa)
                },
            );
            return;
        }
        if active {
            bar(2., b.height - 20., color!(0xd3cfff))
        }
        bar(
            4.,
            if active { 58. } else { 40. },
            if active {
                crate::view::PURPLE
            } else {
                color!(0xc9cfde)
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_layout_after_maximize_and_minimize() {
        let mut p: Panels = serde_json::from_str(r#"{"left":300,"right":520}"#).unwrap();
        assert_eq!(p.window_size(), Size::new(1360., 830.));
        let normal = Size::new(1440., 900.);
        p.remember_window(normal, false);
        p.remember_window(Size::new(1920., 1040.), true);
        p.remember_window(Size::new(0., 0.), false);
        let mut restored: Panels =
            serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(restored.maximized);
        assert_eq!(restored.window_size(), normal);
        assert_eq!(restored.widths(normal.width), (300., 520.));
        restored.remember_window(MIN_SIZE, false);
        assert!(!restored.maximized);
        assert_eq!(restored.window_size(), MIN_SIZE);
        assert_eq!(restored.widths(normal.width), (300., 520.));
    }
    #[test]
    fn outline_settings() {
        let mut p: Panels = serde_json::from_str("{}").unwrap();
        assert!(!p.hide_comments);
        p.hide_comments = true;
        p.change(1440., Side::Outline, Some(710.));
        let mut saved: Panels = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(saved.hide_comments);
        assert_eq!(saved.outline_width(1060.), 562.);
        assert_eq!(saved.outline_width(1440.), 710.);
        saved.change(1440., Side::Outline, Some(-100.));
        assert_eq!(saved.outline_width(1440.), 220.);
        saved.change(1440., Side::Outline, None);
        assert_eq!(saved.outline_width(1440.), 222.);
    }
    #[test]
    fn navigation_split() {
        let mut p: Panels = serde_json::from_str("{}").unwrap();
        p.change(900., Side::Navigation, Some(580.));
        let mut p: Panels = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(p.navigation_height(660.), 328.);
        assert_eq!(p.navigation_height(900.), 568.);
        p.change(900., Side::Navigation, Some(-10.));
        assert_eq!(p.navigation_height(900.), 84.);
        p.change(900., Side::Navigation, None);
        assert_eq!(p.navigation_height(900.), 209.);
    }
    #[test]
    fn sizing() {
        let mut p = Panels::default();
        p.change(1360., Side::Projects, Some(300.));
        p.change(1360., Side::Preview, Some(520.));
        assert_eq!(p.widths(1360.), (300., 520.));
        for w in [1060., 1200., 1360., 1920.] {
            let (left, right) = p.widths(w);
            assert!(
                left >= LEFT_MIN && right >= RIGHT_MIN && w - left - right - MARGINS >= TABLE_MIN
            )
        }
        let mut p: Panels = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(p.widths(1360.), (300., 520.));
        p.change(1360., Side::Preview, None);
        assert_eq!(p.widths(1360.), (300., 1360. * 0.274));
    }
}
