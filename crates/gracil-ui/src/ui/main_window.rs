//! The main window: the stage, what it says, and the list that opens under it.
//!
//! Opening the list is one movement, `open`: the stage goes to the corner with the words right
//! under it, they come up beside it, and the list rises to them. It can turn back at any point.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Div, DragMoveEvent, Entity, ExternalPaths, FocusHandle, KeyDownEvent,
    MouseButton, Render, Role, Subscription, Toggled, Window, div, prelude::*, px, size,
};

use super::controls::{
    self, Back, Button, ChooseFiles, ChooseFolders, Hint, Mark, NextControl, Paste,
    PreviousControl, Undo, tell,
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
    /// How much room it has over the open list, when it can't wait.
    told: Spring,
    /// How much of the controls that can wait is seen, and of those that are not always there.
    controls: Spring,
    adding: Spring,
    stopping: Spring,
    clearing: Spring,
    pausing: Spring,
    /// The whole line of them, which goes while Gracil asks about leaving.
    foot: Spring,
    /// The setting for new files is open, and how far; where its mark is.
    setting: bool,
    /// Where the keyboard is on it, folded and open.
    folded: FocusHandle,
    choices: [FocusHandle; 3],
    unfolded: Spring,
    chosen: Spring,
    pointed: bool,
    /// Files from File Explorer are held over the window.
    held_over: bool,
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
            told: Spring::share(0.0),
            controls: Spring::light(0.0),
            adding: Spring::light(0.0),
            stopping: Spring::light(0.0),
            clearing: Spring::light(0.0),
            pausing: Spring::light(0.0),
            foot: Spring::light(1.0),
            setting: false,
            folded: cx.focus_handle().tab_index(0).tab_stop(true),
            choices: CHOICES.map(|_| cx.focus_handle().tab_index(0).tab_stop(true)),
            unfolded: Spring::share(0.0),
            chosen: Spring::share(chosen),
            pointed: false,
            held_over: false,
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

    #[cfg(test)]
    pub fn top_row(&self) -> usize {
        self.files.top_row()
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.setting && matches!(key, "left" | "right") {
            let now = place_of(self.gracil.read(cx).always()) as usize;
            let next = if key == "left" {
                now.saturating_sub(1)
            } else {
                (now + 1).min(CHOICES.len() - 1)
            };
            self.set_always(CHOICES[next], cx);
            window.focus(&self.choices[next], cx);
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
        // Elsewhere there is a button for it.
        let removable = scene.moment == Moment::Choosing && !open && state.any_removable();
        let can_pause = state.paused || state.being_worked_on() > 0;
        self.open.send(f32::from(open), now);
        self.unfolded.send(f32::from(self.setting), now);
        self.chosen.send(place_of(always), now);
        let wanted = self.pointed
            || self.setting
            || window.last_input_was_keyboard()
            || scene.moment == Moment::Empty;
        self.controls.send(f32::from(wanted), now);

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
                if scene.lists {
                    if !scene.above_list {
                        scene.note = job.file_name();
                    }
                } else {
                    scene.name = job.file_name();
                }
            }
            moving
        });
        moving |= self.said.follow(scene, now, still);
        self.told.send(f32::from(open && is_told(scene)), now);
        let notice = self.said.said(scene).notice;
        if self.noticed.map(|it| std::mem::discriminant(&it))
            != notice.map(|it| std::mem::discriminant(&it))
        {
            self.notice.put(0.0);
        }
        self.noticed = notice;
        self.notice.send(1.0, now);
        // An empty window has its own buttons for that.
        let adding = scene.moment != Moment::Empty || scene.offers();
        self.adding.send(f32::from(adding), now);
        self.stopping.send(f32::from(busy), now);
        self.stopping.moves(now, still);
        // It takes the place of the one to stop, once that has gone.
        let clear = removable && self.stopping.value() <= 0.0;
        self.clearing.send(f32::from(clear), now);
        self.pausing.send(f32::from(can_pause), now);
        self.foot
            .send(f32::from(scene.moment != Moment::Leaving), now);
        for spring in [
            &mut self.open,
            &mut self.notice,
            &mut self.told,
            &mut self.controls,
            &mut self.adding,
            &mut self.stopping,
            &mut self.clearing,
            &mut self.pausing,
            &mut self.foot,
            &mut self.unfolded,
            &mut self.chosen,
        ] {
            moving |= spring.moves(now, still);
        }
        if self.gracil.read(cx).emptying.is_some() && self.open.value() < 0.3 {
            let gracil = self.gracil.clone();
            cx.defer(move |cx| {
                gracil.update(cx, |gracil, cx| gracil.act(cx, Gracil::list_folded));
            });
        }
        self.keep_the_keyboard(place_of(always) as usize, window, cx);
        if moving {
            window.request_animation_frame();
        }
    }

    /// The keyboard goes along with the setting as it opens and closes, while both ends of the
    /// way are there.
    fn keep_the_keyboard(&self, chosen: usize, window: &mut Window, cx: &mut Context<Self>) {
        let unfolded = self.unfolded.value();
        let to = if self.setting && unfolded > 0.0 && self.folded.is_focused(window) {
            &self.choices[chosen]
        } else if !self.setting
            && unfolded < 0.3
            && self.choices.iter().any(|choice| choice.is_focused(window))
        {
            &self.folded
        } else {
            return;
        };
        let to = to.clone();
        cx.defer_in(window, move |_, window, cx| window.focus(&to, cx));
    }

    /// The number or the few words; the file's name, or how the list goes, which opens it; and what
    /// else there is to know. `aside`, from 0 to 1, they go from the middle to the left.
    fn words(&self, scene: &Scene, aside: f32, palette: &Palette, cx: &App) -> Div {
        let state = self.gracil.read(cx);
        let text = state.text;
        let path = scene
            .centre
            .and_then(|id| state.where_is(id))
            .map(|path| path.display().to_string());
        // Whichever line has the file's name shows where it is.
        let (path_of_name, path_of_note) = if scene.lists {
            (None, path)
        } else {
            (path, None)
        };
        let lit = self.held_over;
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
        let line = |words: Div| {
            div()
                .w_full()
                .flex()
                .child(div().flex_grow(1.0 - aside).flex_basis(px(0.0)))
                .child(words.min_w_0().flex_shrink_1())
                .child(div().flex_grow(1.0).flex_basis(px(0.0)))
        };
        let tone = if scene.tone == Tone::Amiss && !scene.is_number {
            palette.warn
        } else {
            palette.ink
        };
        let fresh = self.said.seen();
        let centred = aside < 0.5;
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
                    .when(centred, Styled::text_center)
                    .child(big),
            ))
            .when(!scene.name.is_empty(), |words| {
                words.child(if scene.lists {
                    line(
                        div()
                            .opacity(self.said.name_seen())
                            // Its words against the others, not its edge.
                            .ml(px(-8.0 * aside))
                            .child(self.list_button(scene, cx)),
                    )
                } else {
                    line(
                        div()
                            .opacity(self.said.name_seen())
                            .body()
                            .steady()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_middle()
                            .when(centred, Styled::text_center)
                            .child(
                                div()
                                    .id("name")
                                    .w_full()
                                    .overflow_hidden()
                                    .text_ellipsis_middle()
                                    .when_some(path_of_name, |name, path| {
                                        name.tooltip(Hint::of(path))
                                    })
                                    .child(scene.name.clone()),
                            ),
                    )
                })
            })
            .when(!note.is_empty(), |words| {
                let is_name = scene.lists && scene.moment == Moment::Working && !scene.above_list;
                // A result that couldn't be saved says why here.
                let amiss = scene.moment == Moment::Choosing && scene.tone == Tone::Amiss;
                let color = match () {
                    () if lit => palette.accent,
                    () if amiss => palette.warn,
                    () => palette.soft,
                };
                words.child(line(
                    div()
                        .opacity(fresh)
                        .caption()
                        .steady()
                        .text_color(color)
                        .when(centred, |note| {
                            note.text_center().max_w(px(360.0 * theme::text_scale(cx)))
                        })
                        .map(|note| {
                            if is_name {
                                note.overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis_middle()
                            } else if centred {
                                note
                            } else {
                                note.truncate()
                            }
                        })
                        .child(
                            div()
                                .id("note")
                                .when(is_name, |name| {
                                    name.w_full().overflow_hidden().text_ellipsis_middle()
                                })
                                .when_some(
                                    path_of_note.filter(|_| is_name && !lit),
                                    |name, path| name.tooltip(Hint::of(path)),
                                )
                                .child(note),
                        ),
                ))
            })
    }

    /// How the list goes, which opens it and closes it again.
    fn list_button(&self, scene: &Scene, cx: &App) -> Button {
        let state = self.gracil.read(cx);
        let label = if state.list_open {
            state.text.hide_files
        } else {
            state.text.view_files
        };
        let toggle = tell(&self.gracil, |gracil, _| {
            if gracil.list_open {
                gracil.list_open = false;
            } else {
                gracil.show_list(None);
            }
        });
        Button::quiet("list", format!("{label}. {}", scene.name), toggle)
            .words(scene.name.clone())
            .hint(label)
            .unfolds(state.list_open, self.open.value().clamp(0.0, 1.0))
            .line()
            .mark(
                (scene.moment == Moment::Finished && scene.is_number && scene.tone != Tone::Held)
                    .then_some(Mark::Done),
            )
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
            // Whoever left files behind most likely came back for them.
            Moment::Empty if scene.offers() => vec![Button::main(
                "resume",
                text.carry_on,
                tell(gracil, Gracil::continue_unfinished),
            )],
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
                let (words, clear) = new_list();
                // One of the files saved, or the only one there is.
                let shown = scene.done.first().copied().or(scene.centre);
                let show = |id| {
                    let show = tell(gracil, move |gracil, cx| gracil.show_in_folder(id, cx));
                    Button::main("folder", text.show_in_folder, show)
                        .hint(files::show_in_folder_hint(state, id))
                };
                let review = tell(gracil, |gracil, _| gracil.show_problem());
                let mut actions = Vec::new();
                if scene.tone == Tone::Amiss && scene.lists {
                    actions.push(Button::main("review", text.review_files, review));
                } else if state.retry_count() > 0 {
                    actions.push(Button::main(
                        "retry",
                        text.retry,
                        tell(gracil, Gracil::retry),
                    ));
                } else if scene.is_number
                    && let Some(show) = shown.map(show)
                {
                    actions.push(show);
                }
                actions.push(if actions.is_empty() {
                    Button::main("new", words, clear)
                } else {
                    Button::quiet("new", words, clear)
                });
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
        let state = gracil.read(cx);
        let text = state.text;
        let open_list = tell(gracil, |gracil, _| gracil.show_list(None));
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
        let pending = |count| {
            press("pending", text.ready(count), |gracil, _| {
                gracil.show_pending();
            })
        };
        let parts: Vec<AnyElement> = match scene.notice? {
            Notice::Cleared => vec![
                said(text.list_cleared.to_owned()),
                press("undo", text.undo.to_owned(), Gracil::undo_clear),
            ],
            Notice::NothingFound => vec![said(text.no_files_found.to_owned())],
            Notice::Attention(count) => {
                let waiting = state.waiting_count();
                let also = waiting > usize::from(scene.moment != Moment::Working);
                let attention = Button::quiet(
                    "attention",
                    text.need_attention(count),
                    tell(gracil, |gracil, _| gracil.show_problem()),
                )
                .small()
                .mark(Mark::Amiss);
                [
                    Some(attention.into_any_element()),
                    also.then(|| pending(waiting)),
                ]
                .into_iter()
                .flatten()
                .collect()
            }
            Notice::Listed => {
                let files = state.queue.len();
                vec![
                    Button::quiet("listed", text.view_files, open_list)
                        .words(text.files(files))
                        .unfolds(false, 0.0)
                        .small()
                        .into_any_element(),
                ]
            }
            Notice::Pending(count) => vec![pending(count)],
            Notice::Unfinished(count) => {
                let resume = (scene.moment != Moment::Empty).then(|| {
                    press(
                        "resume",
                        text.carry_on.to_owned(),
                        Gracil::continue_unfinished,
                    )
                });
                let forget = Button::round(
                    "forget",
                    text.forget_unfinished,
                    Icon::Close,
                    24.0,
                    tell(gracil, |gracil, _| gracil.forget_unfinished()),
                );
                [
                    Some(said(text.unfinished(count))),
                    resume,
                    Some(forget.into_any_element()),
                ]
                .into_iter()
                .flatten()
                .collect()
            }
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

    /// The controls that are always in the same place: adding files, stopping, pausing and how
    /// new files are saved, which opens into its three choices right there.
    fn foot(&self, width: f32, palette: &Palette, cx: &mut Context<Self>) -> Div {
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
        let clearing = self.clearing.value();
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
                    .when(stopping <= 0.0 && clearing > 0.0, |left| {
                        let clear = tell(gracil, |gracil, cx| gracil.clear(false, cx));
                        left.child(div().opacity(clearing.min(1.0)).child(Button::round(
                            "empty",
                            text.clear,
                            Icon::Close,
                            32.0,
                            clear,
                        )))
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
                div().flex_1().flex().justify_end().child(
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
                    .small()
                    .focus(&self.folded),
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
                // Not under a mark that is there, or as good as there: it may be fading.
                let covered = under && (at - place).abs() < 0.02;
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
                .track_focus(&self.choices[place])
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
        let which = scene.carries();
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

/// Whether what else there is to know has to be seen with the list open as well.
fn is_told(scene: &Scene) -> bool {
    matches!(
        scene.notice,
        Some(Notice::Cleared | Notice::NothingFound | Notice::Unfinished(_))
    )
}

/// How far the stage has gone to its corner when the list is `open` this far: ahead of the words,
/// which come up beside it once it is there.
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
fn room(width: f32, height: f32, scale: f32, pixels: f32) -> Room {
    let tall = (height - 28.0 - 250.0 * scale).clamp(56.0, 320.0);
    let wide = (tall * 1.3).min(width - 208.0).max(tall);
    let aside = wide / 2.0 + 50.0;
    Room {
        middle: Rect::new((width - wide) / 2.0, 28.0, wide, tall),
        aside: (aside + 54.0 <= width / 2.0 && tall >= 96.0).then_some(aside),
        scale: pixels,
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(window, cx);
        let scale = theme::text_scale(cx);
        let view = window.viewport_size();
        let (width, height) = (f32::from(view.width), f32::from(view.height));
        let room = room(width, height, scale, window.scale_factor());
        let mut scene = Scene::of(self.gracil.read(cx));
        self.advance(&mut scene, room, window, cx);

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
        // What can't wait goes over the list while it is open, which makes room for it.
        let told = self.told.value().clamp(0.0, 1.0);
        let line = 28.0 * scale * told;
        let list_height = (height - header - bar - line - foot).max(0.0);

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
                .map(|under| {
                    let notice = self
                        .notice(&said, &palette, cx)
                        .map(|line| line.opacity(notice * stretch(fresh, 0.5, 1.0)));
                    let actions = (!actions.is_empty()).then(|| {
                        div()
                            .opacity(stretch(fresh, 0.35, 1.0))
                            .flex()
                            .justify_center()
                            .gap(px(8.0))
                            .map(|line| match actions.len() {
                                // Too large to share a line.
                                2.. if scale > 2.0 => line.flex_col().items_center(),
                                // The last one has no edge to be seen: its words end the line.
                                2.. => line.pl(px(14.0)),
                                _ => line,
                            })
                            .children(actions.into_iter().map(Button::once))
                    });
                    // What the buttons are about goes before them; the rest is only by the way.
                    if matches!(said.notice, Some(Notice::Attention(_))) || said.offers() {
                        under.children(notice).children(actions)
                    } else {
                        under.children(actions).children(notice)
                    }
                })
        });
        // Right under the picture all the way to its corner, and from there up to its side.
        let (aside, up) = (stretch(open, 0.05, 0.6), stretch(open, 0.35, 1.0));
        let above = mix(
            room.middle.y + room.middle.h,
            CORNER.y + CORNER.h,
            stage_share(open),
        );
        let words = div()
            .absolute()
            .left(px(mix(EDGE, CORNER.x + CORNER.w + 16.0, aside)))
            .right(px(EDGE))
            .top(px(mix(above + 20.0, 8.0, up * up * (3.0 - 2.0 * up))))
            .child(self.words(&said, aside, &palette, cx))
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
                // On its way out it takes no more presses (ADR 0091).
                .when(self.open.target() < 1.0, |list| {
                    list.capture_any_mouse_down(|_, _, cx| cx.stop_propagation())
                })
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top_0()
                        .h(px(line + bar + list_height))
                        .when(told > 0.0, |list| {
                            let told = is_told(&said)
                                .then(|| self.notice(&said, &palette, cx))
                                .flatten()
                                .map(|line| line.justify_start().px(px(22.0)).opacity(told));
                            list.child(div().h(px(line)).overflow_hidden().children(told))
                        })
                        .child(files::bar(&self.gracil, cx))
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
        let over_picture = self.over_picture(&scene, open, &palette, cx);
        let foot = {
            let seen = self.foot.value().clamp(0.0, 1.0);
            (seen > 0.0).then(|| self.foot(width, &palette, cx).opacity(seen))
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
                cx.listener(|this, _: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let ours = this.gracil.read(cx).is_carrying();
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
