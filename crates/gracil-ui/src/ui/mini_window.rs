//! The mini-window next to the clock: the same stage, small, beside what it says.

use std::path::PathBuf;

use gpui::{
    App, Context, Div, DragMoveEvent, Entity, ExternalPaths, FocusHandle, KeyDownEvent, Pixels,
    Render, Role, Size, Subscription, Window, div, prelude::*, px, size,
};

use super::controls::{
    self, Back, Button, ChooseFiles, ChooseFolders, Hint, NextControl, Paste, PreviousControl, tell,
};
use super::files;
use super::icons::Icon;
use super::scene::{Moment, Scene, Tone};
use super::spring::Spring;
use super::stage::{Rect, Room, Stage};
use super::theme::{self, Letters, Palette};
use super::words::Words;
use crate::app::Gracil;
use crate::work::Choice;

/// How large the window is for text this much larger than usual.
pub fn mini_size(scale: f32) -> Size<Pixels> {
    size(
        px((326.0 + 180.0 * (scale - 1.0)).round()),
        px((44.0 + 72.0 * scale).round()),
    )
}

fn room(scale: f32, pixels: f32) -> Room {
    let top = (f32::from(mini_size(scale).height) - 72.0) / 2.0;
    Room {
        middle: Rect::new(20.0, top.floor(), 72.0, 72.0),
        aside: None,
        scale: pixels,
    }
}

pub struct MiniWindow {
    gracil: Entity<Gracil>,
    focus: FocusHandle,
    stage: Stage,
    said: Words,
    controls: Spring,
    pausing: Spring,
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
        // Closed from the keyboard, Gracil closes it as with its button.
        window.on_window_should_close(cx, {
            let gracil = gracil.clone();
            move |_, cx| {
                gracil.update(cx, |gracil, cx| gracil.act(cx, Gracil::close_mini));
                false
            }
        });
        Self {
            gracil,
            focus,
            stage: Stage::new(),
            said: Words::new(),
            controls: Spring::light(0.0),
            pausing: Spring::light(0.0),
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
        let state = self.gracil.read(cx);
        let can_pause = state.paused || state.being_worked_on() > 0;
        self.pausing.send(f32::from(can_pause), now);
        let lit = self.held_over;
        let room = room(theme::text_scale(cx), window.scale_factor());
        let mut moving = self.gracil.clone().update(cx, |gracil, cx| {
            self.stage.follow(scene, gracil, room, lit, cx)
        });
        moving |= self.said.follow(scene, now, still);
        moving |= self.controls.moves(now, still);
        moving |= self.pausing.moves(now, still);
        if moving {
            window.request_animation_frame();
        }
    }

    /// The two ways to save the result shown, in place of how it goes.
    fn choices(&self, scene: &Scene, cx: &App) -> Option<Div> {
        let gracil = &self.gracil;
        let state = gracil.read(cx);
        let id = scene.centre.filter(|_| scene.moment == Moment::Choosing)?;
        let can_replace = state.outcomes.get(&id).is_some_and(|outcome| {
            // Once chosen they go away as they were.
            !state.is_waiting(id) || outcome.can_choose(Choice::Replace)
        });
        let choose = |choice| tell(gracil, move |gracil, cx| gracil.choose(id, choice, cx));
        let text = state.text;
        Some(
            div()
                .pt(px(4.0))
                .flex()
                .gap(px(4.0))
                .child(
                    Button::main("copy", text.save_copy, choose(Choice::SaveCopy))
                        .small()
                        .once(),
                )
                .when(can_replace, |choices| {
                    choices.child(
                        Button::quiet("replace", text.replace, choose(Choice::Replace))
                            .words(text.always_choices[0])
                            .small()
                            .once(),
                    )
                }),
        )
    }

    fn words(&self, scene: &Scene, palette: &Palette, cx: &App) -> Div {
        let state = self.gracil.read(cx);
        let text = state.text;
        let path = scene
            .centre
            .filter(|_| !scene.lists)
            .and_then(|id| state.where_is(id))
            .map(|path| path.display().to_string());
        let choices = self.choices(scene, cx);
        let fresh = self.said.seen();
        let big = if self.held_over {
            text.release_to_add.to_owned()
        } else {
            scene.big.clone()
        };
        let number = scene.is_number && !self.held_over;
        // What went wrong needs its own lines more than the file's name does.
        let amiss = scene.tone == Tone::Amiss && !scene.is_number;
        // With what can still be done under it, the reason says it all.
        let reason_only = amiss && choices.is_some() && !self.held_over;
        div()
            .absolute()
            .left(px(108.0))
            .right(px(12.0))
            .top_0()
            .bottom_0()
            .flex()
            .flex_col()
            .justify_center()
            .when(!reason_only, |words| {
                words.child(
                    div()
                        .opacity(self.said.number_seen())
                        .map(|big| {
                            if number {
                                big.figure().steady()
                            } else {
                                big.body().font_weight(gpui::FontWeight::SEMIBOLD)
                            }
                        })
                        .text_color(if amiss { palette.warn } else { palette.ink })
                        .pr(px(64.0 * theme::icon_scale(cx)))
                        .child(big),
                )
            })
            .when(!scene.name.is_empty(), |words| {
                words.child(
                    div()
                        .id("name")
                        .opacity(self.said.name_seen())
                        .body()
                        .steady()
                        .pr(px(match () {
                            () if number => 0.0,
                            () if reason_only => 64.0 * theme::icon_scale(cx),
                            () => 40.0,
                        }))
                        .flex()
                        .whitespace_nowrap()
                        .when_some(path, |name, path| name.tooltip(Hint::of(path)))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis_middle()
                                .child(scene.name.clone()),
                        )
                        // Never shortened with the name, whose own ending it takes the place of.
                        .children(
                            scene
                                .becomes
                                .clone()
                                .map(|format| div().flex_none().child(format)),
                        ),
                )
            })
            .when(
                !scene.note.is_empty() && (choices.is_none() || reason_only),
                |words| {
                    words.child(
                        div()
                            .id("note")
                            .opacity(fresh)
                            .caption()
                            .steady()
                            .pr(px(if reason_only {
                                0.0
                            } else {
                                36.0 * theme::icon_scale(cx)
                            }))
                            .text_color(if reason_only {
                                palette.warn
                            } else {
                                palette.soft
                            })
                            // It may be longer than there is room for.
                            .when(amiss, |note| note.tooltip(Hint::of(scene.note.clone())))
                            .map(|note| {
                                // A file's name keeps both its ends; a reason keeps its start.
                                if scene.lists && scene.moment == Moment::Working {
                                    note.overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis_middle()
                                } else {
                                    note.text_ellipsis().line_clamp(if amiss { 3 } else { 2 })
                                }
                            })
                            .child(scene.note.clone()),
                    )
                },
            )
            .when_some(choices, |words, choices| {
                words.child(choices.opacity(fresh))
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
        let pausing = self.pausing.value().clamp(0.0, 1.0);
        let seen = self.controls.value().clamp(0.0, 1.0);
        let gracil = &self.gracil;
        let stage = self.stage.draw(None, &palette, window);
        let which = scene.carries();
        let over = self.stage.middle(None).and_then(|rect| {
            let over = rect.place().id("picture");
            match scene.moment {
                Moment::Finished => Some(files::carried_out(over.cursor_grab(), gracil, which)),
                // Pressing it pauses, as in the main window.
                Moment::Working if paused || state.being_worked_on() > 0 => {
                    let toggle = tell(gracil, Gracil::toggle_pause);
                    Some(over.on_click(move |_, window, cx| toggle(window, cx)))
                }
                _ => None,
            }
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
                cx.listener(|this, _: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let ours = this.gracil.read(cx).is_carrying();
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
            .children(over)
            .child(self.words(&self.said.said(&scene), &palette, cx))
            .child(corner)
            .when(pausing > 0.0, |mini| {
                mini.child(
                    div()
                        .absolute()
                        // Its middle right under the one of the button above, which is smaller.
                        .right(px(8.0 - 2.0 * theme::icon_scale(cx)))
                        .bottom(px(10.0))
                        .opacity(pausing)
                        .child(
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
