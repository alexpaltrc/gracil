//! The list: every file with its picture, how it goes and what can be done with it.

use gpui::{
    AnyElement, AnyWindowHandle, App, Div, DragMoveEvent, Empty, Entity, ListAlignment, ListOffset,
    ListState, MouseButton, MouseMoveEvent, Role, SharedString, Stateful, Window, div, list, point,
    prelude::*, px,
};
use gracil_core::job::JobState;
use gracil_core::queue::{Job, JobId};

use super::controls::{Button, Hint, tell};
use super::icons::{Icon, icon};
use super::picture;
use super::scene;
use super::stage::{Rect, outline, portrait};
use super::theme::{self, Letters, Palette, faded};
use crate::app::Gracil;
use crate::work::{Choice, Outcome};

/// A row's height, unless what happened to its file needs more words.
const ROW: f32 = 56.0;
/// A row's picture, inside the line that says how far its file is.
const PICTURE: f32 = 40.0;
/// The column it stands in, as wide as the picture above the list.
const WIDE: f32 = 56.0;
/// Rows drawn past each edge, so scrolling never shows a gap.
const PAST: f32 = 160.0;

/// What decides how tall the rows are and which file is on each.
type Shape = (usize, Option<JobId>, usize, bool, u32);

pub struct Files {
    rows: ListState,
    shape: Option<Shape>,
    /// Where on the scrollbar it was taken hold of.
    held: f32,
}

/// The scrollbar being pulled.
struct Pull;

impl Files {
    pub fn new() -> Self {
        Self {
            rows: ListState::new(0, ListAlignment::Top, px(PAST)),
            shape: None,
            held: 0.0,
        }
    }

    /// Takes in what changed on the list, staying where it was scrolled to.
    pub fn follow(&mut self, gracil: &Gracil, reveal: Option<JobId>, scale: f32) {
        let count = gracil.queue.len();
        let shape = (
            count,
            gracil.queue.jobs().first().map(|job| job.id),
            gracil.attention_count(),
            gracil.finished().is_some(),
            (scale * 100.0) as u32,
        );
        if self.shape != Some(shape) {
            let top = self.rows.logical_scroll_top();
            self.rows.reset_with_uniform_height(count, px(ROW * scale));
            self.rows.scroll_to(ListOffset {
                item_ix: top.item_ix.min(count.saturating_sub(1)),
                ..top
            });
            self.shape = Some(shape);
        }
        if let Some(row) = reveal.and_then(|id| gracil.row_of(id)) {
            // Not against the edge: what comes before it says where in the list it is.
            self.rows.scroll_to(ListOffset {
                item_ix: row.saturating_sub(1),
                offset_in_item: px(0.0),
            });
        }
    }

    pub fn draw(&self, gracil: &Entity<Gracil>, words: SharedString) -> impl IntoElement + use<> {
        let gracil = gracil.clone();
        div()
            .id("files")
            .role(Role::List)
            .aria_label(words)
            .size_full()
            .child(
                list(self.rows.clone(), move |index, window, cx| {
                    row(index, &gracil, window, cx)
                })
                .size_full(),
            )
    }

    /// The scrollbar, over the right edge of a list `height` tall. `pull` hears where it is
    /// pulled to.
    pub fn scrollbar(
        &self,
        height: f32,
        palette: &Palette,
        press: impl Fn(f32, &mut Window, &mut App) + 'static,
        pull: impl Fn(f32, &mut Window, &mut App) + 'static,
        release: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Option<AnyElement> {
        let most = f32::from(self.rows.max_offset_for_scrollbar().y);
        if most <= 1.0 {
            return None;
        }
        let thumb = (height * height / (height + most)).max(32.0);
        let gone = -f32::from(self.rows.scroll_px_offset_for_scrollbar().y) / most;
        let top = gone.clamp(0.0, 1.0) * (height - thumb);
        let color = palette.edge;
        let bar = div()
            .id("scrollbar")
            .group("scrollbar")
            .absolute()
            .right_0()
            .top(px(top))
            .w(px(12.0))
            .h(px(thumb))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                press(f32::from(event.position.y) - top, window, cx);
            })
            .on_drag(Pull, |_, _, _, cx| cx.new(|_| Empty))
            .on_drag_move(move |event: &DragMoveEvent<Pull>, window, cx| {
                pull(f32::from(event.event.position.y), window, cx);
            })
            .on_mouse_up_out(MouseButton::Left, move |_, window, cx| release(window, cx))
            .child(
                div()
                    .absolute()
                    .right(px(3.0))
                    .top(px(3.0))
                    .bottom(px(3.0))
                    .w(px(2.0))
                    .rounded(px(3.0))
                    .bg(color)
                    .group_hover("scrollbar", |style| style.w(px(6.0))),
            );
        Some(bar.into_any_element())
    }

    pub fn hold(&mut self, at: f32) {
        self.held = at;
        self.rows.scrollbar_drag_started();
    }

    pub fn pull(&self, to: f32, height: f32) {
        let most = f32::from(self.rows.max_offset_for_scrollbar().y);
        let thumb = (height * height / (height + most)).max(32.0);
        let gone = (to - self.held) / (height - thumb).max(1.0);
        self.rows
            .set_offset_from_scrollbar(point(px(0.0), px(-gone.clamp(0.0, 1.0) * most)));
    }

    pub fn release(&self) {
        self.rows.scrollbar_drag_ended();
    }
}

fn row(index: usize, gracil: &Entity<Gracil>, window: &mut Window, cx: &mut App) -> AnyElement {
    let palette = theme::palette(window, cx);
    let scale = theme::text_scale(cx);
    let Some(job) = gracil.read(cx).row(index).cloned() else {
        return Empty.into_any_element();
    };
    let id = job.id;
    let state = gracil.read(cx);
    let text = state.text;
    let outcome = state.outcomes.get(&id);
    let status = scene::status(state, &job);
    let sizes = outcome.and_then(Outcome::sizes);
    let amiss = status.reason.is_some();
    let waiting = state.is_waiting(id);
    let can_replace = outcome.is_some_and(|outcome| outcome.can_choose(Choice::Replace));
    let placed = matches!(outcome, Some(Outcome::Placed { .. }));
    let removable = state.can_remove(&job);
    let lost = state.folder_problem == Some(id);
    let count = state.queue.len();
    let number = match (sizes, job.state, job.fraction) {
        (Some(sizes), ..) => text.shrunk(sizes.smaller_by()),
        (None, JobState::Compressing | JobState::Paused, Some(share)) => {
            crate::text::progress(share)
        }
        _ => String::new(),
    };
    let note = match (sizes, job.state) {
        (Some(sizes), _) => format!("{} · {}", text.change(sizes), status.label),
        (None, JobState::Compressing) => text.compressing.to_owned(),
        _ => status.label.clone(),
    };
    let reason = if lost {
        Some(text.cannot_show_in_folder)
    } else {
        status.reason
    };
    let name = job.file_name();
    let sentence = [name.as_str(), &number, &note, reason.unwrap_or_default()]
        .into_iter()
        .filter(|words| !words.is_empty())
        .collect::<Vec<_>>()
        .join(". ");
    let group: SharedString = format!("row {index}").into();

    let act = |name: &'static str| (name, index);
    let actions = div()
        .absolute()
        .right(px(16.0))
        .top_0()
        .h(px(ROW * scale))
        .flex()
        .items_center()
        .gap(px(2.0))
        .when(waiting && can_replace, |actions| {
            let press = tell(gracil, move |gracil, cx| {
                gracil.choose(id, Choice::Replace, cx);
            });
            actions.child(
                Button::quiet(act("replace"), text.replace, press)
                    .words(text.always_choices[0])
                    .small()
                    .within(group.clone()),
            )
        })
        .when(waiting, |actions| {
            let press = tell(gracil, move |gracil, cx| {
                gracil.choose(id, Choice::SaveCopy, cx);
            });
            actions.child(
                Button::quiet(act("copy"), text.save_copy, press)
                    .small()
                    .within(group.clone()),
            )
        })
        .when(!waiting, |actions| {
            let press = tell(gracil, move |gracil, _| gracil.show_in_folder(id));
            actions.child(
                Button::round(
                    act("folder"),
                    text.show_in_folder,
                    Icon::Folder,
                    28.0,
                    press,
                )
                .within(group.clone()),
            )
        })
        .when(removable, |actions| {
            let press = tell(gracil, move |gracil, _| gracil.remove(id));
            actions.child(
                Button::round(
                    act("remove"),
                    text.remove_from_list,
                    Icon::Close,
                    28.0,
                    press,
                )
                .within(group.clone()),
            )
        });

    let words = div()
        .flex_1()
        .min_w_0()
        .py(px(8.0 * scale))
        .child(
            div()
                .id(("name", index))
                .body()
                .text_color(palette.ink)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .tooltip(Hint::of(job.path.display().to_string()))
                .child(name),
        )
        .child(
            div()
                .caption()
                .steady()
                .text_color(if amiss || waiting {
                    palette.ink
                } else {
                    palette.soft
                })
                .truncate()
                .child(note),
        )
        .when_some(reason, |words, reason| {
            words.child(div().caption().text_color(palette.warn).child(reason))
        });

    div()
        .id(("row", index))
        .group(group.clone())
        .role(Role::ListItem)
        .aria_label(sentence)
        .aria_position_in_set(index + 1)
        .aria_size_of_set(count)
        .relative()
        .w_full()
        .min_h(px(ROW * scale))
        .pl(px(20.0))
        .pr(px(20.0))
        .flex()
        .items_start()
        .gap(px(16.0))
        .child(thumbnail(&job, sizes.is_some(), &palette, window, cx))
        .child(words)
        .child(
            div()
                .body()
                .steady()
                .flex_none()
                .min_w(px(44.0))
                .h(px(ROW * scale))
                .flex()
                .items_center()
                .justify_end()
                .text_color(palette.ink)
                .group_hover(group.clone(), |style| style.opacity(0.0))
                .child(number),
        )
        .child(actions)
        .when(placed, |row| carried_out(row, gracil, Some(id)))
        .into_any_element()
}

/// A file's picture on its row, with the line around it that says how far it is.
fn thumbnail(
    job: &Job,
    smaller: bool,
    palette: &Palette,
    window: &Window,
    cx: &mut App,
) -> AnyElement {
    let tall = ROW * theme::text_scale(cx);
    let picture = picture::picture(job, false, cx);
    let shape = picture.as_ref().map_or(1.0, |picture| picture.shape);
    let shape = shape.clamp(0.6, 1.7);
    let (w, h) = (PICTURE.min(PICTURE * shape), PICTURE.min(PICTURE / shape));
    let rect = Rect::around(WIDE / 2.0, tall / 2.0, w, h);
    let share = job.fraction.unwrap_or(0.0) as f32;
    let color = match () {
        () if smaller => None,
        () if !job.state.is_finished() && share > 0.0 => Some((palette.accent, share)),
        () => None,
    };
    let around = Rect::around(WIDE / 2.0, tall / 2.0, w + 7.0, h + 7.0);
    div()
        .relative()
        .flex_none()
        .w(px(WIDE))
        .h(px(tall))
        .child(portrait(
            rect,
            4.0,
            1.0,
            picture.as_ref(),
            job.kind,
            palette,
            window.scale_factor(),
        ))
        .when_some(color, |place, (color, share)| {
            place
                .child(outline(around, 7.0, 1.5, 1.0, faded(palette.track, 1.0)))
                .child(outline(around, 7.0, 1.5, share, faded(color, 1.0)))
        })
        .into_any_element()
}

/// Lets `element` be pressed and pulled out of the window with the result it stands for, or all
/// of them (ADR 0083).
pub fn carried_out(
    element: Stateful<Div>,
    gracil: &Entity<Gracil>,
    which: Option<JobId>,
) -> Stateful<Div> {
    let gracil = gracil.clone();
    element.on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
        if event.pressed_button == Some(MouseButton::Left) {
            let from: AnyWindowHandle = window.window_handle();
            gracil.update(cx, |gracil, cx| gracil.carry(from, which, cx));
        }
    })
}

/// The line above the rows: what can be done with many of them at once.
pub fn bar(gracil: &Entity<Gracil>, palette: &Palette, cx: &App) -> Div {
    let state = gracil.read(cx);
    let text = state.text;
    let (copies, replaced, again) = (
        state.waiting_count(),
        state.pending_for(Choice::Replace).len(),
        state.retry_count(),
    );
    let (sizes, smaller) = state.total();
    let count = |words: fn(&str) -> String, count: usize| words(&crate::text::number(count));
    let nothing = copies == 0 && again == 0;
    div()
        .px(px(14.0))
        .h(px(32.0 * theme::text_scale(cx)))
        .flex()
        .items_center()
        .gap(px(2.0))
        .when(copies > 1, |bar| {
            let save = tell(gracil, |gracil, cx| {
                gracil.choose_all(Choice::SaveCopy, cx);
            });
            bar.child(Button::quiet("save all", count(text.save_all_copies, copies), save).small())
        })
        .when(copies > 1 && replaced > 0, |bar| {
            let words = match replaced {
                1 => text.replace_one.to_owned(),
                _ => count(text.replace_all, replaced),
            };
            let replace = tell(gracil, |gracil, cx| gracil.choose_all(Choice::Replace, cx));
            bar.child(Button::quiet("replace all", words, replace).small())
        })
        .when(again > 0, |bar| {
            let retry = tell(gracil, Gracil::retry);
            bar.child(Button::quiet("retry", count(text.retry_files, again), retry).small())
        })
        .when(nothing && smaller > 1 && state.left() > 0, |bar| {
            bar.child(
                div()
                    .caption()
                    .steady()
                    .px(px(8.0))
                    .text_color(palette.soft)
                    .min_w_0()
                    .truncate()
                    .child(text.in_all(sizes)),
            )
        })
        .child(div().flex_1())
        .when(state.any_removable(), |bar| {
            let clear = tell(gracil, Gracil::clear_open);
            bar.child(Button::quiet("clear", text.clear, clear).small())
        })
}

/// A quiet mark before words that need a look.
pub fn mark(palette: &Palette) -> impl IntoElement + use<> {
    icon(Icon::Warning, 14.0, palette.warn)
}
