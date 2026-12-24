//! The mini-window next to the clock: the same stage, small, beside what it says.

use std::path::PathBuf;

use gpui::{
    App, Context, Div, DragMoveEvent, Entity, ExternalPaths, FocusHandle, KeyDownEvent, Render,
    Role, Subscription, Window, div, prelude::*, px,
};

use super::controls::{
    self, Back, Button, ChooseFiles, ChooseFolders, NextControl, Paste, PreviousControl, tell,
};
use super::files;
use super::icons::Icon;
use super::scene::{Moment, Scene, Tone};
use super::spring::Spring;
use super::stage::{Rect, Room, Stage};
use super::theme::{self, Letters, Palette};
use crate::app::Gracil;
use crate::work::Choice;

const ROOM: Room = Room {
    middle: Rect::new(20.0, 22.0, 72.0, 72.0),
    aside: None,
};

pub struct MiniWindow {
    gracil: Entity<Gracil>,
    focus: FocusHandle,
    stage: Stage,
    words: Spring,
    subject: Option<(Moment, Option<gracil_core::queue::JobId>, bool)>,
    controls: Spring,
    pointed: bool,
    held_over: bool,
    _subscriptions: Vec<Subscription>,
}

impl MiniWindow {
    pub fn new(gracil: Entity<Gracil>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let subscriptions = vec![
            cx.observe(&gracil, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |this, window, cx| {
                let active = window.is_window_active();
                this.gracil
                    .update(cx, |gracil, cx| gracil.mini_focused(active, cx));
            }),
            cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx)),
        ];
        Self {
            gracil,
            focus,
            stage: Stage::new(),
            words: Spring::light(1.0),
            subject: None,
            controls: Spring::light(0.0),
            pointed: false,
            held_over: false,
            _subscriptions: subscriptions,
        }
    }

    fn tell(&self, cx: &mut Context<Self>, ask: impl FnOnce(&mut Gracil, &mut Context<Gracil>)) {
        self.gracil.update(cx, |gracil, cx| gracil.act(cx, ask));
    }

    fn key(&self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "space"
            && !event.keystroke.modifiers.modified()
            && self.focus.is_focused(window)
        {
            self.tell(cx, Gracil::toggle_pause);
        }
    }

    fn hold_over(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.held_over != on {
            self.held_over = on;
            self.gracil.update(cx, |gracil, _| gracil.mini_hovered(on));
            cx.notify();
        }
    }

    fn drop_files(&mut self, paths: &[PathBuf], window: &Window, cx: &mut Context<Self>) {
        self.hold_over(false, cx);
        let at = window.mouse_position();
        self.stage.dropped_at(at.x.into(), at.y.into());
        let paths = paths.to_vec();
        self.tell(cx, move |gracil, cx| gracil.drop_files(&paths, cx));
    }

    fn advance(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let still = cx.reduce_motion();
        let wanted = self.pointed || window.last_input_was_keyboard();
        self.controls.send(f32::from(wanted), now);
        let lit = self.held_over;
        let mut moving = self.gracil.clone().update(cx, |gracil, cx| {
            self.stage.follow(scene, gracil, ROOM, lit, cx)
        });
        let subject = scene.subject();
        if self
            .subject
            .replace(subject)
            .is_some_and(|before| before != subject)
        {
            self.words.put(0.0);
        }
        self.words.send(1.0, now);
        for spring in [&mut self.words, &mut self.controls] {
            moving |= spring.moves(now, still);
        }
        if moving {
            window.request_animation_frame();
        }
    }

    /// The two ways to save the result shown, in place of how it goes.
    fn choices(&self, scene: &Scene, cx: &App) -> Option<Div> {
        let gracil = &self.gracil;
        let state = gracil.read(cx);
        let id = scene
            .centre
            .filter(|&id| scene.moment == Moment::Choosing && state.is_waiting(id))?;
        let can_replace = state
            .outcomes
            .get(&id)
            .is_some_and(|outcome| outcome.can_choose(Choice::Replace));
        let choose = |choice| tell(gracil, move |gracil, cx| gracil.choose(id, choice, cx));
        let text = state.text;
        Some(
            div()
                .pt(px(4.0))
                .ml(px(-8.0))
                .flex()
                .child(Button::quiet("copy", text.save_copy, choose(Choice::SaveCopy)).small())
                .when(can_replace, |choices| {
                    choices.child(
                        Button::quiet("replace", text.replace, choose(Choice::Replace))
                            .words(text.always_choices[0])
                            .small(),
                    )
                }),
        )
    }

    fn words(&self, scene: &Scene, palette: &Palette, cx: &App) -> Div {
        let text = self.gracil.read(cx).text;
        let choices = self.choices(scene, cx);
        let big = if self.held_over {
            text.release_to_add.to_owned()
        } else {
            scene.big.clone()
        };
        let number = scene.is_number && !self.held_over;
        // What went wrong needs its own lines more than the file's name does.
        let amiss = scene.tone == Tone::Amiss && !scene.is_number;
        div()
            .absolute()
            .left(px(108.0))
            .right(px(12.0))
            .top_0()
            .bottom_0()
            .flex()
            .flex_col()
            .justify_center()
            .opacity(self.words.value().clamp(0.0, 1.0))
            .child(
                div()
                    .map(|big| {
                        if number {
                            big.figure().steady()
                        } else {
                            big.body().font_weight(gpui::FontWeight::SEMIBOLD)
                        }
                    })
                    .text_color(if amiss { palette.warn } else { palette.ink })
                    .pr(px(64.0))
                    .child(big),
            )
            .when(!scene.name.is_empty(), |words| {
                words.child(
                    div()
                        .body()
                        .steady()
                        .pr(px(if number { 0.0 } else { 40.0 }))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis_middle()
                        .child(scene.name.clone()),
                )
            })
            .map(|words| match choices {
                Some(choices) => words.child(choices),
                None if scene.note.is_empty() => words,
                None => words.child(
                    div()
                        .caption()
                        .steady()
                        .pr(px(36.0))
                        .text_color(palette.soft)
                        .line_clamp(2)
                        .child(scene.note.clone()),
                ),
            })
    }
}

impl Render for MiniWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(window, cx);
        let scene = Scene::in_mini(self.gracil.read(cx));
        self.advance(&scene, window, cx);
        let state = self.gracil.read(cx);
        let text = state.text;
        let paused = state.paused;
        let can_pause = paused || state.being_worked_on() > 0;
        let seen = self.controls.value().clamp(0.0, 1.0);
        let gracil = &self.gracil;
        let stage = self.stage.draw(None, scene.tone, &palette, window);
        let which = (scene.done.len() < 2).then_some(scene.centre).flatten();
        let pulled = self
            .stage
            .middle(None)
            .filter(|_| scene.moment == Moment::Finished)
            .map(|rect| {
                files::carried_out(rect.place().id("picture").cursor_grab(), gracil, which)
            });

        let (pause, shape) = if paused {
            (text.resume, Icon::Play)
        } else {
            (text.pause, Icon::Pause)
        };
        let corner = div()
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .flex()
            .opacity(seen)
            .child(Button::round(
                "open",
                text.open_gracil,
                Icon::Open,
                28.0,
                tell(gracil, |gracil, cx| {
                    if gracil.mini_shows_problem() {
                        gracil.show_problem();
                    }
                    gracil.show_main(cx);
                }),
            ))
            .child(Button::round(
                "close",
                text.close_default,
                Icon::Close,
                28.0,
                tell(gracil, Gracil::close_mini),
            ));

        div()
            .id("mini")
            .key_context("Mini")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(scene.sentence())
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(if palette.contrast {
                palette.ground
            } else {
                palette.raised
            })
            .text_color(palette.ink)
            .on_action(cx.listener(|this, _: &Back, _, cx| this.tell(cx, Gracil::close_mini)))
            // The pickers belong to the main window, which comes first.
            .on_action(cx.listener(|this, _: &ChooseFiles, _, cx| {
                this.tell(cx, |gracil, cx| {
                    gracil.show_main(cx);
                    gracil.choose_files(cx);
                });
            }))
            .on_action(cx.listener(|this, _: &ChooseFolders, _, cx| {
                this.tell(cx, |gracil, cx| {
                    gracil.show_main(cx);
                    gracil.choose_folders(cx);
                });
            }))
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.tell(cx, Gracil::paste)))
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .on_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)))
            .on_hover(cx.listener(|this, on, _, cx| {
                this.pointed = *on;
                cx.notify();
            }))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let ours = this.gracil.read(cx).is_carrying(event.drag(cx).paths());
                    if !ours {
                        this.hold_over(true, cx);
                    }
                }),
            )
            .on_file_drop_exit(cx.listener(|this, _, _, cx| this.hold_over(false, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.drop_files(paths.paths(), window, cx);
            }))
            .child(controls::progress(&scene))
            .children(stage)
            .children(pulled)
            .child(self.words(&scene, &palette, cx))
            .child(corner)
            .when(can_pause, |mini| {
                mini.child(
                    div().absolute().right(px(8.0)).bottom(px(10.0)).child(
                        Button::round(
                            "pause",
                            pause,
                            shape,
                            32.0,
                            tell(gracil, Gracil::toggle_pause),
                        )
                        .hint("")
                        .filled(paused),
                    ),
                )
            })
            .child(controls::spoken(scene.news()))
    }
}
