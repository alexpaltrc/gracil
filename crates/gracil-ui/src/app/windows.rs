//! The main window, the mini-window and the tray icon: opening them, closing them and what the
//! icon shows.
//!
//! Both windows are made when they are needed and closed when they are not; everything they show
//! lives in [`Gracil`]. What asks Windows to move or show a window is called outside any update of
//! the app, since Windows answers at once by telling the window about it.

use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Modifiers, MouseButton, MouseUpEvent,
    Pixels, PlatformInput, Render, Size, TitlebarOptions, WeakEntity, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point, px, size,
};
use gracil_windows::TaskbarProgress;
use tracing::error;

use super::*;
use crate::ui::{MainWindow, MiniWindow, larger_by, mini_size, theme};

const POSITION_FILE: &str = "window.txt";

/// The main window's size, and the smallest it can be made with ordinary text.
const MAIN: Size<Pixels> = size(px(440.), px(480.));
const MAIN_AT_LEAST: Size<Pixels> = size(px(400.), px(420.));

/// How long the main window stays still before its position is kept.
const STILL_FOR: Duration = Duration::from_millis(350);

/// How long the mini-window stays after something else is clicked: a click on the tray icon takes
/// the focus before it says it was clicked, and that click closes the mini-window itself.
const BLURRED_FOR: Duration = Duration::from_millis(180);

/// How long the mini-window stays when it opened by itself, and how long it waits again while
/// files are held over it.
const PREVIEW_FOR: Duration = Duration::from_secs(8);
const PREVIEW_AGAIN: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Windows {
    main: Slot,
    mini: Slot,
    main_was_shown: bool,
    /// Where the main window was left, in physical pixels of the whole desktop.
    main_position: Option<(i32, i32)>,
    /// Counts the main window's moves, so only the last one keeps its position.
    moves: u64,
    /// Counts the times a window was asked for.
    openings: u64,
    /// Counts what happens to the mini-window, so only the last reason to close it does.
    mini_turn: u64,
    /// Files from File Explorer are held over the mini-window.
    mini_hovered: bool,
    /// What Windows was last told the main window is called.
    title: String,
    /// What the main window's button in the taskbar was last told to show.
    progress: TaskbarProgress,
}

#[derive(Default, Clone, Copy)]
enum Slot {
    #[default]
    Closed,
    /// Asked for, and not there yet: which opening it is, since one can be let go and another
    /// asked for before the first window is made.
    Opening(u64),
    Open {
        window: AnyWindowHandle,
        /// What Windows calls it.
        handle: u64,
    },
}

impl Slot {
    fn is_closed(self) -> bool {
        matches!(self, Self::Closed)
    }

    /// Whether the window `opening` asked for is still the one wanted here.
    fn awaits(self, opening: u64) -> bool {
        matches!(self, Self::Opening(wanted) if wanted == opening)
    }
}

impl Windows {
    /// The next window asked for: its number, and its place until it is there.
    fn opening(&mut self) -> (u64, Slot) {
        self.openings += 1;
        (self.openings, Slot::Opening(self.openings))
    }

    /// With the main window where it was left last time.
    pub(super) fn remembered() -> Self {
        let read = || {
            let saved = std::fs::read_to_string(crate::data::file(POSITION_FILE)?).ok()?;
            let (x, y) = saved.trim().split_once(' ')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        };
        Self {
            main_position: read(),
            ..Self::default()
        }
    }

    pub(super) fn main_is_open(&self) -> bool {
        !self.main.is_closed()
    }

    /// Whether the main window was open at any time since Gracil started.
    pub(super) fn main_was_shown(&self) -> bool {
        self.main_was_shown
    }
}

/// What Windows calls `window`.
fn handle_of(window: &gpui::Window) -> u64 {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get() as u64,
        _ => 0,
    }
}

/// Waits for a new window, drawn but still out of sight, and gives it Gracil's icon.
async fn opened<V: Render>(
    opening: gpui::Task<gpui::Result<WindowHandle<V>>>,
    cx: &mut AsyncApp,
) -> Option<(WindowHandle<V>, u64)> {
    let window = opening
        .await
        .inspect_err(|error| error!("could not open a window: {error:#}"))
        .ok()?;
    let handle = window
        .update(cx, |_, window, _| handle_of(window))
        .unwrap_or_default();
    if let Err(error) = gracil_windows::set_window_icon(handle) {
        warn!("could not set the window icon: {error}");
    }
    Some((window, handle))
}

/// `size`, or as much of it as the screen has room for.
fn on_screen(size: Size<Pixels>, cx: &App) -> Size<Pixels> {
    // The title bar and a little air.
    let around = gpui::size(px(16.), px(56.));
    cx.primary_display().map_or(size, |display| {
        size.min(&(display.visible_bounds().size - around))
    })
}

impl Gracil {
    /// The size of text changed in Windows: the main window makes room for it, and the
    /// mini-window has its new size the next time it opens.
    pub fn text_resized(&mut self, cx: &mut Context<Self>) {
        self.hide_mini(cx);
        if let Slot::Open { window, .. } = self.windows.main {
            cx.spawn(async move |_, cx| {
                let _ = window.update(cx, |_, window, cx| {
                    let least = on_screen(MAIN + larger_by(theme::text_scale(cx)), cx);
                    if !window.is_maximized() {
                        window.resize(window.viewport_size().max(&least));
                    }
                    window.refresh();
                });
            })
            .detach();
        }
    }

    /// Opens the main window, or brings it forward, in place of the mini-window.
    pub fn show_main(&mut self, cx: &mut Context<Self>) {
        self.hide_mini(cx);
        // Whatever went wrong is in plain view now.
        self.unseen_problem = None;
        match self.windows.main {
            Slot::Closed => self.open_main(cx),
            Slot::Opening(_) => {}
            Slot::Open { window, .. } => bring_forward(window, cx),
        }
    }

    fn open_main(&mut self, cx: &mut Context<Self>) {
        (_, self.windows.main) = self.windows.opening();
        self.windows.main_was_shown = true;
        let position = self.windows.main_position;
        let gracil = cx.entity();
        let larger = larger_by(theme::text_scale(cx));
        let size = on_screen(MAIN + larger, cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
            titlebar: Some(TitlebarOptions {
                title: Some(self.look().1.into()),
                ..TitlebarOptions::default()
            }),
            window_background: theme::backdrop(cx),
            window_min_size: Some(on_screen(MAIN_AT_LEAST + larger, cx)),
            show: false,
            inactive_frame_interval: None,
            ..WindowOptions::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            window.resize(size);
            cx.new(|cx| MainWindow::new(gracil, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let Some((window, handle)) = opened(opening, cx).await else {
                let _ = this.update(cx, |this, _| this.windows.main = Slot::Closed);
                return;
            };
            if let Err(error) = gracil_windows::place_main(handle, position) {
                warn!(%error, "could not put the main window where it was");
            }
            let _ = window.update(cx, |_, window, _| window.activate_window());
            let _ = this.update(cx, |this, cx| {
                this.windows.main = Slot::Open {
                    window: window.into(),
                    handle,
                };
                // Now that the window is in view, Gracil finds out what the computer can do, if
                // nothing asked for it sooner: until then, that work would only slow the
                // window's first moment (ADR 0066).
                this.act(cx, |this, cx| this.start_engine(cx));
            });
        })
        .detach();
    }

    /// The main window is asked to close. Says whether it does: without the tray icon there would
    /// be no way back, so closing exits instead.
    pub fn close_main(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tray.is_none() {
            self.act(cx, Self::ask_to_exit);
            return false;
        }
        // Closing only hides Gracil; the work goes on in the tray (spec §54.1).
        self.remember_main_position();
        self.main_closed(cx);
        true
    }

    /// The main window is no longer there.
    pub(crate) fn main_closed(&mut self, cx: &mut Context<Self>) {
        self.windows.main = Slot::Closed;
        self.act(cx, |this, cx| {
            this.confirming_exit = false;
            // With no window left to fold the list away, a clear under way ends now.
            this.list_folded(cx);
        });
    }

    /// Whether the main window is on screen, rather than closed or minimized.
    pub(super) fn main_in_view(&self, cx: &mut Context<Self>) -> bool {
        match self.windows.main {
            Slot::Closed => false,
            Slot::Opening(_) => true,
            Slot::Open { window, .. } => window
                .update(cx, |_, window, _| window.is_visible())
                .unwrap_or(true),
        }
    }

    /// The main window, once it is there if it is on its way.
    pub(super) async fn main_once_open(
        this: &WeakEntity<Self>,
        cx: &mut AsyncApp,
    ) -> Option<AnyWindowHandle> {
        loop {
            match this.read_with(cx, |this, _| this.windows.main).ok()? {
                Slot::Open { window, .. } => return Some(window),
                Slot::Closed => return None,
                Slot::Opening(_) => {
                    cx.background_executor()
                        .timer(Duration::from_millis(20))
                        .await;
                }
            }
        }
    }

    /// Tells the main window its name when that changed, which the taskbar shows even while the
    /// window is minimized and draws nothing.
    pub(super) fn sync_title(&mut self, cx: &mut Context<Self>) {
        let Slot::Open { window, .. } = self.windows.main else {
            self.windows.title.clear();
            return;
        };
        let title = self.title();
        if self.windows.title != title {
            self.windows.title.clone_from(&title);
            // Later, since it may be the window itself that brought the change.
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, _| window.set_window_title(&title));
            });
        }
    }

    /// Shows how far along the work is on the main window's button in the taskbar, when that
    /// changed (ADR 0103).
    pub(super) fn sync_taskbar(&mut self, cx: &mut Context<Self>) {
        let Slot::Open { handle, .. } = self.windows.main else {
            self.windows.progress = TaskbarProgress::None;
            return;
        };
        let progress = self.taskbar_progress();
        if self.windows.progress != progress {
            self.windows.progress = progress;
            // Outside any update, since Windows may answer the window at once.
            cx.spawn(async move |_, _| {
                if let Err(error) = gracil_windows::show_on_taskbar(handle, progress) {
                    warn!(%error, "could not show the progress in the taskbar");
                }
            })
            .detach();
        }
    }

    pub fn taskbar_progress(&self) -> TaskbarProgress {
        let share = |done: f32| (done * 100.0).floor() as u8;
        match self.share_done() {
            Some(done) if self.paused => TaskbarProgress::Paused(share(done)),
            Some(done) => TaskbarProgress::Working(share(done)),
            None => TaskbarProgress::None,
        }
    }

    /// The main window moved: its position is kept once it stays still.
    pub fn main_moved(&mut self, cx: &mut Context<Self>) {
        self.windows.moves += 1;
        let moves = self.windows.moves;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STILL_FOR).await;
            let _ = this.update(cx, |this, _| {
                if this.windows.moves == moves {
                    this.remember_main_position();
                }
            });
        })
        .detach();
    }

    /// Keeps the main window's position, unless it is minimized or fills the screen.
    pub(super) fn remember_main_position(&mut self) {
        let Slot::Open { handle, .. } = self.windows.main else {
            return;
        };
        let Ok(Some((x, y))) = gracil_windows::main_position(handle) else {
            return;
        };
        if self.windows.main_position == Some((x, y)) {
            return;
        }
        self.windows.main_position = Some((x, y));
        if let Some(path) = crate::data::file(POSITION_FILE)
            && let Err(error) = crate::data::write_whole(&path, &format!("{x} {y}\n"))
        {
            warn!(%error, "could not remember the main window position");
        }
    }

    pub(super) fn toggle_mini(&mut self, cx: &mut Context<Self>) {
        if self.mini_is_open() {
            self.close_mini(cx);
        } else {
            self.open_mini(false, cx);
        }
    }

    /// Opens the mini-window next to the tray icon (spec §55), on whatever went wrong. When it
    /// opens by itself it never takes the focus, and leaves after a while.
    pub(super) fn open_mini(&mut self, by_itself: bool, cx: &mut Context<Self>) {
        self.problem_in_mini = self.unseen_problem;
        if !self.windows.mini.is_closed() {
            return;
        }
        let opening;
        (opening, self.windows.mini) = self.windows.opening();
        self.windows.mini_hovered = false;
        // The edge Windows keeps around a window of this kind is not part of the picture.
        let edge = size(px(2.), px(1.));
        let bounds = Bounds::new(
            point(px(0.), px(0.)),
            mini_size(theme::text_scale(cx)) + edge,
        );
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::PopUp,
            titlebar: None,
            focus: false,
            show: false,
            is_resizable: false,
            is_minimizable: false,
            inactive_frame_interval: None,
            ..WindowOptions::default()
        };
        let gracil = cx.entity();
        let made = cx.open_window(options, |window, cx| {
            window.set_window_title(gracil_windows::NAME);
            cx.new(|cx| MiniWindow::new(gracil, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let Some((window, handle)) = opened(made, cx).await else {
                let _ = this.update(cx, |this, _| {
                    if this.windows.mini.awaits(opening) {
                        this.windows.mini = Slot::Closed;
                    }
                });
                return;
            };
            // The window may have been let go while it was being made, and another asked for since.
            let tray = this
                .update(cx, |this, _| {
                    let wanted = this.windows.mini.awaits(opening);
                    if wanted {
                        this.windows.mini = Slot::Open {
                            window: window.into(),
                            handle,
                        };
                    }
                    wanted.then_some(this.tray)
                })
                .ok()
                .flatten();
            let Some(tray) = tray else {
                let _ = window.update(cx, |_, window, _| window.remove_window());
                return;
            };
            if let Err(error) = gracil_windows::place_near_tray(handle, tray.as_ref()) {
                warn!(%error, "could not place the mini-window");
            }
            if by_itself {
                gracil_windows::show_quietly(handle);
                let _ = this.update(cx, |this, cx| this.preview_mini(PREVIEW_FOR, cx));
            } else {
                let _ = window.update(cx, |_, window, _| window.activate_window());
            }
        })
        .detach();
    }

    /// Closes the mini-window after a while, unless files are held over it or it was clicked.
    fn preview_mini(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.windows.mini_turn += 1;
        let turn = self.windows.mini_turn;
        Self::after(wait, cx, move |this, cx| {
            if this.windows.mini_turn != turn {
                return;
            }
            if this.windows.mini_hovered {
                this.preview_mini(PREVIEW_AGAIN, cx);
            } else {
                this.hide_mini(cx);
            }
        });
    }

    /// The mini-window took the focus, so it stays, or lost it, so it closes.
    pub fn mini_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        self.windows.mini_turn += 1;
        if focused || !self.mini_is_open() {
            return;
        }
        let turn = self.windows.mini_turn;
        Self::after(BLURRED_FOR, cx, move |this, cx| {
            if this.windows.mini_turn == turn {
                this.hide_mini(cx);
            }
        });
    }

    pub fn mini_hovered(&mut self, hovered: bool) {
        self.windows.mini_hovered = hovered;
    }

    /// Closes the mini-window at the person's request, and lets go of the warning it showed.
    pub fn close_mini(&mut self, cx: &mut Context<Self>) {
        if self.mini_is_open() && self.unseen_problem == self.problem_in_mini {
            self.unseen_problem = None;
        }
        self.hide_mini(cx);
    }

    /// Closes the mini-window without clearing the tray's warning.
    fn hide_mini(&mut self, cx: &mut Context<Self>) {
        self.problem_in_mini = None;
        self.windows.mini_turn += 1;
        if let Slot::Open { window, .. } = std::mem::take(&mut self.windows.mini) {
            // Later, since it may be the mini-window itself that asks.
            cx.spawn(async move |_, cx| {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            })
            .detach();
        }
    }

    pub fn mini_is_open(&self) -> bool {
        !self.windows.mini.is_closed()
    }

    /// Files let go over a window join the list, unless they are the ones carried out of it.
    pub fn drop_files(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        if !self.carrying {
            self.look_through(paths.to_vec(), None, self.settings.always, cx);
        }
    }

    /// Whether results are being carried out of a window right now: with one pointer, any files
    /// held over a window meanwhile are those.
    pub fn is_carrying(&self) -> bool {
        self.carrying
    }

    /// Carries a result out of the window it was pressed in, or every result put in place with
    /// no file given, while the button stays held (ADR 0083). Windows leads the carrying, and
    /// whatever it is let go on gets a copy; let go back on the window, it is left alone.
    pub fn carry(&mut self, from: AnyWindowHandle, which: Option<JobId>, cx: &mut Context<Self>) {
        let handle =
            [self.windows.main, self.windows.mini]
                .into_iter()
                .find_map(|slot| match slot {
                    Slot::Open { window, handle } if window == from => Some(handle),
                    _ => None,
                });
        let Some(handle) = handle else { return };
        let placed = |id: JobId| match self.outcomes.get(&id) {
            Some(Outcome::Placed { path, .. }) => Some(path.clone()),
            _ => None,
        };
        let paths: Vec<PathBuf> = match which {
            Some(id) => placed(id).into_iter().collect(),
            None => self
                .queue
                .jobs()
                .iter()
                .filter_map(|job| placed(job.id))
                .collect(),
        };
        if paths.is_empty() || self.carrying {
            return;
        }
        // Known as Gracil's own before they set out, in case they come straight back.
        self.carrying = true;
        let (done, ended) = futures::channel::oneshot::channel();
        let started = gracil_windows::carry_out(handle, paths, move |carried| {
            let _ = done.send(carried);
        });
        if let Err(error) = started {
            warn!(%error, "could not carry results out of the window");
            self.carrying = false;
            return;
        }
        cx.spawn(async move |this, cx| {
            let carried = ended.await;
            let _ = this.update(cx, |this, cx| {
                this.act(cx, |this, _| {
                    this.carrying = false;
                    match carried {
                        Ok(Ok(gracil_windows::Carried::Away)) if !this.settings.shared_result => {
                            this.settings.shared_result = true;
                            this.save_settings();
                        }
                        Ok(Err(error)) => {
                            warn!(%error, "could not carry results out of the window");
                        }
                        _ => {}
                    }
                });
            });
            // Windows kept the moment the button was let go for itself; the window hears of it
            // now, or what was pressed would stay pressed.
            let let_go = PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: point(px(-1.), px(-1.)),
                modifiers: Modifiers::default(),
                click_count: 1,
            });
            let _ = from.update(cx, |_, window, cx| window.dispatch_event(let_go, cx));
        })
        .detach();
    }
}

fn bring_forward(window: AnyWindowHandle, cx: &Context<Gracil>) {
    cx.spawn(async move |_, cx| {
        let _ = window.update(cx, |_, window, _| window.activate_window());
    })
    .detach();
}

impl Gracil {
    /// Tells the tray icon what to show, when that changed (spec §54).
    pub(super) fn sync_tray(&mut self) {
        let Some(tray) = &self.tray else {
            return;
        };
        let look = self.look();
        if self.tray_shown.as_ref() != Some(&look) {
            tray.show(look.0, &look.1);
            self.tray_shown = Some(look);
        }
    }

    /// How much is done while something is being worked on, `0.0..=1.0`. Like the line around the
    /// picture: of the whole list when there is more than one file (ADR 0034, item 13).
    fn share_done(&self) -> Option<f32> {
        self.working().map(|job| {
            self.list_progress()
                .map_or(job.fraction.unwrap_or(0.0), |list| list.fraction)
                .clamp(0.0, 1.0) as f32
        })
    }

    /// How the work goes, as the tray's picture and the words beside it.
    pub(super) fn look(&self) -> (TrayState, String) {
        let done = self.share_done();
        let state = match done {
            Some(_) if self.paused => TrayState::Paused,
            // Steps of 1/40 are plenty for a ring 16 pixels wide.
            Some(done) => TrayState::Processing((done * 40.0).floor() / 40.0),
            None if !self.mini_is_open() && self.unseen_problem.is_some() => TrayState::Error,
            None => TrayState::Idle,
        };
        // The tip shows whole percentages, so it follows the work more finely than the picture.
        // It is also what screen readers read, so every quiet state has words of its own
        // (ADR 0066).
        let working = self.working();
        let getting_ready = working.is_some_and(|job| job.state == JobState::Preparing);
        let downloading = working.is_some_and(|job| self.downloading.contains(&job.id));
        let low_battery = self.breath.battery != pace::Battery::Fine
            && self.left() > 0
            && working.is_none_or(|job| self.waiting_for_battery(job.state));
        let text = self.text;
        let tip = match (state, done) {
            (TrayState::Error | TrayState::Paused, _) => text.tray_tip(state),
            _ if low_battery => text.tray_low_battery.to_owned(),
            // Nothing has moved yet: it says so, as the window does, rather than "0%".
            (TrayState::Processing(_), Some(done)) if downloading && done <= 0.0 => {
                text.tray_downloading.to_owned()
            }
            (TrayState::Processing(_), Some(done)) if getting_ready && done <= 0.0 => {
                text.tray_getting_ready.to_owned()
            }
            // With about how long is left, once that is known well enough (ADR 0069).
            (TrayState::Processing(_), Some(done)) => text.tray_compressing(done, self.time_left()),
            _ if self.waiting_count() > 0 => text.tray_waiting(self.waiting_count()),
            // Files are on the list, and what the computer can do isn't known yet.
            _ if self.left() > 0 && matches!(self.engine, EngineState::Starting) => {
                text.tray_getting_ready.to_owned()
            }
            _ => match (self.finished(), self.interrupted()) {
                (Some(finished), interrupted) => text.tray_done(&finished, interrupted),
                (None, true) => text.tray_done(&Finished::default(), true),
                (None, false) => text.tray_tip(state),
            },
        };
        // Gracil Dev says so, in its window's title and beside its tray icon, since it runs next
        // to the Gracil in daily use (ADR 0082).
        let tip = if gracil_windows::DEV {
            tip.replacen("Gracil", gracil_windows::NAME, 1)
        } else {
            tip
        };
        (state, tip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_let_go_never_takes_the_place_of_the_next() {
        let mut windows = Windows::default();
        let first;
        (first, windows.mini) = windows.opening();
        assert!(windows.mini.awaits(first));
        windows.mini = Slot::Closed;
        assert!(!windows.mini.awaits(first));
        let second;
        (second, windows.mini) = windows.opening();
        assert!(!windows.mini.awaits(first), "the first window comes late");
        assert!(windows.mini.awaits(second));
    }
}
