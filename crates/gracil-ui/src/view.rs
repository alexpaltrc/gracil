//! Focus + Drawer (spec §31–§32): one file in focus, with the ring that follows it from its first
//! moment to its last (ADR 0076), and everything else one quiet click away.

use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::time::Duration;

use gracil_core::job::JobState;
use gracil_core::queue::{Job, JobId};
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{self as plain, Paragraph as _};
use iced::alignment::Vertical;
use iced::widget::operation::{self, AbsoluteOffset};
use iced::widget::text::Wrapping;
use iced::widget::{Id, Space, button, column, container, row, scrollable, text, tooltip};
use iced::{Center, Color, Element, Fill, Font, Padding, Size, Task, Theme, window};

use crate::app::{DrawerSection, EngineState, Finished, Gracil, Message};
use crate::appear::appear;
use crate::card::card;
use crate::carry::carry;
use crate::dial::{self, BatchMark, Controls, Dial, Face, Shows};
use crate::focus::{RowControl, Scope, keyed, keyed_if, row_button};
use crate::pill::pill;
use crate::reveal::reveal;
use crate::style::{self, Surface, size, space};
use crate::work::{Choice, Failure, Outcome};

/// Longest file name shown before it is shortened in the middle.
const LARGE_NAME_CHARS: usize = 28;
const DRAWER_NAME_CHARS: usize = 26;
/// The mini-window is narrower than the main window's small focus.
const MINI_NAME_CHARS: usize = 22;
const TOOLTIP_WIDTH: f32 = 240.0;
/// Ordinary rows occupy one line. Rows with instructions reserve a few more lines.
const ROW_HEIGHT: f32 = 30.0;
const ATTENTION_EXTRA: f32 = 48.0;
/// Rows built beyond each edge of what is in sight, so scrolling never shows a gap.
const ROWS_BEYOND: usize = 4;
/// The list, so it can be scrolled to a file.
pub const DRAWER_LIST: Id = Id::new("drawer-list");

/// The heights of the window's lines, in logical pixels: the view shares out the window's room
/// from them, so each is held to its own.
const FOOTER: f32 = 28.0;
const ALWAYS: f32 = 26.0;
const NOTE: f32 = 26.0;
const DRAWER_HEADER: f32 = 26.0;
const DRAWER_SUM: f32 = 16.0;

/// The large focus (ADR 0076): the ring in the middle, a line above it for what it stands for,
/// and room below for how it goes and what to do next. Both are held to their heights, so the
/// ring stays where it is while the words around it change.
const ABOVE_RING: f32 = 30.0;
const BELOW_RING: f32 = 88.0;
const LARGE: f32 = ABOVE_RING + space::M + dial::SIZE + space::M + BELOW_RING;
/// What the focus keeps clear above and below what it shows.
const FOCUS_EDGE: f32 = space::S;
/// The least of the list that shows, however small the window: its header and two files.
const DRAWER_LEAST: f32 = 2.0 * space::S + DRAWER_HEADER + space::XS + 2.0 * ROW_HEIGHT;

/// The main window's size when it opens, in logical pixels: room for the large focus, with its
/// ring in the middle.
pub const WINDOW: Size = Size::new(440.0, 480.0);
pub const MIN_WINDOW: Size = Size::new(360.0, 340.0);

/// How far down the list is scrolled and how tall its visible part is, in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DrawerScroll {
    pub offset: f32,
    pub height: f32,
}

impl DrawerScroll {
    /// Scrolled so the row at `index` is in sight, a row below the top when it can be.
    pub fn showing(self, index: usize, attention: &[usize], all_expanded: bool) -> Self {
        let top = row_top(index, attention, all_expanded);
        if top >= self.offset
            && row_top(index + 1, attention, all_expanded) <= self.offset + self.height
        {
            return self;
        }
        Self {
            offset: row_top(index.saturating_sub(1), attention, all_expanded),
            ..self
        }
    }

    /// Puts the list back where this says, once it is built: a list folded away forgets its place.
    pub fn restore<T>(self) -> Task<T> {
        operation::scroll_to(
            DRAWER_LIST,
            AbsoluteOffset {
                x: 0.0,
                y: self.offset,
            },
        )
    }

    /// The rows of a list of `len` that are in sight, or nearly, in a list `height` tall: the
    /// list tells its height only once it is scrolled, and may have grown with the window since.
    fn rows(
        self,
        len: usize,
        height: f32,
        attention: &[usize],
        all_expanded: bool,
    ) -> Range<usize> {
        let height = self.height.max(height).max(0.0);
        let offset = self.offset.max(0.0);
        let first = row_at(offset, len, attention, all_expanded);
        let edge = offset + height;
        let last = row_at(edge, len, attention, all_expanded);
        let last = last + usize::from(row_top(last, attention, all_expanded) < edge);
        let start = first.saturating_sub(ROWS_BEYOND).min(len);
        start..(last + ROWS_BEYOND).clamp(start, len)
    }
}

fn row_top(index: usize, attention: &[usize], all_expanded: bool) -> f32 {
    let expanded = if all_expanded {
        index
    } else {
        attention.partition_point(|&row| row < index)
    };
    index as f32 * ROW_HEIGHT + expanded as f32 * ATTENTION_EXTRA
}

fn row_at(offset: f32, len: usize, attention: &[usize], all_expanded: bool) -> usize {
    let (mut first, mut end) = (0, len);
    while first < end {
        let mid = first + (end - first) / 2;
        if row_top(mid + 1, attention, all_expanded) <= offset {
            first = mid + 1;
        } else {
            end = mid;
        }
    }
    first
}

/// How the main window's room is shared out (ADR 0076).
struct Room {
    /// How tall the focus is at the current point in the transition.
    focus: f32,
    /// How tall the list is while open.
    drawer: f32,
    /// Vertical spacing relaxes as the window grows. Horizontal margins stay the same.
    gap: f32,
}

impl Room {
    fn of(state: &Gracil) -> Self {
        Self::for_window(
            state.main_size.height,
            !state.queue.is_empty(),
            !state.offered.is_empty() && !state.queue.is_empty(),
            state.cleared.is_some(),
            state.drawer_progress,
        )
    }

    fn for_window(
        height: f32,
        listed: bool,
        offered: bool,
        cleared: bool,
        drawer_progress: f32,
    ) -> Self {
        let gap = (space::XS + (height - MIN_WINDOW.height) * 0.1).clamp(space::XS, space::M);
        let lines = [
            (true, ALWAYS),
            (listed, FOOTER),
            (offered, NOTE),
            (cleared, NOTE),
        ];
        let lines: f32 = lines
            .iter()
            .filter(|(shown, _)| *shown)
            .map(|(_, height)| height + gap)
            .sum();
        let inside = height - 2.0 * gap - lines;
        // An open list takes all the room but the small focus's, however many files it holds, so
        // the window is laid out the same way every time it opens.
        let small_focus = dial::SMALL + 2.0 * gap.max(FOCUS_EDGE);
        let drawer = (inside - small_focus - gap).max(DRAWER_LEAST);
        let focus = inside
            - if listed {
                (drawer + gap) * drawer_progress
            } else {
                0.0
            };
        Self { focus, drawer, gap }
    }

    /// On shorter windows the path moves off the list, leaving more room for its rows.
    fn compact(&self) -> bool {
        self.gap < space::M
    }

    /// Whether the focus has room for the ring in its middle.
    fn large(&self) -> bool {
        self.focus >= LARGE + 2.0 * FOCUS_EDGE
    }

    /// How far down the large focus starts, so the ring is in the very middle of the focus while
    /// there is room: the words below it take more room than the line above.
    fn lift(&self) -> f32 {
        (self.focus - 2.0 * FOCUS_EDGE - LARGE).clamp(0.0, BELOW_RING - ABOVE_RING)
    }
}

pub fn view(state: &Gracil, window: window::Id) -> Element<'_, Message> {
    if state.is_mini(window) {
        // Kept hidden between openings, it draws nothing, so nothing in it moves.
        if !state.mini_is_open() {
            return column![].into();
        }
        return mini(state, window);
    }
    let room = Room::of(state);
    // The question before leaving takes the focus, and files dragged over the window light it.
    let asking = state.confirming_exit;
    let lit = state.hovering == Some(window) && !asking;
    let large = room.large();
    let shows = if asking {
        exit_question(state)
    } else {
        focus(state, lit, &room)
    };
    let shows = appear(shown(state, large), face(style::card, lit), shows);
    let focus = card(
        style::card,
        lit,
        if large || asking || state.focused().is_none() {
            container(shows)
                .center(Fill)
                .padding([FOCUS_EDGE, space::M])
        } else {
            container(shows)
                .center_y(Fill)
                .width(Fill)
                .padding([FOCUS_EDGE, space::M])
        },
    );

    let mut content = column![focus].spacing(room.gap);
    let padding = [room.gap, space::M];
    if asking {
        return container(content).padding(padding).into();
    }
    if !state.offered.is_empty() && !state.queue.is_empty() {
        content = content.push(note(offer(state, false)));
    }
    if state.cleared.is_some() {
        content = content.push(undo(state));
    }
    if !state.queue.is_empty() {
        let mut below = column![footer(state, lit)];
        if state.drawer_open || state.drawer_progress > 0.0 {
            below = below.push(reveal(
                column![Space::new().height(room.gap), drawer(state, &room)],
                state.drawer_progress,
                state.drawer_open,
            ));
        }
        content = content.push(below);
    }
    // Always in sight, the empty window included: it is also what File Explorer's menu follows,
    // so it can be set before the files come (ADR 0057).
    content = content.push(always(state));
    container(content).padding(padding).into()
}

/// The color of `surface`, lit or not: what a view coming in on it fades in from.
fn face(surface: Surface, lit: bool) -> impl Fn(&Theme) -> Color + Copy {
    move |theme| surface(theme, f32::from(lit)).0
}

/// A number that changes when what it is made `of` does.
fn key(of: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    hasher.finish()
}

/// Files left unfinished the last time Gracil closed, and a way to carry on with them or let them
/// go (ADR 0042). A quiet line, never a dialog (spec §2.3).
fn offer(state: &Gracil, primary: bool) -> iced::widget::Row<'_, Message> {
    row![
        keyed(
            Scope::Main,
            button(
                text(format!(
                    "{} · {}",
                    state.text.carry_on,
                    state.text.unfinished(state.offered.len())
                ))
                .size(if primary { size::BODY } else { size::CAPTION })
            )
            .padding([space::XS, space::S])
            .style(if primary {
                style::action_button
            } else {
                style::quiet_button
            })
            .on_press(Message::ContinueUnfinished)
        ),
        icon_button(
            "\u{e711}",
            state.text.forget_unfinished,
            Message::LetGoUnfinished,
        ),
    ]
    .spacing(space::XS)
    .align_y(Center)
}

/// For a few seconds after Clear: a quiet way to put the list back, never a question first.
fn undo(state: &Gracil) -> Element<'_, Message> {
    note(row![
        text(if state.cleared_for_new_batch {
            state.text.new_batch_started
        } else {
            state.text.list_cleared
        })
        .size(size::CAPTION)
        .style(style::muted),
        keyed(
            Scope::Main,
            button(text(state.text.undo).size(size::CAPTION))
                .style(style::quiet_button)
                .on_press(Message::Undo)
        ),
    ])
}

/// A quiet line of its own between the focus and the foot of the window.
fn note<'a>(line: iced::widget::Row<'a, Message>) -> Element<'a, Message> {
    container(line.spacing(space::S).align_y(Center))
        .center_x(Fill)
        .center_y(NOTE)
        .into()
}

/// "Always (Replace / Ask / Save copy)": what to do with every finished file, or, in the middle,
/// ask each time (ADR 0025, ADR 0060).
fn always(state: &Gracil) -> Element<'_, Message> {
    let selected = match state.always() {
        Some(Choice::Replace) => 0,
        None => 1,
        Some(Choice::SaveCopy) => 2,
    };
    let pill = pill(Scope::Main, state.text.always_choices, selected, |index| {
        Message::Always(match index {
            0 => Some(Choice::Replace),
            2 => Some(Choice::SaveCopy),
            _ => None,
        })
    });
    let label = if state.editing_default {
        format!("{} ▴", state.text.close_default)
    } else if state.always() == Some(Choice::Replace) {
        format!("{} ▾", state.text.automatic_replace)
    } else {
        format!(
            "{} · {} ▾",
            state.text.always, state.text.always_choices[selected]
        )
    };
    let toggle = keyed(
        Scope::Main,
        hint(
            button(text(label).size(size::CAPTION))
                .style(style::quiet_button)
                .on_press(Message::ToggleDefault),
            state.text.always_tip,
        ),
    );
    let mut lines = row![toggle].spacing(space::S).align_y(Center);
    if state.editing_default {
        lines = lines.push(pill);
    }
    container(lines).center_x(Fill).center_y(ALWAYS).into()
}

/// Which view the focus shows, as a number that changes when the view does, so the new one can
/// come in softly: the question before leaving, files dragged over, the empty window, a file
/// without a ring, or the ring, which stays through everything it shows (ADR 0076): then only
/// the words around it change, each coming in softly by itself.
fn shown(state: &Gracil, large: bool) -> u64 {
    if state.confirming_exit {
        key(0)
    } else if state.selected.is_none() && state.finished().is_some() {
        key((2, large))
    } else if let Some(job) = state.focused() {
        match ring(state, job, false) {
            Some(_) => key((2, large)),
            None => key((3, job.id, large)),
        }
    } else {
        key(4)
    }
}

fn focus<'a>(state: &'a Gracil, lit: bool, room: &Room) -> Element<'a, Message> {
    let surface = face(style::card, false);
    // Once everything is done, a clear "done" instead of the last file (ADR 0039).
    if state.selected.is_none()
        && let Some(finished) = state.finished()
    {
        return if room.large() {
            large(done_scene(state, &finished), surface, room.lift())
        } else {
            small_done(state, &finished, Scope::Main, surface)
        };
    }
    match state.focused() {
        Some(job) if !room.large() => small_file(state, job, Scope::Main, surface),
        Some(job) => match ring(state, job, false) {
            Some(ring) => large(file_scene(state, job, ring), surface, room.lift()),
            None => ringless(state, job),
        },
        None => {
            let unavailable = cannot_work(state);
            let recovering = !state.offered.is_empty() && state.gathering == 0;
            let title = if lit {
                state.text.release_to_add
            } else if state.gathering > 0 {
                state.text.looking
            } else if state.no_files_found.is_some() {
                state.text.no_files_found
            } else {
                unavailable.unwrap_or(state.text.drop_files_here)
            };
            let mut empty = column![
                text("\u{e8b7}")
                    .font(Font::with_name("Segoe Fluent Icons"))
                    .size(34)
                    .style(style::muted),
                text(title)
                    .size(if unavailable.is_some() {
                        size::BODY
                    } else {
                        size::TITLE
                    })
                    .align_x(Center)
            ];
            if unavailable.is_none() && state.gathering == 0 {
                let note = match state.always() {
                    Some(Choice::SaveCopy) => state.text.copies_beside_originals,
                    Some(Choice::Replace) => state.text.replace_on_intake,
                    None => state.text.ask_on_intake,
                };
                empty = empty.push(
                    text(note)
                        .size(size::CAPTION)
                        .style(style::muted)
                        .align_x(Center),
                );
            }
            if recovering {
                empty = empty.push(offer(state, true));
            }
            empty
                .push(
                    row![
                        keyed(
                            Scope::Main,
                            button(text(state.text.choose_files).size(size::BODY))
                                .padding([space::XS, space::M])
                                .style(if recovering || state.gathering > 0 {
                                    style::quiet_button
                                } else {
                                    style::action_button
                                })
                                .on_press(Message::ChooseFiles),
                        ),
                        keyed(
                            Scope::Main,
                            button(text(state.text.choose_folders).size(size::CAPTION))
                                .style(style::quiet_button)
                                .on_press(Message::ChooseFolders),
                        ),
                    ]
                    .spacing(space::S)
                    .align_y(Center)
                    .wrap(),
                )
                .spacing(space::S)
                .align_x(Center)
                .max_width(320)
                .into()
        }
    }
}

/// Why nothing could be compressed now, said from the start in the empty window rather than only
/// once files fail (ADR 0066): Gracil was opened inside its zip, or part of it is missing.
fn cannot_work(state: &Gracil) -> Option<&'static str> {
    if crate::place::inside_zip() {
        Some(state.text.inside_zip)
    } else if matches!(state.engine, EngineState::Unavailable) {
        Some(state.text.ffmpeg_missing)
    } else {
        None
    }
}

/// The ring for `job`, when it has one: at work, or done and smaller, with how much in its
/// middle. While Gracil works through more than one file it stands for the whole list (ADR 0034,
/// item 13), unless the user picked another file in the list to look at.
fn ring(state: &Gracil, job: &Job, can_stop: bool) -> Option<Dial> {
    if !state.shows_dial(job) {
        let sizes = state.outcomes.get(&job.id)?.sizes()?;
        return Some(Dial {
            shows: Shows::File(job.id),
            fraction: None,
            face: Face::Saved(state.text.shrunk(sizes.smaller_by())),
        });
    }
    let picked_another = state
        .selected
        .is_some_and(|picked| state.current().is_some_and(|current| current.id != picked));
    let list = state.list_progress().filter(|_| !picked_another);
    let fraction = list.map_or(job.fraction, |list| Some(list.fraction));
    let preparing = match job.state {
        JobState::Preparing => true,
        JobState::Pending | JobState::Prepared => matches!(state.engine, EngineState::Starting),
        _ => false,
    };
    Some(Dial {
        shows: list.map_or(Shows::File(job.id), |list| Shows::List(list.round)),
        fraction,
        face: Face::Working(Controls {
            paused: state.paused,
            // Pause and resume act on every file being worked on (ADR 0040); only putting a
            // result in place can't be held.
            can_pause: job.state != JobState::Finalizing,
            can_stop,
            stop_word: state.text.stop_all,
            // Before the ring starts filling, its marble breathes, so a long first moment never
            // looks stuck (ADR 0055).
            getting_ready: preparing && fraction.is_none_or(|fraction| fraction <= 0.0),
            resting: state.is_resting(),
        }),
    })
}

/// The ring once the whole list is done.
fn done_ring(state: &Gracil, finished: &Finished) -> Dial {
    Dial {
        shows: Shows::Finished,
        fraction: None,
        face: Face::Done(if finished.failed > 0 {
            BatchMark::Review
        } else if state.interrupted() {
            BatchMark::Interrupted
        } else if finished.compressed > 0 {
            BatchMark::Saved
        } else {
            BatchMark::Unchanged
        }),
    }
}

/// What the ring stands for, and how it goes, for the file in focus: a ring for the whole list
/// is named after how many files it holds, not after one of them, and its percentage is the
/// whole list's. With a number that changes when the name does.
fn heading<'a>(
    state: &'a Gracil,
    job: &'a Job,
    ring: Option<&Dial>,
    name_chars: usize,
    name_size: f32,
) -> (Element<'a, Message>, u64, Status) {
    let list = ring
        .filter(|ring| matches!(ring.shows, Shows::List(_)))
        .and_then(|_| state.list_progress());
    match list {
        Some(list) => (
            text(state.text.compressing_files(list.files))
                .size(name_size)
                .wrapping(Wrapping::None)
                .into(),
            key((0, list.round)),
            match job.state {
                JobState::Compressing if !state.waiting_for_battery(job.state) => {
                    Status::plain(crate::text::progress(list.fraction))
                }
                _ => status(state, job),
            },
        ),
        // The whole path on hover, for a name that is shortened or one of several alike.
        None => (
            hint_owned(
                name(job, name_chars, name_size),
                job.path.display().to_string(),
            ),
            key((1, job.id)),
            detail(state, job),
        ),
    }
}

/// What the large focus shows around its ring.
struct Scene<'a> {
    above: Element<'a, Message>,
    ring: Dial,
    /// What pressing the ring and moving it carries out of the window, once it is done.
    carries: Option<Message>,
    below: Element<'a, Message>,
    /// Numbers that change when what is above and below the ring does.
    keys: (u64, u64),
}

/// The large focus: `scene` laid out around its ring, `lift` pixels down. The ring is the same
/// drawing whatever the scene, so it turns from one into the next instead of starting again,
/// and only the words around it come in anew.
fn large<'a>(
    scene: Scene<'a>,
    surface: impl Fn(&Theme) -> Color + Copy + 'a,
    lift: f32,
) -> Element<'a, Message> {
    column![
        Space::new().height(lift),
        container(appear(scene.keys.0, surface, scene.above))
            .center_x(Fill)
            .align_bottom(ABOVE_RING),
        Space::new().height(space::M),
        carry(scene.ring.keyed(Scope::Main, dial::SIZE), scene.carries),
        Space::new().height(space::M),
        container(appear(scene.keys.1, surface, scene.below))
            .center_x(Fill)
            .align_top(BELOW_RING),
    ]
    .align_x(Center)
    .max_width(360)
    .into()
}

/// A file with its ring: its name above, and below how it goes or what to do with it.
fn file_scene<'a>(state: &'a Gracil, job: &'a Job, ring: Dial) -> Scene<'a> {
    let (above, above_key, shown) = heading(state, job, Some(&ring), LARGE_NAME_CHARS, size::TITLE);
    let mut below = column![status_line(&shown, size::BODY, Explain::Below)]
        .spacing(space::S)
        .align_x(Center);
    let outcome = state.outcomes.get(&job.id);
    match outcome {
        Some(ready @ Outcome::Ready { extension, .. }) => {
            if let Some(change) = format_change(state, job, extension) {
                below = below.push(caption(change));
            }
            below = below.push(choices(state, job, Scope::Main, ready));
        }
        Some(Outcome::Placed { choice, path, .. }) => {
            below = below.push(caption(placed_caption(state, job, *choice, path)));
        }
        _ => {}
    }
    if matches!(ring.face, Face::Working(_)) {
        below = below.push(keyed(
            Scope::Main,
            button(text(state.text.stop_all).size(size::CAPTION))
                .style(style::quiet_button)
                .on_press(Message::Cancel),
        ));
    }
    if let Some(back) = way_back(state) {
        below = below.push(back);
    }
    let stage = match outcome {
        Some(Outcome::Ready { .. }) => 1,
        Some(Outcome::Placed { .. }) => 2,
        _ => 0,
    };
    Scene {
        above,
        below: below.into(),
        keys: (above_key, key((stage, ring.shows))),
        ring,
        carries: carries(state, Scope::Main, job),
    }
}

/// The whole list is done. The ring stays in place and the main action opens the file list.
fn done_scene<'a>(state: &'a Gracil, finished: &Finished) -> Scene<'a> {
    let headline = state.text.headline(finished, state.interrupted());
    let width = (state.main_size.width - 4.0 * space::M).min(360.0);
    let above = text(headline.clone())
        .size(fitting(&headline, width))
        .wrapping(Wrapping::None);
    let mut below = column![].spacing(space::XS).align_x(Center);
    let sizes = state
        .text
        .placed_sizes(finished)
        .collect::<Vec<_>>()
        .join("  ·  ");
    if !sizes.is_empty() {
        below = below.push(text(sizes).size(size::BODY).align_x(Center));
    }
    let summary = state.text.summary(finished);
    if !summary.is_empty() {
        below = below.push(
            text(summary)
                .size(size::CAPTION)
                .style(style::muted)
                .align_x(Center),
        );
    }
    if finished.compressed > 0
        && finished.failed == 0
        && finished.already == 0
        && state.show_drag_hint()
    {
        below = below.push(caption((state.text.drag_ring)(
            finished.compressed,
            &crate::text::number(finished.compressed),
        )));
    }
    below = below.push(done_actions(state));
    Scene {
        above: above.into(),
        ring: done_ring(state, finished),
        carries: carries_all(state, Scope::Main),
        below: below.into(),
        keys: (key((2, &headline)), key(2)),
    }
}

fn show_files(state: &Gracil) -> Element<'static, Message> {
    let label = if state.finished().is_some_and(|finished| finished.failed > 0) {
        state.text.review_files
    } else {
        state.text.view_files
    };
    keyed(
        Scope::Main,
        button(text(label).size(size::BODY))
            .padding([space::XS, space::M])
            .style(style::action_button)
            .on_press(Message::ShowFiles),
    )
}

fn new_batch(state: &Gracil) -> Element<'static, Message> {
    keyed(
        Scope::Main,
        button(text(state.text.new_batch).size(size::CAPTION))
            .padding([space::XS, space::S])
            .style(style::quiet_button)
            .on_press(Message::NewBatch),
    )
}

fn done_actions(state: &Gracil) -> Element<'static, Message> {
    row![show_files(state), new_batch(state)]
        .spacing(space::S)
        .align_y(Center)
        .wrap()
        .into()
}

/// The headline's size: a title's, or a little smaller when a longer line, in a language with
/// longer words, would otherwise not fit on one line in `width`.
fn fitting(headline: &str, width: f32) -> f32 {
    let wide = measure(headline, size::TITLE);
    if wide <= width {
        size::TITLE
    } else {
        (size::TITLE * width / wide).max(size::BODY)
    }
}

/// How wide `words` are on one line at `text_size`, in logical pixels.
fn measure(words: &str, text_size: f32) -> f32 {
    Paragraph::with_text(plain::Text {
        content: words,
        bounds: Size::INFINITE,
        size: text_size.into(),
        line_height: plain::LineHeight::default(),
        font: style::FONT,
        align_x: plain::Alignment::Default,
        align_y: Vertical::Top,
        shaping: plain::Shaping::default(),
        wrapping: plain::Wrapping::None,
    })
    .min_width()
}

/// Carrying a file that is done out of the window, where it was put (ADR 0083).
fn carries(state: &Gracil, scope: Scope, job: &Job) -> Option<Message> {
    match state.outcomes.get(&job.id) {
        Some(Outcome::Placed { .. }) => Some(Message::Carry(scope, Some(job.id))),
        _ => None,
    }
}

/// Carrying every file of the finished list that was put in place.
fn carries_all(state: &Gracil, scope: Scope) -> Option<Message> {
    let any = state
        .outcomes
        .values()
        .any(|outcome| matches!(outcome, Outcome::Placed { .. }));
    any.then_some(Message::Carry(scope, None))
}

/// A file without a ring, shown large: one that waits, was stopped or couldn't be compressed.
fn ringless<'a>(state: &'a Gracil, job: &'a Job) -> Element<'a, Message> {
    let (above, _, shown) = heading(state, job, None, LARGE_NAME_CHARS, size::TITLE);
    let mut content = column![above, status_line(&shown, size::BODY, Explain::Below)]
        .spacing(space::M)
        .align_x(Center)
        .max_width(320);
    if let Some(back) = way_back(state) {
        content = content.push(back);
    }
    content.into()
}

/// Looking at another file never hides the work: one quiet line leads back to it (spec §32.1).
fn way_back(state: &Gracil) -> Option<Element<'_, Message>> {
    let current = state.way_back()?;
    let label = format!(
        "‹  {}  ·  {}",
        shorten(&current.file_name(), DRAWER_NAME_CHARS),
        status(state, current).label
    );
    Some(keyed(
        Scope::Main,
        // No room of its own at its sides, so it lines up with the words above it.
        button(text(label).size(size::CAPTION).wrapping(Wrapping::None))
            .padding([2.0, 0.0])
            .style(style::quiet_button)
            .on_press(Message::ShowCurrent),
    ))
}

/// The small focus on a file: its ring, when it has one, beside its name, how it goes, and what
/// to do with it. The mini-window shows the same, with what waits after it.
fn small_file<'a>(
    state: &'a Gracil,
    job: &'a Job,
    scope: Scope,
    surface: impl Fn(&Theme) -> Color + 'a,
) -> Element<'a, Message> {
    let mini = scope == Scope::Mini;
    // Stopping is for the main window, where it is clear what stops (spec §55).
    let ring = ring(state, job, false);
    let name_chars = if mini {
        MINI_NAME_CHARS
    } else {
        LARGE_NAME_CHARS
    };
    let (name, name_key, mut shown) = heading(state, job, ring.as_ref(), name_chars, size::BODY);
    if mini && state.is_waiting(job.id) {
        shown.label = state.text.pending.to_owned();
    }
    if !mini && state.drawer_open && state.selected == Some(job.id) {
        shown.notice = None;
    }
    let explain = if mini {
        Explain::Link(job.id)
    } else if state.selected == Some(job.id) {
        Explain::Below
    } else {
        Explain::Hover
    };
    let mut details = column![name, status_line(&shown, size::CAPTION, explain)].spacing(space::XS);
    let outcome = state.outcomes.get(&job.id);
    match outcome {
        // The choice is made right here.
        Some(ready @ Outcome::Ready { extension, .. }) => {
            if let Some(change) = format_change(state, job, extension) {
                details = details.push(caption(change));
            }
            details = details.push(choices(state, job, scope, ready));
        }
        Some(Outcome::Placed { choice, path, .. })
            if !mini && !state.drawer_open && state.drawer_progress == 0.0 =>
        {
            details = details.push(caption(placed_caption(state, job, *choice, path)));
        }
        _ => {}
    }
    if !mini
        && ring
            .as_ref()
            .is_some_and(|r| matches!(r.face, Face::Working(_)))
    {
        details = details.push(keyed(
            Scope::Main,
            button(text(state.text.stop_all).size(size::CAPTION))
                .style(style::quiet_button)
                .on_press(Message::Cancel),
        ));
    }
    if !mini && let Some(back) = way_back(state) {
        details = details.push(back);
    }
    let stage = match outcome {
        Some(Outcome::Ready { .. }) => 1,
        Some(Outcome::Placed { .. }) => 2,
        _ => 0,
    };
    let carries = carries(state, scope, job);
    small(
        ring,
        carries,
        scope,
        key((name_key, stage)),
        surface,
        details.into(),
    )
}

/// The small focus once the whole list is done, including the tray's quiet summary.
fn small_done<'a>(
    state: &'a Gracil,
    finished: &Finished,
    scope: Scope,
    surface: impl Fn(&Theme) -> Color + 'a,
) -> Element<'a, Message> {
    let mut details =
        column![text(state.text.headline(finished, state.interrupted())).size(size::BODY)]
            .spacing(space::XS);
    let sizes = state
        .text
        .placed_sizes(finished)
        .collect::<Vec<_>>()
        .join("  ·  ");
    if !sizes.is_empty() {
        details = details.push(text(sizes).size(size::CAPTION));
    }
    let summary = state.text.summary(finished);
    let drawer_visible = state.drawer_open || state.drawer_progress > 0.0;
    if !summary.is_empty() && (scope != Scope::Main || !drawer_visible) {
        details = details.push(text(summary).size(size::CAPTION).style(style::muted));
    }
    if scope == Scope::Main && !drawer_visible {
        details = details.push(done_actions(state));
    }
    small(
        Some(done_ring(state, finished)),
        carries_all(state, scope),
        scope,
        key(2),
        surface,
        details.into(),
    )
}

/// The small focus: the ring, when there is one, with `details` beside it, which come in softly
/// when `changes` does while the ring stays.
fn small<'a>(
    ring: Option<Dial>,
    carries: Option<Message>,
    scope: Scope,
    changes: u64,
    surface: impl Fn(&Theme) -> Color + 'a,
    details: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut line = row![].spacing(space::M).align_y(Center);
    if let Some(ring) = ring {
        line = line.push(carry(ring.keyed(scope, dial::SMALL), carries));
    }
    line.push(appear(changes, surface, details)).into()
}

/// The mini-window next to the tray icon (spec §55): what is being worked on, with its ring to
/// pause it, what to do with a result, and a way into Gracil. Files can be dropped on it too.
fn mini(state: &Gracil, window: window::Id) -> Element<'_, Message> {
    let lit = state.hovering == Some(window);
    let surface = face(style::bare, false);
    let finished = state.finished().filter(|_| state.mini_shows_done());
    let (shows, body): (u64, Element<'_, Message>) = if lit {
        (
            key(1),
            text(state.text.release_to_add).size(size::BODY).into(),
        )
    } else if state.waiting_count() > 1 && state.left() == 0 {
        (
            key(5),
            text(state.text.ready(state.waiting_count()))
                .size(size::BODY)
                .into(),
        )
    } else if let Some(finished) = finished {
        (key(2), small_done(state, &finished, Scope::Mini, surface))
    } else {
        match state.mini_job() {
            Some(job) => (
                key((2, ring(state, job, false).is_none().then_some(job.id))),
                small_file(state, job, Scope::Mini, surface),
            ),
            None if state.gathering > 0 => {
                (key(3), text(state.text.looking).size(size::BODY).into())
            }
            None if state.no_files_found.is_some() => (
                key(6),
                text(state.text.no_files_found).size(size::BODY).into(),
            ),
            None => {
                let empty =
                    text(cannot_work(state).unwrap_or(state.text.drop_files_here)).size(size::BODY);
                (key(4), empty.into())
            }
        }
    };
    let controls = row![
        Space::new().width(Fill),
        keyed(
            Scope::Mini,
            button(text(state.text.open_gracil).size(size::CAPTION))
                .padding([space::XS, space::S])
                .style(style::quiet_button)
                .on_press(if state.waiting_count() > 1 {
                    Message::OpenPending
                } else if finished.is_some_and(|result| result.failed > 0) {
                    Message::OpenProblem
                } else {
                    Message::OpenMain
                })
        ),
        keyed(
            Scope::Mini,
            hint(
                button(text("×").size(size::BODY))
                    .padding([space::XS, space::S])
                    .style(style::quiet_button)
                    .on_press(Message::CloseMini),
                state.text.close_default
            )
        ),
    ]
    .align_y(Center);
    card(
        style::bare,
        lit,
        container(
            column![
                container(appear(shows, face(style::bare, lit), body))
                    .width(Fill)
                    .center_y(Fill),
                controls
            ]
            .height(Fill),
        )
        // The ring is as far from the window's left edge as from its top and bottom.
        .padding(Padding::new(space::S).left(space::M)),
    )
    .into()
}

/// Exit asked while work is in progress: what would stop, in so many words, and the two ways out
/// (spec §54.1). Shown in the window itself, never as a dialog (spec §2.3).
fn exit_question(state: &Gracil) -> Element<'_, Message> {
    let explanation = state.text.exit_explanation(
        state.being_worked_on(),
        state.waiting_to_compress(),
        state.waiting_count(),
        state.gathering > 0,
    );
    column![
        text(state.text.exit_question).size(size::TITLE),
        text(explanation).size(size::BODY).style(style::muted),
        // Carrying on is the safe answer, so it is the one in the accent, first, as in Windows'
        // own dialogs; leaving is still one click away.
        row![
            keyed(
                Scope::Main,
                button(text(state.text.keep_working).size(size::BODY))
                    .padding([space::XS, space::M])
                    .style(style::action_button)
                    .on_press(Message::KeepWorking)
            ),
            keyed(
                Scope::Main,
                button(text(state.text.exit).size(size::BODY))
                    .padding([space::XS, space::M])
                    .style(style::quiet_button)
                    .on_press(Message::ConfirmExit)
            ),
        ]
        .spacing(space::S),
    ]
    .spacing(space::M)
    .align_x(Center)
    .max_width(320)
    .into()
}

/// Replace and Save copy, the two things to do with a finished result (ADR 0009): full size in
/// the main window, smaller in the mini-window.
fn choices(state: &Gracil, job: &Job, scope: Scope, ready: &Outcome) -> Element<'static, Message> {
    let (text_size, padding, spacing) = match scope {
        Scope::Main => (size::BODY, [space::XS, space::M], space::S),
        // Five pixels above and below make it at least 24 pixels tall, easy to hit.
        Scope::Mini => (size::CAPTION, [5.0, space::S], space::XS),
    };
    let action = |label: &'static str, choice: Choice| {
        keyed(
            scope,
            button(text(label).size(text_size))
                .padding(padding)
                .style(if scope == Scope::Main && choice == Choice::SaveCopy {
                    style::action_button
                } else {
                    style::quiet_button
                })
                .on_press(Message::Choose(job.id, choice)),
        )
    };
    let copy = ready
        .can_choose(Choice::SaveCopy)
        .then(|| action(state.text.save_copy, Choice::SaveCopy));
    let replace = ready.can_choose(Choice::Replace).then(|| {
        let label = if scope == Scope::Mini {
            state.text.always_choices[0]
        } else {
            state.text.replace
        };
        action(label, Choice::Replace)
    });
    row![]
        .extend(copy.into_iter().chain(replace))
        .spacing(spacing)
        .into()
}

fn placed_caption(state: &Gracil, job: &Job, choice: Choice, path: &std::path::Path) -> String {
    let placed_name = path.file_name().unwrap_or_default().to_string_lossy();
    match choice {
        Choice::SaveCopy => state
            .text
            .saved_as(&shorten(&placed_name, LARGE_NAME_CHARS)),
        Choice::Replace if placed_name == job.file_name() => {
            state.text.replaced_the_original.to_owned()
        }
        Choice::Replace => state
            .text
            .replaced_by(&shorten(&placed_name, LARGE_NAME_CHARS)),
    }
}

/// Every video becomes an MP4 (ADR 0012), and every image other than a PNG a JPEG, or a PNG when
/// it has transparency (ADR 0034). When that changes the name, say so before the user chooses,
/// as the output format. The final filename can depend on the choice and existing files.
fn format_change(state: &Gracil, job: &Job, output: &OsStr) -> Option<String> {
    if job.path.extension() == Some(output) {
        return None;
    }
    Some(format!(
        "{} · {}",
        state.text.output_format,
        output.to_string_lossy().to_ascii_uppercase()
    ))
}

fn caption(label: String) -> Element<'static, Message> {
    text(label)
        .size(size::CAPTION)
        .style(style::muted)
        .wrapping(Wrapping::None)
        .into()
}

/// A job's state in a few words, plus an explanation behind a "!" when something needs it.
struct Status {
    label: String,
    notice: Option<&'static str>,
}

impl Status {
    fn plain(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            notice: None,
        }
    }
}

fn status(state: &Gracil, job: &Job) -> Status {
    match job.state {
        JobState::Pending | JobState::Preparing | JobState::Prepared | JobState::Compressing
            if state.paused =>
        {
            Status::plain(state.text.paused)
        }
        // A laptop's battery running low holds the work quietly, saying why (ADR 0063).
        JobState::Pending | JobState::Preparing | JobState::Prepared | JobState::Compressing
            if state.waiting_for_battery(job.state) =>
        {
            Status::plain(state.text.low_battery)
        }
        JobState::Pending | JobState::Prepared => match state.engine {
            EngineState::Starting => Status::plain(state.text.getting_ready),
            EngineState::Ready(_) => Status::plain(state.text.waiting),
            EngineState::Unavailable => Status {
                label: state.text.cannot_start.into(),
                notice: Some(if crate::place::inside_zip() {
                    state.text.inside_zip
                } else {
                    state.text.ffmpeg_missing
                }),
            },
        },
        // A file kept only online comes down first, at the connection's pace (ADR 0066).
        JobState::Preparing if state.is_downloading(job.id) => {
            Status::plain(state.text.downloading)
        }
        JobState::Preparing => Status::plain(state.text.getting_ready),
        JobState::Compressing => match job.fraction {
            Some(fraction) => Status::plain(crate::text::progress(fraction)),
            None => Status::plain(state.text.compressing),
        },
        JobState::Paused => Status::plain(state.text.paused),
        JobState::Finalizing => Status::plain(state.text.saving),
        JobState::Completed | JobState::Failed | JobState::Cancelled => {
            match state.outcomes.get(&job.id) {
                Some(Outcome::Ready { placing: true, .. }) => Status::plain(state.text.saving),
                Some(Outcome::Ready { sizes, problem, .. }) => Status {
                    label: state.text.smaller(sizes.smaller_by()),
                    notice: problem.map(|failure| state.text.failure(failure)),
                },
                Some(Outcome::Placed { sizes, .. }) => {
                    Status::plain(state.text.smaller(sizes.smaller_by()))
                }
                // Either way the file is left as it was, in the same words (ADR 0055).
                Some(Outcome::Failed(Failure::NotSmaller | Failure::AsSmallAsItGets)) => {
                    Status::plain(state.text.already_compressed)
                }
                Some(Outcome::Failed(failure)) => Status {
                    label: state.text.not_compressed.into(),
                    notice: Some(state.text.failure(*failure)),
                },
                _ => Status::plain(state.text.cancelled),
            }
        }
    }
}

/// The same in the focus, where the ring already says how much smaller a finished file is: its
/// size before and after instead (`120 MB → 78 MB`).
fn detail(state: &Gracil, job: &Job) -> Status {
    match state.outcomes.get(&job.id) {
        Some(Outcome::Ready {
            placing: false,
            sizes,
            problem,
            ..
        }) => Status {
            label: format!("{} · {}", state.text.pending, state.text.change(*sizes)),
            notice: problem.map(|failure| state.text.failure(failure)),
        },
        Some(Outcome::Placed { sizes, .. }) => Status::plain(state.text.change(*sizes)),
        _ if job.state == JobState::Compressing
            && !state.paused
            && !state.waiting_for_battery(job.state)
            && job.fraction.is_some() =>
        {
            Status::plain(format!(
                "{} · {}",
                state.text.compressing,
                crate::text::progress(job.fraction.unwrap_or_default())
            ))
        }
        _ => status(state, job),
    }
}

/// The drawer says what happened to a result in a few words, since the focus shows the details:
/// whether it still needs saving or what the user chose.
fn drawer_status(state: &Gracil, job: &Job) -> Status {
    match state.outcomes.get(&job.id) {
        Some(Outcome::Ready {
            placing: false,
            problem,
            ..
        }) => Status {
            label: state.text.to_save.to_owned(),
            notice: problem.map(|failure| state.text.failure(failure)),
        },
        Some(Outcome::Placed { choice, .. }) => Status::plain(match choice {
            Choice::Replace => state.text.replaced,
            Choice::SaveCopy => state.text.copy_saved,
        }),
        _ => status(state, job),
    }
}

/// Where a status's explanation goes.
enum Explain {
    /// In words under the status: the file shown large.
    Below,
    /// Behind the "!", which opens the main window on the file: the mini-window, too small for it.
    Link(JobId),
    /// Behind the "!", on hover: the list, and the small focus above it.
    Hover,
}

fn status_line(status: &Status, text_size: f32, explain: Explain) -> Element<'static, Message> {
    let label = text(status.label.clone())
        .size(text_size)
        .style(style::muted)
        .wrapping(Wrapping::None);
    let Some(explanation) = status.notice else {
        return label.into();
    };
    let mark = || text("!").size(size::BODY).style(style::notice);
    match explain {
        Explain::Below => column![
            row![label, mark()].spacing(space::S).align_y(Center),
            text(explanation)
                .size(size::CAPTION)
                .style(style::muted)
                .align_x(Center),
        ]
        .spacing(space::XS)
        .align_x(Center)
        .into(),
        Explain::Link(id) => row![
            label,
            keyed(
                Scope::Mini,
                hint(
                    button(mark())
                        .padding([0.0, space::XS])
                        .style(style::quiet_button)
                        .on_press(Message::Explain(id)),
                    explanation,
                ),
            ),
        ]
        .spacing(space::XS)
        .align_y(Center)
        .into(),
        Explain::Hover => row![label, hint(mark(), explanation)]
            .spacing(space::S)
            .align_y(Center)
            .into(),
    }
}

fn name(job: &Job, max_chars: usize, text_size: f32) -> Element<'static, Message> {
    text(shorten(&job.file_name(), max_chars))
        .size(text_size)
        .wrapping(Wrapping::None)
        .into()
}

/// The line under the focus: how the list goes on its left, and on its right the way into the
/// list and the way to add files. Always one line: what doesn't fit gives way, the least needed
/// first (ADR 0076).
fn footer(state: &Gracil, lit: bool) -> Element<'_, Message> {
    let waiting = state.waiting_count();
    let toggle = if waiting > 0 {
        state.text.ready(waiting)
    } else {
        state.text.view_files.to_owned()
    };
    let quiet = |label: String, message| {
        keyed(
            Scope::Main,
            button(text(label).size(size::CAPTION))
                .padding([space::XS, space::S])
                .style(style::quiet_button)
                .on_press(message),
        )
    };
    let done = state.finished().is_some();
    let show_new_batch = done && (state.drawer_open || state.selected.is_some());
    let add_controls = !done || state.drawer_open;
    let mut taken = if state.drawer_open {
        32.0
    } else if !done || state.selected.is_some() {
        measure(&toggle, size::CAPTION) + 2.0 * space::S
    } else {
        0.0
    };
    if show_new_batch {
        taken += measure(state.text.new_batch, size::CAPTION) + 2.0 * space::S;
    }
    if add_controls {
        taken += 64.0;
    }
    let list = if state.drawer_open {
        Some(icon_button(
            "\u{e70e}",
            state.text.hide_files,
            Message::ToggleDrawer,
        ))
    } else if !done || state.selected.is_some() {
        let action = if waiting > 0 {
            Message::OpenPending
        } else {
            Message::ToggleDrawer
        };
        Some(quiet(toggle, action))
    } else {
        None
    };
    let room = state.main_size.width - 2.0 * space::M - space::S - taken;
    let status: Element<'_, Message> = if state.drawer_open
        && waiting > 0
        && !lit
        && state.folder_problem.is_none()
        && state.no_files_found.is_none()
    {
        quiet(state.text.ready(waiting), Message::OpenPending)
    } else {
        text(if lit {
            state.text.release_to_add.to_owned()
        } else if state.drawer_open && state.folder_problem.is_some() {
            state.text.cannot_show_in_folder.to_owned()
        } else {
            summary(state, room)
        })
        .size(size::CAPTION)
        .style(style::muted)
        .into()
    };
    let mut footer = row![
        container(status)
            .width(Fill)
            .padding(Padding::default().left(space::S))
    ];
    if let Some(list) = list {
        footer = footer.push(list);
    }
    if show_new_batch {
        footer = footer.push(new_batch(state));
    }
    if add_controls {
        footer = footer.push(icon_button(
            "\u{e710}",
            state.text.add_to_batch,
            Message::ChooseFiles,
        ));
        footer = footer.push(icon_button(
            "\u{e8f4}",
            state.text.add_folders_to_batch,
            Message::ChooseFolders,
        ));
    }
    footer.align_y(Center).height(FOOTER).into()
}

/// How the list goes, in as many of its parts as fit on one line `room` wide. Once all is done,
/// the focus already says how it went, so the line says nothing.
fn summary(state: &Gracil, room: f32) -> String {
    if state.gathering == 0 && state.no_files_found.is_some() {
        return state.text.no_files_found.to_owned();
    }
    if state.selected.is_none() && state.finished().is_some() {
        return String::new();
    }
    let left = state.left();
    if left == 0 {
        return if state.gathering > 0 {
            state.text.looking_for_more.to_owned()
        } else {
            String::new()
        };
    }
    let count = state.text.files_left(left);
    let mut label = state.time_left().map_or_else(
        || count.clone(),
        |time| state.text.files_left_about(left, time),
    );
    if state.gathering > 0 {
        let scanning = format!("{label} · {}", state.text.looking_for_more);
        if measure(&scanning, size::CAPTION) <= room {
            return scanning;
        }
    }
    if measure(&label, size::CAPTION) > room {
        label = count;
    }
    if measure(&label, size::CAPTION) <= room {
        label
    } else {
        String::new()
    }
}

/// The list: a card of its own, `height` tall.
fn drawer<'a>(state: &'a Gracil, room: &Room) -> Element<'a, Message> {
    let height = room.drawer;
    let quiet = |label: String, message: Option<Message>| {
        keyed_if(
            Scope::Main,
            message.is_some(),
            button(text(label).size(size::CAPTION))
                .padding([5.0, space::S])
                .style(style::quiet_button)
                .on_press_maybe(message),
        )
    };

    let mut header = row![].align_y(Center);
    let mut header_width = 0.0;
    if state.waiting_count() >= 2 {
        for choice in [Choice::SaveCopy, Choice::Replace] {
            let ids = state.pending_for(choice);
            let count = crate::text::number(ids.len());
            let label = match choice {
                Choice::SaveCopy => (state.text.save_all_copies)(&count),
                Choice::Replace if ids.len() == 1 => (state.text.replace_one).to_owned(),
                Choice::Replace => (state.text.replace_all)(&count),
            };
            if !ids.is_empty() {
                header_width += measure(&label, size::CAPTION) + 2.0 * space::S;
                header = header.push(quiet(label, Some(Message::ChooseAll(choice, ids))));
            }
        }
    }
    let any_removable = state.any_removable();
    let clear = quiet(
        state.text.clear.into(),
        any_removable.then_some(Message::Clear),
    );
    let header: Element<'_, Message> = if state.finished().is_some() {
        let groups = DrawerSection::ALL.into_iter().filter_map(|section| {
            let count = state.drawer_rows(section)?.len();
            (count > 0).then_some((section, count))
        });
        let multiple = groups.clone().count() > 1;
        let mut groups = row![].extend(groups.map(|(section, count)| {
            let label = match section {
                DrawerSection::Attention => state.text.section_attention,
                DrawerSection::Saved => state.text.section_saved,
                DrawerSection::Other => state.text.section_other,
            };
            let label =
                text(format!("{label} · {}", crate::text::number(count))).size(size::CAPTION);
            if multiple {
                keyed(
                    Scope::Main,
                    button(label)
                        .padding([space::XS, space::S])
                        .style(if state.drawer_section == section {
                            style::picked_row
                        } else {
                            style::quiet_button
                        })
                        .on_press(Message::DrawerSection(section)),
                )
            } else {
                container(label).padding([space::XS, space::S]).into()
            }
        }));
        if state.drawer_section == DrawerSection::Attention && state.retry_count() > 0 {
            let label = (state.text.retry_files)(&crate::text::number(state.retry_count()));
            groups = groups.push(keyed(
                Scope::Main,
                button(text(label).size(size::CAPTION))
                    .padding([space::XS, space::S])
                    .style(style::action_button)
                    .on_press(Message::RetryAttention),
            ));
        }
        groups.spacing(space::XS).align_y(Center).wrap().into()
    } else if header_width + measure(state.text.clear, size::CAPTION) + 4.0 * space::S
        > state.main_size.width - 2.0 * space::M
    {
        column![header, clear].into()
    } else {
        header.push(Space::new().width(Fill)).push(clear).into()
    };

    let (total, done) = state.total();
    let group = state.drawer_rows(state.drawer_section);
    let in_all = (done >= 2
        && state.selected.is_none()
        && (group.is_none() || state.drawer_section == DrawerSection::Saved))
        .then(|| caption(state.text.in_all(total)));

    let jobs = state.queue.jobs();
    let len = group.map_or(jobs.len(), <[JobId]>::len);
    let attention = if group.is_none() {
        state.attention_rows()
    } else {
        Vec::new()
    };
    let all_expanded = group.is_some() && state.drawer_section == DrawerSection::Attention;
    let shown = state
        .drawer_scroll
        .rows(len, height, &attention, all_expanded);
    let above = row_top(shown.start, &attention, all_expanded);
    let below =
        row_top(len, &attention, all_expanded) - row_top(shown.end, &attention, all_expanded);
    let rows = shown
        .filter_map(|index| match group {
            Some(group) => state.queue.get(group[index]),
            None => jobs.get(index),
        })
        .map(|job| {
            let mut status = drawer_status(state, job);
            let instructions = status.notice.take().filter(|_| {
                state
                    .outcomes
                    .get(&job.id)
                    .is_some_and(Outcome::needs_attention)
            });
            let selected = state.selected == Some(job.id);
            let saved = match state.outcomes.get(&job.id) {
                Some(Outcome::Placed { path, .. }) => Some(path),
                _ => None,
            };
            let actions = if saved.is_some() { 60.0 } else { 28.0 };
            let name_width = state.main_size.width
                - 2.0 * space::M
                - 4.0 * space::S
                - space::M
                - style::SCROLL_BAR
                - actions
                - measure(&status.label, size::CAPTION);
            let label = container(
                text(drawer_name(&job.file_name(), name_width))
                    .size(size::BODY)
                    .wrapping(Wrapping::None),
            )
            .width(Fill);
            // Once selected, the full path is available above the list. Leave the other rows
            // and group controls uncovered while the pointer is still over the selected name.
            let label = if selected {
                label.into()
            } else {
                hint_owned(label, job.path.display().to_string())
            };
            let line = row![label, status_line(&status, size::CAPTION, Explain::Hover)]
                .spacing(space::M)
                .align_y(Center);
            let removable = state.can_remove(job);
            let remove = button(text("×").size(size::CAPTION))
                .padding([5.0, space::S])
                .style(style::quiet_button)
                .on_press_maybe(removable.then_some(Message::Remove(job.id)));
            let remove = if removable {
                row_button(
                    RowControl::Remove(job.id),
                    hint(remove, state.text.remove_from_list),
                )
            } else {
                remove.into()
            };
            let mut line = row![carry(
                row_button(
                    RowControl::File(job.id),
                    button(line)
                        .padding([space::XS, space::S])
                        .width(Fill)
                        .style(if selected {
                            style::picked_row
                        } else {
                            style::quiet_button
                        })
                        .on_press(Message::Select(job.id))
                ),
                carries(state, Scope::Main, job),
            ),];
            if let Some(path) = saved {
                line = line.push(folder_button(state, job.id, path));
            }
            let line = line.push(remove).align_y(Center).height(ROW_HEIGHT);
            let Some(instructions) = instructions else {
                return line.into();
            };
            column![
                line,
                container(
                    row![
                        text("!").size(size::BODY).style(style::notice),
                        text(instructions).size(size::CAPTION),
                    ]
                    .spacing(space::XS)
                )
                .padding([0.0, space::S]),
            ]
            .height(ROW_HEIGHT + ATTENTION_EXTRA)
            .into()
        });

    let mut content = column![header].spacing(space::XS).padding(space::S);
    if let Some(line) = in_all {
        content = content.push(
            container(line)
                .padding([0.0, space::S])
                .center_y(DRAWER_SUM),
        );
    }
    if !room.compact()
        && let Some(job) = state.selected.and_then(|id| state.queue.get(id))
    {
        let result = match state.outcomes.get(&job.id) {
            Some(Outcome::Placed { path, .. }) => Some(path),
            _ => None,
        };
        let path = result.unwrap_or(&job.path);
        let location = row![
            scrollable(
                text(path.display().to_string())
                    .size(size::CAPTION)
                    .wrapping(Wrapping::None),
            )
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new(),
            ))
            .width(Fill)
            .height(Fill),
        ]
        .align_y(Center)
        .height(32);
        content = content.push(location);
    }
    content = content.push(
        scrollable(
            column![Space::new().height(above)]
                .extend(rows)
                .push(Space::new().height(below)),
        )
        .id(DRAWER_LIST)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(style::SCROLL_BAR)
                .scroller_width(style::SCROLL_BAR)
                .spacing(space::XS),
        ))
        .style(style::scroll_bar)
        .height(Fill)
        .on_scroll(|viewport| {
            Message::DrawerScrolled(DrawerScroll {
                offset: viewport.absolute_offset().y,
                height: viewport.bounds().height,
            })
        }),
    );
    container(content)
        .height(height)
        .width(Fill)
        .style(style::drawer)
        .into()
}

fn icon_button(
    glyph: &'static str,
    label: &'static str,
    message: Message,
) -> Element<'static, Message> {
    keyed(Scope::Main, hint(icon(glyph, message), label))
}

fn folder_button(state: &Gracil, id: JobId, path: &std::path::Path) -> Element<'static, Message> {
    let action = Message::ShowInFolder(id);
    let label = state.text.show_in_folder;
    row_button(
        RowControl::Folder(id),
        hint_owned(
            icon("\u{e838}", action),
            format!("{label}\n{}", path.display()),
        ),
    )
}

fn drawer_name(name: &str, width: f32) -> String {
    for limit in [DRAWER_NAME_CHARS, 20, 14] {
        let shortened = shorten(name, limit);
        if measure(&shortened, size::BODY) <= width {
            return shortened;
        }
    }
    shorten(name, 8)
}

fn icon(glyph: &'static str, message: Message) -> Element<'static, Message> {
    button(
        text(glyph)
            .font(Font::with_name("Segoe Fluent Icons"))
            .size(size::BODY),
    )
    .padding([space::XS, space::S])
    .style(style::quiet_button)
    .on_press(message)
    .into()
}

/// `content`, saying a few words about itself on hover.
fn hint<'a>(content: impl Into<Element<'a, Message>>, words: &'static str) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(words).size(size::CAPTION))
            .padding(space::S)
            .max_width(TOOLTIP_WIDTH),
        tooltip::Position::Top,
    )
    .style(style::tooltip)
    .gap(space::XS)
    .into()
}

/// `content`, with words worked out as it is built, such as a file's whole path, on hover. A
/// path can be one long word, so it breaks anywhere rather than running out of the tip.
fn hint_owned<'a>(content: impl Into<Element<'a, Message>>, words: String) -> Element<'a, Message> {
    tooltip(
        content,
        container(
            text(words)
                .size(size::CAPTION)
                .wrapping(Wrapping::WordOrGlyph),
        )
        .padding(space::S)
        .max_width(TOOLTIP_WIDTH),
        tooltip::Position::Top,
    )
    .style(style::tooltip)
    // A long path shouldn't obscure a group tab as soon as a row slides under the pointer.
    .delay(Duration::from_millis(500))
    .gap(space::XS)
    .into()
}

/// Shortens `name` to `max` characters by cutting the middle, so the start and the extension
/// stay readable: `A very long holiday video from 2024.mp4` → `A very long holi…om 2024.mp4`.
fn shorten(name: &str, max: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max || max < 3 {
        return name.to_owned();
    }
    let keep = max - 1;
    let head = keep * 3 / 5;
    let tail = keep - head;
    let mut short: String = chars[..head].iter().collect();
    short.push('…');
    short.extend(&chars[chars.len() - tail..]);
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_rows_in_sight_are_built() {
        let top = DrawerScroll::default();
        assert_eq!(top.rows(0, 148.0, &[], false), 0..0);
        assert_eq!(top.rows(3, 148.0, &[], false), 0..3);
        // 148 pixels show five rows of 30, plus four beyond the bottom edge.
        assert_eq!(top.rows(15_031, 148.0, &[], false), 0..9);
        // A list that grew with the window since it last said its height.
        assert_eq!(top.rows(15_031, 300.0, &[], false), 0..14);
        let further = DrawerScroll {
            offset: 300.0 * ROW_HEIGHT + 10.0,
            height: 148.0,
        };
        assert_eq!(further.rows(15_031, 148.0, &[], false), 296..310);
        let end = DrawerScroll {
            offset: 15_026.0 * ROW_HEIGHT,
            height: 148.0,
        };
        assert_eq!(end.rows(15_031, 148.0, &[], false), 15_022..15_031);
    }

    #[test]
    fn scrolling_accounts_for_inline_instructions() {
        let attention = [5, 20];
        let scroll = DrawerScroll::default().showing(20, &attention, false);
        assert_eq!(scroll.offset, 19.0 * ROW_HEIGHT + ATTENTION_EXTRA);
        assert_eq!(scroll.rows(100, 108.0, &attention, false), 15..25);
    }

    #[test]
    fn a_large_attention_group_builds_only_a_few_expanded_rows() {
        let top = DrawerScroll::default();
        assert_eq!(top.rows(15_031, 148.0, &[], true), 0..6);
        let late = top.showing(15_000, &[], true);
        assert!(late.rows(15_031, 148.0, &[], true).contains(&15_000));
        assert_eq!(late.offset, 14_999.0 * (ROW_HEIGHT + ATTENTION_EXTRA));
    }

    #[test]
    fn the_large_focus_fits_the_window_as_it_opens() {
        // The window as it opens, less its edges, the line under the focus and Always.
        let focus = WINDOW.height - 2.0 * space::M - (FOOTER + space::M) - (ALWAYS + space::M);
        let room = Room::for_window(WINDOW.height, true, false, false, 0.0);
        assert_eq!(room.focus, focus);
        assert!(room.large());
        // And its ring is within a few pixels of the focus's very middle.
        let ring_middle = FOCUS_EDGE
            + room.lift()
            + ABOVE_RING
            + space::M
            + dial::SIZE / 2.0
            + (focus - 2.0 * FOCUS_EDGE - room.lift() - LARGE) / 2.0;
        assert!((ring_middle - focus / 2.0).abs() <= 6.0, "{ring_middle}");
    }

    #[test]
    fn a_short_window_leaves_room_for_rows_below_a_wrapped_results_header() {
        let room = Room::for_window(MIN_WINDOW.height, true, true, false, 1.0);
        let wrapped_header = 2.0 * DRAWER_HEADER + space::XS;
        let viewport = room.drawer - 2.0 * space::S - wrapped_header - space::XS;
        assert!(room.compact());
        assert!(viewport >= ROW_HEIGHT + 3.0 * space::S, "{viewport}");
        let with_two_notices = Room::for_window(MIN_WINDOW.height, true, true, true, 1.0);
        assert!(with_two_notices.drawer - 2.0 * space::S - wrapped_header >= ROW_HEIGHT);
    }

    #[test]
    fn short_names_are_untouched() {
        assert_eq!(shorten("Vacation.mp4", 40), "Vacation.mp4");
    }

    #[test]
    fn long_names_keep_start_and_extension() {
        let short = shorten("A very long holiday video from the summer of 2024.mp4", 24);
        assert_eq!(short.chars().count(), 24);
        assert!(short.starts_with("A very long"), "{short}");
        assert!(short.ends_with("2024.mp4"), "{short}");
        assert!(short.contains('…'));
    }

    #[test]
    fn shortening_respects_characters_not_bytes() {
        let short = shorten("🎂🎂🎂🎂🎂🎂🎂🎂🎂🎂🎂🎂.mp4", 10);
        assert_eq!(short.chars().count(), 10);
        assert!(short.ends_with(".mp4"));
    }
}
