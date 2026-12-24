//! The main window: the stage, what it says, and the list that opens under it.
//!
//! Opening the list is one movement, `open`: the stage takes its place in the corner, the words
//! follow it and the list is let down from under them. It can turn back at any point.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Div, DragMoveEvent, Entity, ExternalPaths, FocusHandle, KeyDownEvent,
    MouseButton, Render, Role, Subscription, Toggled, Window, div, prelude::*, px, size,
};

use super::controls::{
    self, Back, Button, ChooseFiles, ChooseFolders, NextControl, Paste, PreviousControl, Undo, tell,
};
use super::files::{self, Files};
use super::icons::{Icon, icon};
use super::scene::{Moment, Notice, Scene, Tone};
use super::spring::{Spring, mix, stretch};
use super::stage::{Rect, Room, Stage};
use super::theme::{self, Letters, Palette, faded};
use super::words::Words;
use crate::app::Gracil;
use crate::work::Choice;

/// Between the window's edge and what is in it.
const EDGE: f32 = 20.0;
/// The picture's place above the open list, and the height it shares with the words.
const CORNER: Rect = Rect::new(EDGE, 16.0, 56.0, 56.0);
const HEADER: f32 = 88.0;
/// The line of controls at the bottom.
const FOOT: f32 = 56.0;
/// The same, with the three ways to save in it.
const FOOT_OPEN: f32 = 84.0;
/// The three ways to save, in the order they are shown.
const CHOICES: [Option<Choice>; 3] = [Some(Choice::Replace), None, Some(Choice::SaveCopy)];

pub struct MainWindow {
    gracil: Entity<Gracil>,
    focus: FocusHandle,
    stage: Stage,
    files: Files,
    /// How far the list is open.
    open: Spring,
    said: Words,
    /// What else may need a hand, and how much of it is seen.
    noticed: Option<Notice>,
    notice: Spring,
    /// How much of the count is seen: at the end a button says the same.
    count: Spring,
    /// How much of the controls that can wait is seen, and of those that are not always there.
    controls: Spring,
    adding: Spring,
    stopping: Spring,
    pausing: Spring,
    /// The whole line of them, which goes while Gracil asks about leaving.
    foot: Spring,
    /// The setting for new files is open, and how far; where its mark is.
    setting: bool,
    unfolded: Spring,
    chosen: Spring,
    pointed: bool,
    /// Files from File Explorer are held over the window.
    held_over: bool,
    title: String,
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    pub fn new(gracil: Entity<Gracil>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        window.on_window_should_close(cx, {
            let gracil = gracil.clone();
            move |_, cx| gracil.update(cx, |gracil, cx| gracil.close_main(cx))
        });
        let subscriptions = vec![
            cx.observe(&gracil, |_, _, cx| cx.notify()),
            cx.observe_window_bounds(window, |this, _, cx| {
                this.gracil.update(cx, |gracil, cx| gracil.main_moved(cx));
            }),
            // What had the keyboard's attention is gone from the list.
            cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx)),
        ];
        let state = gracil.read(cx);
        let open = f32::from(state.list_open);
        let chosen = place_of(state.always());
        Self {
            gracil,
            focus,
            stage: Stage::new(),
            files: Files::new(),
            open: Spring::share(open),
            said: Words::new(),
            noticed: None,
            notice: Spring::light(1.0),
            count: Spring::light(0.0),
            controls: Spring::light(0.0),
            adding: Spring::light(0.0),
            stopping: Spring::light(0.0),
            pausing: Spring::light(0.0),
            foot: Spring::light(1.0),
            setting: false,
            unfolded: Spring::share(0.0),
            chosen: Spring::share(chosen),
            pointed: false,
            held_over: false,
            title: String::new(),
            _subscriptions: subscriptions,
        }
    }

    fn tell(&self, cx: &mut Context<Self>, ask: impl FnOnce(&mut Gracil, &mut Context<Gracil>)) {
        self.gracil.update(cx, |gracil, cx| gracil.act(cx, ask));
    }

    /// Escape: one step back at a time.
    fn back(&mut self, cx: &mut Context<Self>) {
        if self.gracil.read(cx).confirming_exit {
            self.tell(cx, |gracil, _| gracil.keep_working());
        } else if self.setting {
            self.setting = false;
            cx.notify();
        } else if self.gracil.read(cx).list_open {
            self.tell(cx, |gracil, _| gracil.list_open = false);
        }
    }

    fn set_always(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        self.tell(cx, |gracil, _| gracil.set_always(choice));
    }

    #[cfg(test)]
    pub fn middle_is_taken(&self) -> bool {
        self.stage.someone_in_the_middle()
    }

    fn key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.setting && matches!(key, "left" | "right") {
            let now = place_of(self.gracil.read(cx).always()) as usize;
            let next = if key == "left" {
                now.saturating_sub(1)
            } else {
                (now + 1).min(CHOICES.len() - 1)
            };
            self.set_always(CHOICES[next], cx);
        } else if key == "space"
            && !event.keystroke.modifiers.modified()
            && self.focus.is_focused(window)
        {
            self.tell(cx, Gracil::toggle_pause);
        }
    }

    fn drop_files(&mut self, paths: &[PathBuf], window: &Window, cx: &mut Context<Self>) {
        self.held_over = false;
        let at = window.mouse_position();
        self.stage.dropped_at(at.x.into(), at.y.into());
        let paths = paths.to_vec();
        self.tell(cx, move |gracil, cx| gracil.drop_files(&paths, cx));
    }

    /// Moves everything on to now, asking for another frame while anything still moves.
    fn advance(
        &mut self,
        scene: &mut Scene,
        room: Room,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = cx.background_executor().now();
        let still = cx.reduce_motion();
        let state = self.gracil.read(cx);
        let open = state.list_open && scene.moment != Moment::Leaving;
        let always = state.always();
        let busy = state.left() > 0;
        let can_pause = state.paused || state.being_worked_on() > 0;
        self.open.send(f32::from(open), now);
        self.unfolded.send(f32::from(self.setting), now);
        self.chosen.send(place_of(always), now);
        let wanted = self.pointed
            || self.setting
            || window.last_input_was_keyboard()
            || scene.moment != Moment::Working;
        self.controls.send(f32::from(wanted), now);

        if state.emptying && self.open.value() < 0.3 {
            let gracil = self.gracil.clone();
            cx.defer(move |cx| {
                gracil.update(cx, |gracil, cx| gracil.act(cx, Gracil::list_folded));
            });
        }

        let lit = self.held_over;
        let mut moving = self.gracil.clone().update(cx, |gracil, cx| {
            let moving = self.stage.follow(scene, gracil, room, lit, cx);
            // The words are about the file on the stage, even while the next one has started.
            if let Some(shown) = self.stage.shown()
                && scene.moment == Moment::Working
                && scene.centre != Some(shown)
                && let Some(job) = gracil.queue.get(shown)
            {
                scene.centre = Some(shown);
                scene.name = job.file_name();
            }
            moving
        });
        moving |= self.said.follow(scene, now, still);
        let notice = self.said.said(scene).notice;
        if self.noticed.map(|it| std::mem::discriminant(&it))
            != notice.map(|it| std::mem::discriminant(&it))
        {
            self.notice.put(0.0);
        }
        self.noticed = notice;
        self.notice.send(1.0, now);
        self.count.send(
            f32::from(!matches!(
                scene.moment,
                Moment::Finished | Moment::Empty | Moment::Leaving
            )),
            now,
        );
        self.adding
            .send(f32::from(scene.moment != Moment::Empty), now);
        self.stopping.send(f32::from(busy), now);
        self.pausing.send(f32::from(can_pause), now);
        self.foot
            .send(f32::from(scene.moment != Moment::Leaving), now);
        for spring in [
            &mut self.open,
            &mut self.notice,
            &mut self.count,
            &mut self.controls,
            &mut self.adding,
            &mut self.stopping,
            &mut self.pausing,
            &mut self.foot,
            &mut self.unfolded,
            &mut self.chosen,
        ] {
            moving |= spring.moves(now, still);
        }
        if moving {
            window.request_animation_frame();
        }
    }

    /// The number or the few words, the name and how it goes, one line each.
    fn words(&self, scene: &Scene, lit: bool, open: f32, palette: &Palette, cx: &App) -> Div {
        let text = self.gracil.read(cx).text;
        let big = if lit && scene.moment == Moment::Empty {
            text.release_to_add.to_owned()
        } else {
            scene.big.clone()
        };
        let note = if lit && scene.moment != Moment::Empty {
            text.release_to_add.to_owned()
        } else {
            scene.note.clone()
        };
        // In the middle under the picture; against it above the list.
        let line = |words: Div| {
            div()
                .w_full()
                .flex()
                .child(div().flex_grow(1.0 - open).flex_basis(px(0.0)))
                .child(words.min_w_0().flex_shrink_1())
                .child(div().flex_grow(1.0).flex_basis(px(0.0)))
        };
        let tone = if scene.tone == Tone::Amiss && !scene.is_number {
            palette.warn
        } else {
            palette.ink
        };
        let fresh = self.said.seen();
        div()
            .w_full()
            .child(line(
                div()
                    .opacity(self.said.number_seen())
                    .map(|big| {
                        if scene.is_number {
                            big.figure().steady()
                        } else {
                            big.headline()
                        }
                    })
                    .text_color(tone)
                    .when(open < 0.5, Styled::text_center)
                    .child(big),
            ))
            .when(!scene.name.is_empty(), |words| {
                words.child(line(
                    div()
                        .opacity(fresh)
                        .body()
                        .steady()
                        .text_color(palette.ink)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis_middle()
                        .child(scene.name.clone()),
                ))
            })
            .when(!note.is_empty(), |words| {
                words.child(line(
                    div()
                        .opacity(fresh)
                        .caption()
                        .steady()
                        .text_color(if lit { palette.accent } else { palette.soft })
                        .map(|note| {
                            if open < 0.5 {
                                note.text_center().max_w(px(360.0 * theme::text_scale(cx)))
                            } else {
                                note.truncate()
                            }
                        })
                        .child(note),
                ))
            })
    }

    /// What there is to do now, the main thing first.
    fn actions(&self, scene: &Scene, cx: &App) -> Vec<Button> {
        let gracil = &self.gracil;
        let state = gracil.read(cx);
        let text = state.text;
        let new_list = || {
            let clear = tell(gracil, |gracil, cx| gracil.clear(true, cx));
            (text.new_batch, clear)
        };
        match scene.moment {
            Moment::Empty => vec![
                Button::main(
                    "files",
                    text.choose_files,
                    tell(gracil, Gracil::choose_files),
                ),
                Button::quiet(
                    "folders",
                    text.choose_folders,
                    tell(gracil, Gracil::choose_folders),
                ),
            ],
            Moment::Working => Vec::new(),
            Moment::Choosing => {
                let Some(id) = scene.centre else {
                    return Vec::new();
                };
                let can_replace = state.outcomes.get(&id).is_some_and(|outcome| {
                    // Once chosen they go away as they were.
                    !state.is_waiting(id) || outcome.can_choose(Choice::Replace)
                });
                let choose = |choice| tell(gracil, move |gracil, cx| gracil.choose(id, choice, cx));
                let copy = Button::main("copy", text.save_copy, choose(Choice::SaveCopy));
                let replace = Button::quiet("replace", text.replace, choose(Choice::Replace));
                [Some(copy), can_replace.then_some(replace)]
                    .into_iter()
                    .flatten()
                    .collect()
            }
            Moment::Finished => {
                let alone = state.queue.len() == 1;
                let failed = scene.tone == Tone::Amiss;
                let (words, clear) = new_list();
                let mut actions = Vec::new();
                if failed && !alone {
                    let review = tell(gracil, |gracil, _| gracil.show_problem());
                    actions.push(Button::main("review", text.review_files, review));
                } else if state.retry_count() > 0 {
                    actions.push(Button::main(
                        "retry",
                        text.retry,
                        tell(gracil, Gracil::retry),
                    ));
                }
                actions.push(if actions.is_empty() {
                    Button::main("new", words, clear)
                } else {
                    Button::quiet("new", words, clear)
                });
                if alone && let Some(id) = scene.centre {
                    let show = tell(gracil, move |gracil, _| gracil.show_in_folder(id));
                    actions.push(Button::quiet("folder", text.show_in_folder, show));
                } else if !failed {
                    let show = tell(gracil, |gracil, _| gracil.show_list(None));
                    actions.push(Button::quiet("list", text.view_files, show));
                }
                actions
            }
            Moment::Leaving => vec![
                Button::main(
                    "stay",
                    text.keep_working,
                    tell(gracil, |gracil, _| gracil.keep_working()),
                ),
                Button::quiet(
                    "exit",
                    text.exit,
                    tell(gracil, |gracil, _| gracil.exit_now()),
                ),
            ],
        }
    }

    /// One quiet line for whatever else may need a hand.
    fn notice(&self, scene: &Scene, palette: &Palette, cx: &App) -> Option<Div> {
        let gracil = &self.gracil;
        let text = gracil.read(cx).text;
        let said = |words: String| {
            div()
                .caption()
                .text_color(palette.soft)
                .child(words)
                .into_any_element()
        };
        let press =
            |id: &'static str, words: String, ask: fn(&mut Gracil, &mut Context<Gracil>)| {
                Button::quiet(id, words, tell(gracil, ask))
                    .small()
                    .into_any_element()
            };
        let parts: Vec<AnyElement> = match scene.notice? {
            Notice::Cleared => vec![
                said(text.list_cleared.to_owned()),
                press("undo", text.undo.to_owned(), Gracil::undo_clear),
            ],
            Notice::NothingFound => vec![said(text.no_files_found.to_owned())],
            // The main button already says so.
            Notice::Attention(_) if scene.moment == Moment::Finished => return None,
            Notice::Attention(count) => vec![
                files::mark(palette).into_any_element(),
                press("attention", text.need_attention(count), |gracil, _| {
                    gracil.show_problem();
                }),
            ],
            Notice::Pending(count) => {
                vec![press("pending", text.ready(count), |gracil, _| {
                    gracil.show_pending()
                })]
            }
            Notice::Unfinished(count) => vec![
                said(text.unfinished(count)),
                press(
                    "resume",
                    text.carry_on.to_owned(),
                    Gracil::continue_unfinished,
                ),
                Button::round(
                    "forget",
                    text.forget_unfinished,
                    Icon::Close,
                    24.0,
                    tell(gracil, |gracil, _| gracil.forget_unfinished()),
                )
                .into_any_element(),
            ],
            Notice::Shareable => vec![said((text.drag_out)(scene.done.len()).to_owned())],
        };
        Some(
            div()
                .h(px(24.0 * theme::text_scale(cx)))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .children(parts),
        )
    }

    /// How many are done, which opens the list and closes it again: under the files done, or at
    /// the end of the line above the list.
    fn counter(&self, scene: &Scene, room: Room, open: f32, cx: &App) -> Option<AnyElement> {
        let state = self.gracil.read(cx);
        let text = state.text;
        let shown = state.list_open || open > 0.0;
        let words = match &scene.counter {
            // On its way out at the end it only counts the last one.
            _ if scene.moment == Moment::Finished && !shown => {
                text.counter(state.queue.len(), state.queue.len())
            }
            Some(words) => words.clone(),
            None if shown => text.files(state.queue.len()),
            None if state.queue.len() > 1 => {
                let files = state.queue.len();
                text.counter(files - state.left(), files)
            }
            None => return None,
        };
        let toggle = tell(&self.gracil, |gracil, _| {
            if gracil.list_open {
                gracil.list_open = false;
            } else {
                gracil.show_list(None);
            }
        });
        let label = if state.list_open {
            text.hide_files
        } else {
            text.view_files
        };
        let seen = self.count.value().max(open);
        if seen <= 0.0 {
            return None;
        }
        let (x, y) = room.middle.centre();
        // Centred under the pile, or as close to it as the words leave room for.
        let half = room.aside.map_or(0.0, |aside| (x - aside - 12.0).max(0.0));
        // Without piles it has the corner to itself.
        let top = if room.aside.is_some() { y + 34.0 } else { 16.0 };
        Some(
            div()
                .absolute()
                .right(px(12.0))
                .opacity(seen.min(1.0))
                .top(px(mix(top, 32.0, open)))
                .min_w(px(2.0 * half * (1.0 - open)))
                .flex()
                .justify_center()
                .child(
                    Button::quiet("counter", format!("{label}. {words}"), toggle)
                        .words(words)
                        .hint(label)
                        .unfolds(state.list_open, open)
                        .small(),
                )
                .into_any_element(),
        )
    }

    /// The controls that are always in the same place: adding files, stopping, pausing and how
    /// new files are saved, which opens into its three choices right there.
    fn foot(&self, scene: &Scene, width: f32, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let gracil = &self.gracil;
        let state = gracil.read(cx);
        let text = state.text;
        let unfolded = self.unfolded.value().clamp(0.0, 1.0);
        let seen = self.controls.value().clamp(0.0, 1.0);
        let scale = theme::text_scale(cx);
        let paused = state.paused;
        let (stopping, pausing) = (self.stopping.value(), self.pausing.value());
        let now = place_of(state.always()) as usize;
        let adding = self.adding.value();
        // Elsewhere there is a button for it.
        let removable = scene.moment == Moment::Choosing && state.any_removable();
        let view = cx.entity();
        let folded = div()
            .size_full()
            .absolute()
            .opacity(1.0 - stretch(unfolded, 0.0, 0.3))
            .px(px(12.0))
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap(px(4.0))
                    .opacity(seen * adding.clamp(0.0, 1.0))
                    .when(adding > 0.0, |left| {
                        left.child(Button::round(
                            "add files",
                            text.add_to_batch,
                            Icon::AddFile,
                            32.0,
                            tell(gracil, Gracil::choose_files),
                        ))
                        .child(Button::round(
                            "add folders",
                            text.add_folders_to_batch,
                            Icon::AddFolder,
                            32.0,
                            tell(gracil, Gracil::choose_folders),
                        ))
                    })
                    .when(stopping > 0.0, |left| {
                        let stop = tell(gracil, |gracil, _| gracil.stop());
                        left.child(div().opacity(stopping.min(1.0)).child(Button::round(
                            "stop",
                            text.stop_all,
                            Icon::Stop,
                            32.0,
                            stop,
                        )))
                    })
                    .when(stopping <= 0.0 && removable, |left| {
                        let clear = tell(gracil, |gracil, cx| gracil.clear(false, cx));
                        left.child(Button::round("empty", text.clear, Icon::Close, 32.0, clear))
                    }),
            )
            .when(pausing > 0.0, |foot| {
                let (label, shape) = if paused {
                    (text.resume, Icon::Play)
                } else {
                    (text.pause, Icon::Pause)
                };
                foot.child(
                    div().opacity(pausing.min(1.0)).child(
                        Button::round(
                            "pause",
                            label,
                            shape,
                            40.0,
                            tell(gracil, Gracil::toggle_pause),
                        )
                        .hint("")
                        .filled(paused),
                    ),
                )
            })
            .child(
                div().flex_1().flex().justify_end().opacity(seen).child(
                    Button::quiet(
                        "setting",
                        format!("{}: {}", text.always, text.always_choices[now]),
                        move |_, cx| {
                            view.update(cx, |this, cx| {
                                this.setting = true;
                                cx.notify();
                            });
                        },
                    )
                    .words(text.always_choices[now])
                    .hint(text.always_tip)
                    .unfolds(false, 0.0)
                    .small(),
                ),
            );
        let foot = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(mix(FOOT, FOOT_OPEN, unfolded) * scale.min(1.5)));
        if unfolded <= 0.0 {
            return foot.child(folded);
        }

        let step = (width - 2.0 * EDGE - 4.0) / 3.0;
        // What the mark covers is written on it, so both stay readable as it slides.
        let at = self.chosen.value();
        let names = |color, under: bool| {
            let mut place = -1.0;
            text.always_choices.map(|name| {
                place += 1.0;
                // Not under a mark at rest, which may be fading.
                let covered = under && (at - place).abs() < 0.001;
                div()
                    .w(px(step))
                    .h_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .caption()
                    .text_color(color)
                    .when(!covered, |it| it.child(name))
            })
        };
        let marked = step * at;
        let choices = CHOICES.into_iter().enumerate().map(|(place, choice)| {
            let is_on = place == now;
            div()
                .id(("choice", place))
                .role(Role::RadioButton)
                .aria_label(text.always_choices[place])
                .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
                .tab_index(0)
                .w(px(step))
                .h_full()
                .rounded(px(5.0))
                .border_2()
                .border_color(gpui::transparent_black())
                .focus_visible(|style| style.border_color(palette.ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.setting = false;
                    this.set_always(choice, cx);
                }))
        });
        foot.when(unfolded < 0.3, |foot| foot.child(folded)).child(
            div()
                .id("setting open")
                .role(Role::RadioGroup)
                .aria_label(text.always)
                .absolute()
                .size_full()
                .px(px(EDGE))
                .pb(px(16.0))
                .flex()
                .flex_col()
                .justify_end()
                .gap(px(6.0))
                .opacity(stretch(unfolded, 0.35, 1.0))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.setting = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .caption()
                        .text_center()
                        .text_color(palette.soft)
                        .child(text.always),
                )
                .child(
                    div()
                        .relative()
                        .h(px(32.0 * scale.min(1.5)))
                        .p(px(2.0))
                        .rounded(px(7.0))
                        .bg(faded(palette.track, 0.55))
                        .child(div().size_full().flex().children(names(palette.ink, true)))
                        .child(
                            div()
                                .absolute()
                                .top(px(2.0))
                                .bottom(px(2.0))
                                .left(px(2.0 + marked))
                                .w(px(step))
                                .rounded(px(5.0))
                                .bg(palette.accent)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left(px(-marked))
                                        .flex()
                                        .children(names(palette.on_accent, false)),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(2.0))
                                .bottom(px(2.0))
                                .left(px(2.0))
                                .flex()
                                .children(choices),
                        ),
                ),
        )
    }

    /// Over the picture: pressing it pauses, which it says to the pointer, and pulling it carries the results away.
    fn over_picture(
        &self,
        scene: &Scene,
        open: f32,
        palette: &Palette,
        cx: &App,
    ) -> Option<AnyElement> {
        let state = self.gracil.read(cx);
        let rect = self.stage.middle(Some((CORNER, stage_share(open))))?;
        let working =
            scene.moment == Moment::Working && (state.paused || state.being_worked_on() > 0);
        let which = (scene.done.len() < 2).then_some(scene.centre).flatten();
        let shape = if state.paused {
            Icon::Play
        } else {
            Icon::Pause
        };
        let toggle = tell(&self.gracil, Gracil::toggle_pause);
        let over = rect
            .place()
            .id("picture")
            .group("picture")
            .flex()
            .items_center()
            .justify_center();
        Some(if working {
            let side = mix(44.0, 28.0, open);
            over.on_click(move |_, window, cx| toggle(window, cx))
                .child(
                    div()
                        .size(px(side))
                        .rounded(px(side / 2.0))
                        .bg(palette.raised)
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.0)
                        .group_hover("picture", |style| style.opacity(1.0))
                        .child(icon(shape, side * 0.45, palette.ink)),
                )
                .into_any_element()
        } else if scene.moment == Moment::Finished {
            files::carried_out(over.cursor_grab(), &self.gracil, which).into_any_element()
        } else {
            return None;
        })
    }
}

/// How far the stage has gone to its corner when the list is `open` this far: ahead of the words,
/// which would cross it otherwise.
fn stage_share(open: f32) -> f32 {
    (open * 1.6).min(1.0)
}

/// Where a choice stands among the three.
fn place_of(choice: Option<Choice>) -> f32 {
    CHOICES
        .iter()
        .position(|other| *other == choice)
        .unwrap_or_default() as f32
}

/// The room for the stage in a window this large, once the words have theirs.
fn room(width: f32, height: f32, scale: f32) -> Room {
    let tall = (height - 28.0 - 250.0 * scale).clamp(56.0, 320.0);
    let wide = (tall * 1.3).min(width - 192.0).max(tall);
    let aside = wide / 2.0 + 38.0 + 14.0 * scale;
    Room {
        middle: Rect::new((width - wide) / 2.0, 28.0, wide, tall),
        aside: (aside + 44.0 <= width / 2.0 && tall >= 96.0).then_some(aside),
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(window, cx);
        let scale = theme::text_scale(cx);
        let view = window.viewport_size();
        let (width, height) = (f32::from(view.width), f32::from(view.height));
        let room = room(width, height, scale);
        let mut scene = Scene::of(self.gracil.read(cx));
        self.advance(&mut scene, room, window, cx);

        let title = self.gracil.read(cx).title();
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
        let reveal = self.gracil.update(cx, |gracil, _| gracil.reveal.take());
        self.files.follow(self.gracil.read(cx), reveal, scale);

        // Past its mark a movement keeps the shape of things, never their order.
        let open = self.open.value().clamp(0.0, 1.0);
        let under = stretch(open, 0.0, 0.3);
        let follows = stretch(open, 0.35, 1.0);
        let leaving = scene.moment == Moment::Leaving;
        let foot = if leaving { 0.0 } else { FOOT * scale.min(1.5) };
        let header = HEADER.max(12.0 + 72.0 * scale + 8.0);
        let bar = 32.0 * scale;
        let list_height = (height - header - bar - foot).max(0.0);

        let stage = self
            .stage
            .draw(Some((CORNER, stage_share(open))), &palette, window);
        let said = self.said.said(&scene);
        let (fresh, notice) = (self.said.seen(), self.notice.value().clamp(0.0, 1.0));
        let under_words = (under < 1.0).then(|| {
            let actions = self.actions(&said, cx);
            div()
                .w_full()
                .opacity(1.0 - under)
                .pt(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .when(!actions.is_empty(), |under| {
                    under.child(
                        div()
                            .opacity(stretch(fresh, 0.35, 1.0))
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap(px(8.0))
                            .children(actions),
                    )
                })
                .children(
                    self.notice(&said, &palette, cx)
                        .map(|line| line.opacity(notice * stretch(fresh, 0.5, 1.0))),
                )
        });
        let words = div()
            .absolute()
            .left(px(mix(EDGE, CORNER.x + CORNER.w + 16.0, follows)))
            .right(px(mix(EDGE, 108.0 * scale.min(1.6), follows)))
            .top(px(mix(room.middle.y + room.middle.h + 20.0, 8.0, follows)))
            .child(self.words(&said, self.held_over, follows, &palette, cx))
            .children(under_words);

        let spoken = scene.sentence();
        let news = scene.news();
        let files = (follows > 0.0).then(|| {
            // It rises from the controls right behind the words, which it never touches.
            let top = mix(height - foot, header, follows);
            let this = cx.entity();
            let scrollbar = self.files.scrollbar(
                list_height,
                &palette,
                {
                    let this = this.clone();
                    move |at, _, cx| {
                        this.update(cx, |this, _| this.files.hold(at));
                    }
                },
                {
                    let this = this.clone();
                    move |to, _, cx| {
                        this.update(cx, |this, cx| {
                            this.files.pull(to, list_height);
                            cx.notify();
                        });
                    }
                },
                move |_, cx| this.update(cx, |this, _| this.files.release()),
            );
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(top))
                .bottom(px(foot))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top_0()
                        .h(px(bar + list_height))
                        .child(files::bar(&self.gracil, &palette, cx))
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(list_height))
                                .child(self.files.draw(
                                    &self.gracil,
                                    scene.files_label(self.gracil.read(cx)).into(),
                                ))
                                .children(scrollbar),
                        ),
                )
        });
        let counter = self.counter(&scene, room, follows, cx);
        let over_picture = self.over_picture(&scene, open, &palette, cx);
        let foot = {
            let seen = self.foot.value().clamp(0.0, 1.0);
            (seen > 0.0).then(|| self.foot(&scene, width, &palette, cx).opacity(seen))
        };

        div()
            .id("window")
            .key_context("Main")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(spoken.clone())
            .size_full()
            .relative()
            .overflow_hidden()
            .when(theme::paints_ground(cx), |root| root.bg(palette.ground))
            .text_color(palette.ink)
            .on_action(cx.listener(|this, _: &Back, _, cx| this.back(cx)))
            .on_action(
                cx.listener(|this, _: &ChooseFiles, _, cx| this.tell(cx, Gracil::choose_files)),
            )
            .on_action(
                cx.listener(|this, _: &ChooseFolders, _, cx| this.tell(cx, Gracil::choose_folders)),
            )
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.tell(cx, Gracil::paste)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.tell(cx, Gracil::undo_clear)))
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
                    if !this.held_over && !ours {
                        this.held_over = true;
                        cx.notify();
                    }
                }),
            )
            .on_file_drop_exit(cx.listener(|this, _, _, cx| {
                this.held_over = false;
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.drop_files(paths.paths(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
            .children(files)
            .child(controls::progress(&scene))
            // The pictures pass in front of it on their way to their pile.
            .children(counter)
            .children(stage)
            .children(over_picture)
            .child(words)
            .children(foot)
            .child(controls::spoken(news))
    }
}

/// How much larger the window has to be for text this much larger.
pub fn larger_by(scale: f32) -> gpui::Size<gpui::Pixels> {
    size(px(110.0 * (scale - 1.0)), px(190.0 * (scale - 1.0)))
}
