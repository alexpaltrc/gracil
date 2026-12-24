//! The keys Gracil answers (ADR 0055) and its buttons.

use std::rc::Rc;

use gpui::{
    AccessibleAction, Anchor, AnchoredPositionMode, AnimationExt, AnyElement, App, ClickEvent,
    Context, ElementId, Entity, FocusHandle, IntoElement, KeyBinding, LineCap, LineJoin,
    MouseButton, PathBuilder, PathStyle, Render, RenderOnce, Role, SharedString, SpringAnimation,
    SpringConfig, StrokeOptions, Window, accesskit, actions, anchored, bounds, canvas, deferred,
    div, point, prelude::*, px, size,
};

use super::icons::{Icon, icon};
use super::scene::{Moment, Scene};
use super::theme::{self, Letters, Palette, faded, mix};
use crate::app::Gracil;

actions!(
    gracil,
    [
        /// Steps back: from a question, the setting, the list or the mini-window.
        Back,
        ChooseFiles,
        ChooseFolders,
        /// Adds the files copied in File Explorer.
        Paste,
        /// Puts back what Clear just took off the list.
        Undo,
        NextControl,
        PreviousControl,
    ]
);

/// Space, which pauses and resumes, is answered by the windows themselves: with a control in
/// focus it presses that control instead.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Back, None),
        KeyBinding::new("ctrl-o", ChooseFiles, None),
        KeyBinding::new("ctrl-shift-o", ChooseFolders, None),
        KeyBinding::new("ctrl-v", Paste, None),
        KeyBinding::new("ctrl-z", Undo, None),
        KeyBinding::new("tab", NextControl, None),
        KeyBinding::new("shift-tab", PreviousControl, None),
    ]);
}

type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// Tells Gracil what a control asks for.
pub fn tell(
    gracil: &Entity<Gracil>,
    ask: impl Fn(&mut Gracil, &mut Context<Gracil>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let gracil = gracil.clone();
    let ask = Rc::new(ask);
    move |_, cx| {
        let ask = Rc::clone(&ask);
        gracil.update(cx, |gracil, cx| {
            gracil.act(cx, |gracil, cx| ask(gracil, cx))
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    /// Filled: the one thing to do next.
    Main,
    /// Words alone, until the pointer comes.
    Quiet,
    /// A round one with an icon alone.
    Round,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Full,
    /// In a line of small words.
    Small,
    /// One of the lines the window says.
    Line,
}

/// Something to press: with the pointer, with Enter or Space, or from a screen reader.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    /// What it does. Icons alone say it when the pointer rests on them.
    label: SharedString,
    face: Face,
    icon: Option<Icon>,
    side: f32,
    /// The words on it, when they are fewer than what it does.
    words: Option<SharedString>,
    hint: Option<SharedString>,
    size: Size,
    /// A sign before its words.
    mark: Option<Mark>,
    /// The second press of a double click is not for what takes its place.
    once: bool,
    filled: bool,
    /// It opens something, whether that is open, and how far its arrow has turned over.
    unfolds: Option<(bool, f32)>,
    /// Seen only while the pointer is on the group of this name, or with the keyboard.
    within: Option<SharedString>,
    focus: Option<FocusHandle>,
    press: Press,
}

/// What a sign before some words says of them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Something needs a look.
    Amiss,
    /// It all came out.
    Done,
}

impl Button {
    fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        face: Face,
        press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            face,
            icon: None,
            side: 32.0,
            words: None,
            hint: None,
            size: Size::Full,
            mark: None,
            once: false,
            filled: face == Face::Main,
            unfolds: None,
            within: None,
            focus: None,
            press: Rc::new(press),
        }
    }

    pub fn main(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(id, label, Face::Main, press)
    }

    pub fn quiet(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(id, label, Face::Quiet, press)
    }

    pub fn round(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: Icon,
        side: f32,
        press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            icon: Some(icon),
            side,
            ..Self::new(id, label, Face::Round, press)
        }
    }

    /// Filled with the accent.
    pub fn filled(mut self, filled: bool) -> Self {
        self.filled = filled;
        self
    }

    /// With an arrow after its words, `turned` over as what it opens does.
    pub fn unfolds(mut self, open: bool, turned: f32) -> Self {
        self.unfolds = Some((open, turned));
        self
    }

    pub fn words(mut self, words: impl Into<SharedString>) -> Self {
        self.words = Some(words.into());
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// In a line of small words.
    pub fn small(mut self) -> Self {
        self.size = Size::Small;
        self
    }

    /// As one of the lines the window says.
    pub fn line(mut self) -> Self {
        self.size = Size::Line;
        self
    }

    pub fn mark(mut self, mark: impl Into<Option<Mark>>) -> Self {
        self.mark = mark.into();
        self
    }

    pub fn once(mut self) -> Self {
        self.once = true;
        self
    }

    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn within(mut self, group: impl Into<SharedString>) -> Self {
        self.within = Some(group.into());
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const TOUCH: SpringConfig = SpringConfig::new(1600.0, 80.0, 1.0);
        let palette = theme::palette(window, cx);
        let touched = window.use_keyed_state((self.id.clone(), "touched"), cx, |_, _| false);
        let is_touched = *touched.read(cx);
        let focus = self.focus.clone().unwrap_or_else(|| {
            let focus = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| {
                cx.focus_handle().tab_index(0).tab_stop(true)
            });
            focus.read(cx).clone()
        });
        let (filled, once) = (self.filled, self.once);
        let press = Rc::clone(&self.press);
        let assisted = Rc::clone(&self.press);
        let hint = self
            .hint
            .clone()
            .or_else(|| (self.face == Face::Round).then(|| self.label.clone()))
            .filter(|hint| !hint.is_empty());
        let ring = if filled {
            palette.on_accent
        } else {
            palette.ink
        };
        let height = match self.size {
            Size::Full => self.side,
            _ => 24.0,
        };
        let scale = theme::text_scale(cx);
        let larger = theme::icon_scale(cx);
        let side = self.side * larger;
        let content: AnyElement = match self.icon {
            Some(shape) => icon(
                shape,
                larger * if self.side > 36.0 { 20.0 } else { 16.0 },
                ink(&palette, filled, is_touched),
            )
            .into_any_element(),
            None => div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .whitespace_nowrap()
                .when_some(self.mark, |words, mark| {
                    let (shape, color) = match mark {
                        Mark::Amiss => (Icon::Warning, palette.warn),
                        Mark::Done => (Icon::Done, palette.good),
                    };
                    words
                        .gap(px(6.0 * scale))
                        .child(icon(shape, 14.0 * scale, color))
                })
                .child(self.words.clone().unwrap_or_else(|| self.label.clone()))
                .when_some(self.unfolds, |words, (_, turned)| {
                    words.child(chevron(
                        12.0 * scale,
                        turned,
                        ink(&palette, filled, is_touched),
                    ))
                })
                .into_any_element(),
        };
        // An icon alone says what it does to the keyboard too.
        let told = hint.clone().filter(|_| {
            self.face == Face::Round && focus.is_focused(window) && window.last_input_was_keyboard()
        });
        div()
            .id(self.id.clone())
            .role(Role::Button)
            .aria_label(self.label.clone())
            .track_focus(&focus)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .border_2()
            .border_color(gpui::transparent_black())
            .focus_visible(move |style| style.border_color(ring).opacity(1.0))
            .text_color(ink(&palette, filled, is_touched))
            .map(|button| match self.face {
                Face::Round => button.size(px(side)).rounded(px(side / 2.0)),
                _ if self.size != Size::Full => button
                    .map(|button| match self.size {
                        Size::Line => button.body(),
                        _ => button.caption(),
                    })
                    .steady()
                    .h(px(height * scale))
                    .px(px(if filled { 10.0 } else { 6.0 }))
                    .rounded(px(4.0)),
                _ => button
                    .body()
                    .h(px(height * scale))
                    .px(px(if filled { 16.0 } else { 12.0 }))
                    .rounded(px(5.0)),
            })
            .when_some(self.unfolds, |button, (open, _)| {
                // Windows asks for these instead of a click where something unfolds.
                let (unfold, fold) = (assisted.clone(), assisted.clone());
                button
                    .aria_expanded(open)
                    .on_a11y_action(AccessibleAction::Expand, move |_, window, cx| {
                        unfold(window, cx);
                    })
                    .on_a11y_action(AccessibleAction::Collapse, move |_, window, cx| {
                        fold(window, cx);
                    })
            })
            .when_some(self.within, |button, group| {
                button
                    .opacity(0.0)
                    .group_hover(group, |style| style.opacity(1.0))
            })
            .when_some(hint, |button, hint| button.tooltip(Hint::of(hint)))
            .on_hover(move |on, _, cx| {
                touched.update(cx, |touched, cx| {
                    *touched = *on;
                    cx.notify();
                });
            })
            // The pointer presses without moving the keyboard's place.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |click: &ClickEvent, window, cx| {
                // The second press of each pair, as Windows counts them.
                if !once || click.click_count() % 2 == 1 {
                    press(window, cx);
                }
            })
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                assisted(window, cx);
            })
            .child(content)
            .when_some(told, |button, words| {
                // From inside its border.
                let edge = px(-2.0);
                let around = bounds(point(edge, edge), size(px(side), px(side)));
                button.child(
                    div().absolute().top_0().left_0().child(deferred(
                        anchored()
                            .position_mode(AnchoredPositionMode::Local)
                            .attach(around, Anchor::TopCenter)
                            .anchor(Anchor::BottomCenter)
                            .offset(point(px(0.0), px(-6.0)))
                            .snap_to_window_with_margin(px(8.0))
                            .child(words_on_a_card(words, &palette)),
                    )),
                )
            })
            .with_spring(
                (self.id.clone(), "face"),
                SpringAnimation::new(TOUCH).to(is_touched),
                move |button, touch| {
                    let touch = touch.interpolate_clamped(0.0, 1.0);
                    let clear = gpui::Rgba {
                        a: 0.0,
                        ..palette.touch
                    };
                    button.bg(if !filled {
                        mix(clear, palette.touch, touch)
                    } else if palette.contrast {
                        palette.accent
                    } else {
                        mix(palette.accent, palette.ground, 0.1 * touch)
                    })
                },
            )
    }
}

/// The sign of what unfolds, `turned` from pointing down to pointing up: its middle goes from
/// one side to the other, and the line stays whole on the way.
fn chevron(side: f32, turned: f32, color: gpui::Rgba) -> AnyElement {
    let turned = turned.clamp(0.0, 1.0);
    if turned <= 0.0 {
        return icon(Icon::Down, side, color).into_any_element();
    }
    if turned >= 1.0 {
        return icon(Icon::Up, side, color).into_any_element();
    }
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let unit = side / 16.0;
            let at = |x: f32, y: f32| {
                point(
                    bounds.origin.x + px(x * unit),
                    bounds.origin.y + px(y * unit),
                )
            };
            let (middle, ends) = (10.5 - 5.0 * turned, 6.5 + 3.0 * turned);
            let width = 1.25 * unit;
            let mut path =
                PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..StrokeOptions::default()
                }));
            path.move_to(at(4.0, ends));
            path.line_to(at(8.0, middle));
            path.line_to(at(12.0, ends));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(side))
    .flex_none()
    .into_any_element()
}

fn ink(palette: &Palette, filled: bool, touched: bool) -> gpui::Rgba {
    match (filled, touched) {
        (true, _) => palette.on_accent,
        (false, true) => palette.on_touch,
        (false, false) => palette.ink,
    }
}

/// Words that appear when the pointer rests on something.
pub struct Hint(SharedString);

impl Hint {
    pub fn of(
        words: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
        let words = words.into();
        move |_, cx| cx.new(|_| Self(words.clone())).into()
    }
}

impl Render for Hint {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(window, cx);
        // Room for the pointer, which would cover the words.
        div()
            .pt(px(14.0))
            .child(words_on_a_card(self.0.clone(), &palette))
    }
}

fn words_on_a_card(words: SharedString, palette: &Palette) -> impl IntoElement + use<> {
    div()
        .caption()
        .max_w(px(300.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(faded(
            palette.edge,
            if palette.contrast { 1.0 } else { 0.35 },
        ))
        .bg(palette.raised)
        .text_color(palette.ink)
        .child(words)
}

/// How the work goes, for screen readers: the picture itself says it to everyone else.
pub fn progress(scene: &Scene) -> impl IntoElement + use<> {
    let share = scene.line.filter(|_| scene.moment == Moment::Working);
    div()
        .id("progress")
        .absolute()
        .size(px(1.0))
        .when_some(share, |progress, share| {
            progress
                .role(Role::ProgressIndicator)
                .aria_label(scene.name.clone())
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .aria_numeric_value(f64::from((share * 100.0).floor()))
                .aria_value(format!("{}. {}", scene.big, scene.note))
        })
}

/// Words screen readers say by themselves when they change.
pub fn spoken(news: String) -> impl IntoElement + use<> {
    div()
        .id("news")
        .absolute()
        .size(px(1.0))
        .role(Role::Label)
        .aria_value(news)
        .a11y_synthetic_children(|builder| {
            builder.parent_node().set_live(accesskit::Live::Polite);
        })
}
