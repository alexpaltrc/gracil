//! Application state and how it reacts to the user, the window and background work.
//!
//! This file holds the state, the messages and where each message goes. The rest of Gracil's
//! behavior is in one file per subject, each adding to `Gracil` on its own:
//!
//! - `list`: files coming onto the list, the choice for each finished one, files leaving it.
//! - `scheduler`: which files are got ready and compressed when, and their progress.
//! - `summary`: what the window and the tray show about the list.
//! - `windows`: the main window, the mini-window and the tray icon.
//! - `look`: light, dark, the accent and the contrast themes.
//! - `keys`: the few keys Gracil answers.
//! - `leaving`: asking before leaving, keeping unfinished files, tidying up.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gracil_core::capabilities::VideoEncoder;
use gracil_core::compress::Engine;
use gracil_core::encode::JobControl;
use gracil_core::job::{JobEvent, JobState};
use gracil_core::media::Kind;
use gracil_core::plan;
use gracil_core::queue::{Job, JobId, Queue};
use gracil_windows::{Tray, TrayEvent, TrayMenu, TrayState};
use iced::theme::{Mode, Palette};
use iced::window::settings::PlatformSpecific;
use iced::window::settings::platform::CornerPreference;
use iced::{Event, Size, Subscription, Task, Theme, event, keyboard, system, window};
use tracing::{info, warn};

use crate::estimate::{self, Estimate, TimeLeft};
use crate::focus::{self, Scope};
use crate::hints;
use crate::logging;
use crate::motion;
use crate::outside::{self, Outside};
use crate::pace::{self, Breath};
use crate::place;
use crate::request::Request;
use crate::settings::Settings;
use crate::style;
use crate::text::{Language, Text};
use crate::unfinished::{self, Unfinished};
use crate::view::DrawerScroll;
use crate::work::{self, Choice, Failure, Outcome, Report, Sizes};

mod keys;
mod leaving;
mod list;
mod look;
mod scheduler;
mod summary;
mod windows;

use keys::{Key, key_for};
use leaving::Kept;
use list::{choose_files, choose_folders};
use look::{chosen_mode, windows_accent, windows_contrast};
pub use summary::DrawerSection;
pub use summary::Finished;
use summary::{DrawerResults, Outcomes, Summary, Tally, Weights};
use windows::{dismiss, give_icon};

pub struct Gracil {
    pub queue: Queue,
    pub outcomes: Outcomes,
    pub engine: EngineState,
    /// The window files are being dragged over, if any.
    pub hovering: Option<window::Id>,
    pub editing_default: bool,
    pub drawer_open: bool,
    pub drawer_progress: f32,
    drawer_frame: Option<Instant>,
    pub drawer_section: DrawerSection,
    drawer_results: DrawerResults,
    /// How far down the list is scrolled and how tall its visible part is, so only the rows in
    /// sight are built (spec §77.3).
    pub drawer_scroll: DrawerScroll,
    /// What the last Clear took off the list, while Undo can still put it back.
    pub cleared: Option<Vec<list::Taken>>,
    pub cleared_for_new_batch: bool,
    /// How many times Clear was pressed, so only the last one's Undo goes away on time.
    clears: u64,
    /// The video the user picked in the drawer to look at, if any.
    pub selected: Option<JobId>,
    pub folder_problem: Option<JobId>,
    /// The last video put in place, so the window stays on it once nothing else needs a choice.
    last_placed: Option<JobId>,
    /// The interface's words, in the Windows display language.
    pub text: &'static Text,
    theme: Theme,
    /// The Windows theme being followed; unknown until Windows first answers.
    mode: Option<Mode>,
    /// The user's accent color in Windows, followed as it changes.
    accent: style::Accent,
    /// The colors of Windows' contrast theme while one is on: then they are all Gracil draws with.
    contrast: Option<style::Contrast>,
    /// A change of colors in progress: where it started, where it goes and when.
    shift: Option<(Palette, Palette, Instant)>,
    /// Files with work in flight, getting ready or compressing, and how to pause or stop each.
    running: HashMap<JobId, JobControl>,
    /// Files got ready and waiting their turn to compress (ADR 0040).
    prepared: HashMap<JobId, work::Prepared>,
    /// When the last video started compressing: the memory free beside it is read only once it
    /// has taken what it needs (ADR 0067).
    video_started: Option<Instant>,
    /// The memory free is to be read again soon, for a video waiting to get ready (ADR 0067).
    room_asked: bool,
    /// Pause holds every file being worked on, and nothing new starts until Resume.
    pub paused: bool,
    /// Whether the computer runs warm, and whether Gracil is resting a moment (ADR 0045).
    breath: Breath,
    /// Every file being worked on is frozen: paused, or resting a moment while the computer is
    /// warm.
    held: bool,
    /// The main window, while it is open.
    main: Option<window::Id>,
    /// How large the main window is inside, in logical pixels, so its view can lay itself out to
    /// fit (ADR 0076).
    pub main_size: Size,
    main_position: Option<(i32, i32)>,
    main_moved: Option<Instant>,
    pub text_scale: f32,
    /// Whether the main window was ever shown. A Gracil started only for background work leaves
    /// on its own once that work is done (spec §53).
    window_shown: bool,
    /// Whether any request has arrived yet; until then there is nothing to be done or finished.
    requested: bool,
    /// Whether Gracil was started with Windows. It then stays in the tray for the whole session
    /// instead of leaving when background work is done (ADR 0024).
    resident: bool,
    /// Automatic choices captured when files were added. An absent choice means ask.
    intents: HashMap<JobId, Choice>,
    /// How many lots of files and folders are still being looked through (ADR 0037): dropped,
    /// chosen, from File Explorer or left unfinished.
    pub gathering: usize,
    /// The latest intake found nothing. Its number keeps an older timer from clearing it.
    pub no_files_found: Option<u64>,
    /// Files dropped on the window that are still arriving, one at a time.
    dropped: Vec<PathBuf>,
    dropped_choice: Option<Choice>,
    /// Results carried out of a window and let go back on it, which it hears of as dropped files
    /// to leave alone (ADR 0083).
    carried: Vec<PathBuf>,
    /// The main window's handle, once Windows has made it.
    main_handle: Option<u64>,
    /// How many times Stop was pressed. Files found by a look started before the last press go
    /// straight to the files offered to carry on with (ADR 0044).
    stops: u64,
    /// Looks through folders still going on from before the last Stop.
    abandoned: usize,
    /// Leaving was asked for; Gracil leaves as soon as nothing is half done.
    exiting: bool,
    /// The icon next to the clock, unless Windows refused it.
    tray: Option<Tray>,
    /// What the tray icon was last told to show, so it is only told about changes.
    tray_shown: Option<(TrayState, String)>,
    /// Exit was chosen while work was in progress; the window asks before stopping it (§54.1).
    pub confirming_exit: bool,
    /// Something went wrong while no window was open, with the file it happened to; the tray icon
    /// says so until a window opens.
    unseen_problem: Option<JobId>,
    /// The file that went wrong unseen, which the mini-window shows first while it is open.
    problem_in_mini: Option<JobId>,
    /// The mini-window next to the tray icon (spec §55), once made; it is kept, hidden, while
    /// closed.
    mini: Option<window::Id>,
    /// Its handle, once Windows has made it.
    mini_handle: Option<u64>,
    /// Whether the mini-window is open.
    mini_shown: bool,
    mini_blurred: Option<Instant>,
    /// When the current automatic preview was requested, until the user focuses it.
    mini_preview: Option<Instant>,
    /// Windows just shown but still out of sight, until they have drawn themselves, so they never
    /// appear blank (white) first: their handle and how many frames they have started.
    revealing: HashMap<window::Id, (u64, u8)>,
    settings: Settings,
    /// Counts over the whole list, as of the last change.
    summary: Summary,
    /// What each file adds to the counts, so a change counts only the files it touched.
    tally: Tally,
    /// How much each file on the list weighs, for the time left (ADR 0069).
    weights: Weights,
    /// The time left in this round of work, followed as it goes on (ADR 0069).
    estimate: Estimate,
    /// Where this round of work started, kept until everything in it is done.
    round_from: Option<JobId>,
    /// The files left unfinished the last time Gracil closed, offered until they are taken up or
    /// let go (ADR 0042).
    pub offered: Vec<Unfinished>,
    /// What the list of unfinished files looked like when it was last kept, and when.
    kept: Option<(Kept, Instant)>,
    /// The unfinished files as they were when Exit stopped the work, kept as they were.
    leaving_with: Option<Vec<Unfinished>>,
    /// Whether finding out what the computer can do has started. It waits for the first window,
    /// or the first files, so starting Gracil shows its window sooner (ADR 0066).
    engine_asked: bool,
    /// Files kept only online that are being downloaded before they are got ready (ADR 0066).
    downloading: HashSet<JobId>,
    /// What each look still going on was asked to look through, by its number, with the choice
    /// it came with: kept for next time if Gracil closes before it is done (ADR 0066).
    looks: HashMap<u64, (Vec<PathBuf>, Option<Choice>)>,
    /// How many looks were started, to number the next one.
    looks_started: u64,
    /// Stop was pressed in this round of work: the files it set aside mean the list isn't all
    /// done, so the finished view has no check mark (ADR 0066).
    stopped_in_round: bool,
    /// The file that went wrong the finished view's "!" showed last, so pressing it again shows
    /// the next one.
    last_problem: Option<JobId>,
}

#[derive(Debug, Clone)]
pub enum EngineState {
    Starting,
    Ready(Arc<Engine>),
    /// No usable FFmpeg was found: the `ffmpeg` folder beside `gracil.exe` is missing or broken.
    /// Retried whenever the user adds videos.
    Unavailable,
}

#[derive(Debug, Clone)]
pub enum Message {
    EngineStarted(Option<Arc<Engine>>),
    FilesHovered(window::Id),
    FilesHoveredLeft(window::Id),
    FileDropped(PathBuf),
    /// Every file dropped together has arrived.
    DropLanded,
    /// A result was pressed and moved in a window: that file, or with no file every one put in
    /// place, is carried out of it (ADR 0083).
    Carry(Scope, Option<JobId>),
    ChooseFiles,
    ChooseFolders,
    FilesChosen(Option<Choice>, Vec<PathBuf>),
    Job(JobId, Report),
    /// Time to read the memory free again, for a video waiting to get ready beside the one
    /// compressing (ADR 0067).
    RoomAgain,
    Cancel,
    Pause,
    Resume,
    Choose(JobId, Choice),
    ChooseAll(Choice, Arc<std::collections::BTreeSet<JobId>>),
    /// The "Always" pill: replace, ask (`None`) or save a copy for every video that finishes.
    Always(Option<Choice>),
    Placed(JobId, Choice, Result<PathBuf, Failure>),
    /// Files found in what File Explorer sent, with the choice it came with, by a look started
    /// after that many presses of Stop, and the look's number.
    Found(u64, u64, Option<Choice>, work::Found),
    EmptyScanGone(u64),
    /// A file picked in the list is shown large; picking it again goes back to the work.
    Select(JobId),
    /// Back from a file picked in the list to what Gracil is working on.
    ShowCurrent,
    Remove(JobId),
    Clear,
    /// Puts back what Clear took off the list.
    Undo,
    /// Undo for that press of Clear is gone.
    UndoGone(u64),
    ToggleDefault,
    OpenPending,
    ToggleDrawer,
    NewBatch,
    DrawerFrame(Instant),
    DrawerSection(DrawerSection),
    RetryAttention,
    DrawerScrolled(DrawerScroll),
    RevealFocusedRow(focus::RevealRow),
    ThemeChanged(Mode),
    ThemeFrame(Instant),
    /// The main window exists, still hidden; it is given its icon and shown out of sight.
    MainReady(window::Id, u64),
    /// A window's icon is picked again for its new scale.
    WindowReady(u64),
    /// A window is about to draw a frame; counted while it is being revealed.
    Frame(window::Id),
    /// A new window drew its first frame a moment ago: it comes into view.
    Drawn(window::Id),
    /// A new window drew nothing for too long: it comes into view anyway.
    Reveal(window::Id),
    /// A window moved to a screen with another scale, so its icon is picked again.
    Rescaled(window::Id),
    /// A window has another size.
    Resized(window::Id, Size),
    MainMoved(window::Id),
    RememberMain(Instant),
    CloseRequested(window::Id),
    /// Exit stands, even though work stops.
    ConfirmExit,
    /// Exit is called off.
    KeepWorking,
    /// The mini-window's "Open Gracil".
    OpenMain,
    MainMinimizedForMini(window::Id, bool),
    CloseMini,
    MiniFocused(window::Id),
    MiniUnfocused(window::Id),
    DismissBlurredMini(Instant),
    DismissMiniPreview(Instant),
    /// Time to make the mini-window, hidden, so the first click on the tray icon shows it at once.
    MakeMini,
    /// The mini-window exists, still hidden, and can be put next to the tray icon.
    MiniReady(u64),
    /// The mini-window is on screen; it is put in place again in case the screen's scale
    /// changed its size.
    MiniShown(u64),
    /// Carry on with the files left unfinished last time (ADR 0042).
    ContinueUnfinished,
    /// Let the files left unfinished last time go.
    LetGoUnfinished,
    /// A key that means something to Gracil was pressed in one of its windows.
    Key(window::Id, Key),
    /// The finished view's count of files that couldn't be compressed: the first of them is
    /// shown, or, pressed again, the next one.
    ShowFiles,
    ShowInFolder(JobId),
    /// The same count in the mini-window: the big window opens on that file.
    OpenProblem,
    /// Time to find out what the computer can do, if nothing asked for it sooner (ADR 0066).
    StartEngine,
    /// The mini-window's "!": the big window opens on that file, with the reason in words.
    Explain(JobId),
    Outside(Outside),
}

impl Gracil {
    /// Starts without a window: the first request (from the command line) decides whether one
    /// is needed (spec §62).
    pub fn boot() -> (Self, Task<Message>) {
        let text = Text::get(Language::detect());
        let settings = Settings::load();
        place::settle(settings.place());
        let menu = TrayMenu {
            open: text.open_gracil.to_owned(),
            explorer_menu: text.explorer_menu.to_owned(),
            explorer_main_menu: text.explorer_main_menu.to_owned(),
            explorer_integration: text.explorer_integration.to_owned(),
            explorer_mini_window: text.explorer_mini_window.to_owned(),
            start_with_windows: text.start_with_windows.to_owned(),
            exit: text.exit.to_owned(),
        };
        let tray = Tray::start(menu, &text.tray_tip(TrayState::Idle), outside::from_tray)
            .inspect_err(|error| warn!(%error, "no tray icon; closing the window will exit"))
            .ok();
        if let Some(tray) = &tray {
            tray.check_explorer_mini_window(settings.explorer_mini_window);
            tray.check_explorer_menu(settings.explorer_menu);
            tray.check_explorer_main_menu(place::main_menu_is_ours());
            tray.check_start_with_windows(settings.start_with_windows);
        }
        // Read from Windows itself: Iced only learns the theme once a window exists, so its first
        // answer would come too late and the first window would fade from light (ADR 0015).
        let mode = chosen_mode().or_else(|| {
            gracil_windows::light_apps().map(|light| if light { Mode::Light } else { Mode::Dark })
        });
        let accent = windows_accent();
        let contrast = windows_contrast();
        style::set_contrast(contrast);
        motion::follow_windows();
        gracil_windows::set_icon_theme(mode != Some(Mode::Dark));
        let state = Self {
            queue: Queue::default(),
            outcomes: Outcomes::default(),
            tally: Tally::default(),
            weights: Weights::default(),
            estimate: Estimate::default(),
            engine: EngineState::Starting,
            hovering: None,
            editing_default: false,
            drawer_open: false,
            drawer_progress: 0.0,
            drawer_frame: None,
            drawer_section: DrawerSection::Attention,
            drawer_results: DrawerResults::default(),
            drawer_scroll: DrawerScroll::default(),
            cleared: None,
            cleared_for_new_batch: false,
            clears: 0,
            selected: None,
            folder_problem: None,
            last_placed: None,
            text,
            theme: style::theme(contrast.map_or_else(
                || style::palette(mode.unwrap_or(Mode::Light), accent),
                style::contrast_palette,
            )),
            mode,
            accent,
            contrast,
            shift: None,
            running: HashMap::new(),
            prepared: HashMap::new(),
            video_started: None,
            room_asked: false,
            paused: false,
            breath: Breath::default(),
            held: false,
            main: None,
            main_size: crate::view::WINDOW,
            main_position: windows::read_main_position(),
            main_moved: None,
            text_scale: gracil_windows::text_scale(),
            window_shown: false,
            requested: false,
            resident: false,
            intents: HashMap::new(),
            gathering: 0,
            no_files_found: None,
            dropped: Vec::new(),
            dropped_choice: None,
            carried: Vec::new(),
            main_handle: None,
            stops: 0,
            abandoned: 0,
            exiting: false,
            tray,
            tray_shown: None,
            confirming_exit: false,
            unseen_problem: None,
            problem_in_mini: None,
            mini: None,
            mini_handle: None,
            mini_shown: false,
            mini_blurred: None,
            mini_preview: None,
            revealing: HashMap::new(),
            settings,
            summary: Summary::default(),
            round_from: None,
            offered: unfinished::load(),
            kept: None,
            leaving_with: None,
            engine_asked: false,
            downloading: HashSet::new(),
            looks: HashMap::new(),
            looks_started: 0,
            stopped_in_round: false,
            last_problem: None,
        };
        // The engine starts once the first window is in view or the first files come, whichever
        // is first (ADR 0066); a Gracil resting in the tray starts it a while later regardless.
        let tasks = Task::batch([
            system::theme().map(Message::ThemeChanged),
            after(windows::MINI_MADE_AFTER, Message::MakeMini),
            after(ENGINE_WHEN_IDLE, Message::StartEngine),
        ]);
        (state, tasks)
    }

    /// Starts finding FFmpeg and what the computer can do, unless that has started already.
    pub(super) fn start_engine(&mut self) -> Task<Message> {
        if std::mem::replace(&mut self.engine_asked, true) {
            return Task::none();
        }
        work::start_engine().map(Message::EngineStarted)
    }

    /// The same words as the tray's tip, so the taskbar and Alt+Tab say how the work goes too.
    pub fn title(&self, _window: window::Id) -> String {
        self.look().1
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            event::listen_with(|event, status, window| match event {
                Event::Window(window::Event::FileHovered(_)) => Some(Message::FilesHovered(window)),
                Event::Window(window::Event::FilesHoveredLeft) => {
                    Some(Message::FilesHoveredLeft(window))
                }
                Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
                Event::Window(window::Event::CloseRequested) => {
                    Some(Message::CloseRequested(window))
                }
                Event::Window(window::Event::Unfocused) => Some(Message::MiniUnfocused(window)),
                Event::Window(window::Event::Focused) => Some(Message::MiniFocused(window)),
                Event::Window(window::Event::Rescaled(_)) => Some(Message::Rescaled(window)),
                Event::Window(window::Event::Resized(size)) => Some(Message::Resized(window, size)),
                Event::Window(window::Event::Moved(_)) => Some(Message::MainMoved(window)),
                // Only keys no widget took.
                Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                    if status == event::Status::Ignored =>
                {
                    key_for(&key, modifiers).map(|key| Message::Key(window, key))
                }
                _ => None,
            }),
            system::theme_changes().map(Message::ThemeChanged),
            outside::subscription().map(Message::Outside),
            if self.drawer_progress != f32::from(self.drawer_open) {
                window::frames().map(Message::DrawerFrame)
            } else {
                Subscription::none()
            },
            // Frames only while the theme is changing (spec §51).
            if self.shift.is_some() {
                window::frames().map(Message::ThemeFrame)
            } else {
                Subscription::none()
            },
            // Frames only while a new window waits out of sight.
            if self.revealing.is_empty() {
                Subscription::none()
            } else {
                event::listen_raw(|event, _status, window| match event {
                    Event::Window(window::Event::RedrawRequested(_)) => {
                        Some(Message::Frame(window))
                    }
                    _ => None,
                })
            },
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        // Progress, frames and scrolling change nothing the counts depend on, and they are by far
        // the most frequent messages.
        let recount = !matches!(
            message,
            Message::Job(_, Report::Progress(_) | Report::Downloading(_))
                | Message::ThemeFrame(_)
                | Message::Frame(_)
                | Message::DrawerScrolled(_)
                | Message::RevealFocusedRow(_)
                | Message::DrawerFrame(_)
                | Message::Resized(..)
                | Message::MainMoved(_)
                | Message::RememberMain(_)
        );
        let mut task = self.handle(message);
        if recount {
            self.summary = self.summarize();
            task = Task::batch([task, self.sync_drawer_results()]);
            self.round_from = self.summary.round_from;
            // New work after Stop is a new round: what Stop set aside no longer counts against it.
            if self.summary.left > 0 {
                self.stopped_in_round = false;
            }
        }
        // Only files still being got ready can be downloading.
        if !self.downloading.is_empty() {
            let running = &self.running;
            self.downloading.retain(|id| running.contains_key(id));
        }
        // Progress moves the time left too, so it follows every message.
        self.follow_time_left(Instant::now());
        self.keep_unfinished();
        // The work finished while Exit was being asked about: nothing is left to stop, so the
        // question goes away.
        if self.confirming_exit && self.nothing_to_lose() {
            self.confirming_exit = false;
        }
        if self.exiting && self.settled() {
            self.leave();
        }
        if self.background_work_done() {
            info!("background work done; leaving");
            self.leave();
        }
        self.sync_tray();
        task
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::EngineStarted(engine) => {
                self.engine = match engine {
                    Some(engine) => EngineState::Ready(engine),
                    None => EngineState::Unavailable,
                };
                self.schedule()
            }
            // A result carried back over its own window doesn't light it up to be added.
            Message::FilesHovered(window) => {
                if self.carried.is_empty() {
                    self.hovering = Some(window);
                }
                Task::none()
            }
            Message::FilesHoveredLeft(window) => {
                self.carried.clear();
                if self.hovering == Some(window) {
                    self.hovering = None;
                }
                Task::none()
            }
            // Windows hands over a drop one file at a time: they are gathered, and looked through
            // together once all have arrived.
            Message::FileDropped(path) => {
                self.hovering = None;
                if let Some(at) = self.carried.iter().position(|carried| *carried == path) {
                    self.carried.swap_remove(at);
                    return Task::none();
                }
                self.dropped.push(path);
                if self.dropped.len() == 1 {
                    self.dropped_choice = self.settings.always;
                    Task::done(Message::DropLanded)
                } else {
                    Task::none()
                }
            }
            Message::DropLanded => {
                let paths = std::mem::take(&mut self.dropped);
                self.look_through(paths, None, self.dropped_choice)
            }
            Message::Key(window, key) => self.on_key(window, key),
            Message::ShowFiles => {
                self.drawer_open = true;
                self.selected = None;
                if self.finished().is_some_and(|finished| finished.failed > 0) {
                    self.drawer_section = DrawerSection::Attention;
                }
                self.drawer_scroll = DrawerScroll::default();
                self.drawer_scroll.restore()
            }
            Message::ShowInFolder(id) => {
                self.folder_problem = None;
                if let Some(Outcome::Placed { path, .. }) = self.outcomes.get(&id)
                    && let Err(error) = gracil_windows::show_in_folder(path)
                {
                    warn!(%error, "could not select the result in File Explorer");
                    self.folder_problem = Some(id);
                }
                Task::none()
            }
            Message::OpenProblem => {
                let shown = self.show_problem();
                Task::batch([self.show_main(), shown])
            }
            Message::StartEngine => self.start_engine(),
            Message::ChooseFiles => {
                let choice = self.settings.always;
                Task::perform(choose_files(self.text), move |paths| {
                    Message::FilesChosen(choice, paths)
                })
            }
            Message::ChooseFolders => {
                let choice = self.settings.always;
                Task::perform(choose_folders(self.text), move |paths| {
                    Message::FilesChosen(choice, paths)
                })
            }
            Message::FilesChosen(choice, paths) => self.look_through(paths, None, choice),
            Message::Job(id, Report::Downloading(downloading)) => {
                if downloading && self.running.contains_key(&id) {
                    self.downloading.insert(id);
                } else {
                    self.downloading.remove(&id);
                }
                Task::none()
            }
            Message::Job(id, report) => self.on_report(id, report),
            Message::Cancel => {
                self.stop();
                self.stopped_in_round = true;
                Task::none()
            }
            Message::Pause => {
                self.pause(true);
                Task::none()
            }
            Message::Resume => {
                self.pause(false);
                self.schedule()
            }
            Message::Choose(id, choice) => self.choose(id, choice),
            Message::ToggleDefault => {
                self.editing_default = !self.editing_default;
                Task::none()
            }
            Message::Always(always) => {
                self.settings.always = always;
                self.save_settings();
                Task::none()
            }
            Message::ChooseAll(choice, ids) => {
                Task::batch(ids.iter().map(|&id| self.choose(id, choice)))
            }
            Message::Placed(id, choice, placed) => {
                self.placed(id, choice, placed);
                Task::none()
            }
            Message::Select(id) => {
                self.folder_problem = None;
                self.selected = (self.selected != Some(id)).then_some(id);
                Task::none()
            }
            Message::Found(stops, look, choice, found) => self.on_found(stops, look, choice, found),
            Message::EmptyScanGone(look) => {
                if self.no_files_found == Some(look) {
                    self.no_files_found = None;
                }
                Task::none()
            }
            Message::ShowCurrent => {
                self.selected = None;
                Task::none()
            }
            Message::Remove(id) => {
                if self.folder_problem == Some(id) {
                    self.folder_problem = None;
                }
                self.remove(id);
                Task::none()
            }
            Message::ContinueUnfinished => self.continue_unfinished(),
            Message::LetGoUnfinished => {
                self.offered.clear();
                Task::none()
            }
            Message::Clear => self.clear(false),
            Message::Undo => self.undo_clear(),
            Message::UndoGone(clears) => {
                if clears == self.clears {
                    self.let_go_cleared();
                }
                Task::none()
            }
            Message::ToggleDrawer => {
                if self.drawer_open {
                    // Closing the list puts away what was picked in it, too.
                    self.selected = None;
                    self.close_drawer();
                    Task::none()
                } else {
                    self.drawer_open = true;
                    // A list opened again is where it was left.
                    self.drawer_scroll.restore()
                }
            }
            Message::NewBatch if self.finished().is_some() => self.clear(true),
            Message::NewBatch => Task::none(),
            Message::DrawerSection(section) => {
                self.drawer_section = section;
                self.selected = None;
                self.folder_problem = None;
                self.drawer_scroll = DrawerScroll::default();
                self.drawer_scroll.restore()
            }
            Message::RetryAttention => self.retry_attention(),
            Message::DrawerFrame(now) => {
                let elapsed = motion::elapsed(self.drawer_frame, now);
                let target = f32::from(self.drawer_open);
                self.drawer_progress =
                    motion::approach(self.drawer_progress, target, elapsed, motion::QUICK);
                self.drawer_frame = (self.drawer_progress != target).then_some(now);
                Task::none()
            }
            Message::DrawerScrolled(scroll) => {
                self.drawer_scroll = scroll;
                Task::none()
            }
            Message::RevealFocusedRow(row) => {
                let id = row.control.job();
                if !self.drawer_open
                    || self.queue.get(id).is_none()
                    || self
                        .drawer_rows(self.drawer_section)
                        .is_some_and(|rows| rows.binary_search(&id).is_err())
                {
                    return Task::none();
                }
                self.drawer_scroll = DrawerScroll {
                    offset: row.offset,
                    height: row.height,
                };
                self.drawer_scroll
                    .restore()
                    .chain(focus::restore_row(row.control))
            }
            Message::ThemeChanged(mode) => {
                self.follow_theme(mode, Instant::now());
                Task::none()
            }
            Message::ThemeFrame(now) => {
                self.shift_theme(now);
                Task::none()
            }
            Message::Carry(scope, which) => {
                self.carry(scope, which);
                Task::none()
            }
            Message::MainReady(id, handle) => {
                self.main_handle = Some(handle);
                give_icon(handle);
                self.reveal(id, handle)
            }
            Message::WindowReady(handle) => {
                give_icon(handle);
                Task::none()
            }
            Message::Frame(id) => self.on_frame(id),
            Message::Drawn(id) => self.bring_into_view(id),
            Message::Reveal(id) => {
                if let Some((_, frames)) = self.revealing.get(&id) {
                    warn!(frames, "a new window took too long to draw; shown anyway");
                }
                self.bring_into_view(id)
            }
            Message::Resized(window, size) => {
                if self.main == Some(window) {
                    self.main_size = size;
                }
                Task::none()
            }
            Message::MainMoved(id) => {
                if self.main != Some(id) || self.revealing.contains_key(&id) {
                    return Task::none();
                }
                let moved = Instant::now();
                self.main_moved = Some(moved);
                after(Duration::from_millis(350), Message::RememberMain(moved))
            }
            Message::RememberMain(moved) => {
                if self.main_moved == Some(moved) {
                    self.remember_main_position();
                }
                Task::none()
            }
            Message::Rescaled(window) => {
                window::raw_id::<Message>(window).map(Message::WindowReady)
            }
            Message::CloseRequested(id) if self.mini == Some(id) => self.close_mini(),
            Message::CloseRequested(id) => {
                if self.tray.is_none() {
                    // Without the icon there would be no way back, so closing exits instead.
                    return self.ask_to_exit();
                }
                // Closing only hides Gracil; the work goes on in the tray (spec §54.1).
                if self.main == Some(id) {
                    self.remember_main_position();
                    self.main = None;
                    self.main_handle = None;
                    self.confirming_exit = false;
                }
                self.revealing.remove(&id);
                dismiss(id)
            }
            Message::ConfirmExit => {
                self.exit_now();
                Task::none()
            }
            Message::KeepWorking => {
                self.confirming_exit = false;
                Task::none()
            }
            Message::OpenPending => {
                self.drawer_open = true;
                self.folder_problem = None;
                self.selected = self.summary.first_waiting_for_choice;
                if let Some(index) = self.selected.and_then(|id| {
                    self.queue
                        .jobs()
                        .binary_search_by_key(&id, |job| job.id)
                        .ok()
                }) {
                    self.drawer_scroll =
                        self.drawer_scroll
                            .showing(index, &self.attention_rows(), false);
                }
                Task::batch([self.show_main(), self.drawer_scroll.restore()])
            }
            Message::OpenMain => self.show_main(),
            Message::MainMinimizedForMini(id, minimized) => {
                if minimized && self.main == Some(id) && self.settings.explorer_mini_window {
                    self.open_mini(true)
                } else {
                    Task::none()
                }
            }
            Message::Explain(id) => {
                self.selected = Some(id);
                self.show_main()
            }
            Message::CloseMini => self.close_mini(),
            Message::MiniFocused(id) => {
                if self.mini == Some(id) {
                    self.mini_blurred = None;
                    self.mini_preview = None;
                }
                Task::none()
            }
            Message::MiniUnfocused(id) => {
                if self.mini == Some(id) && self.mini_shown && !self.revealing.contains_key(&id) {
                    let blurred = Instant::now();
                    self.mini_blurred = Some(blurred);
                    // A tray click can take focus before its toggle arrives.
                    after(
                        Duration::from_millis(180),
                        Message::DismissBlurredMini(blurred),
                    )
                } else {
                    Task::none()
                }
            }
            Message::DismissBlurredMini(blurred) => {
                if self.mini_blurred == Some(blurred) {
                    self.hide_mini()
                } else {
                    Task::none()
                }
            }
            Message::DismissMiniPreview(preview) => {
                if self.mini_preview != Some(preview) {
                    return Task::none();
                }
                if self.hovering.is_some_and(|id| self.is_mini(id)) {
                    return after(Duration::from_secs(1), Message::DismissMiniPreview(preview));
                }
                self.hide_mini()
            }
            // Without the tray icon there is nothing to click. A Gracil resting in the tray with
            // no window makes it only once the pointer comes to the icon or files come (ADR 0066).
            Message::MakeMini if self.tray.is_some() && !self.resting_in_tray() => self.make_mini(),
            Message::MakeMini => Task::none(),
            Message::RoomAgain => {
                self.room_asked = false;
                self.schedule()
            }
            Message::Outside(Outside::Tray(TrayEvent::Pointed)) => self.make_mini(),
            Message::MiniReady(handle) => self.on_mini_ready(handle),
            Message::MiniShown(handle) => {
                if self.mini_shown && !self.mini.is_some_and(|id| self.revealing.contains_key(&id))
                {
                    self.place_mini(handle);
                }
                Task::none()
            }
            Message::Outside(Outside::Request(request)) => self.on_request(request),
            Message::Outside(Outside::Breath(breath)) => self.breathe(breath),
            Message::Outside(Outside::Tray(TrayEvent::Toggle)) => {
                if self.mini_shown {
                    self.close_mini()
                } else {
                    self.open_mini(false)
                }
            }
            Message::Outside(Outside::Tray(TrayEvent::Open)) => self.show_main(),
            Message::Outside(Outside::Tray(TrayEvent::ExplorerMenu)) => {
                self.toggle_explorer_menu();
                Task::none()
            }
            Message::Outside(Outside::Tray(TrayEvent::ExplorerMainMenu)) => {
                // Windows asks for permission; the menu shows the outcome once it is known.
                let on = !place::main_menu_is_ours();
                place::set_main_menu(on, |ours| outside::send(Outside::MainMenu(ours)));
                Task::none()
            }
            Message::Outside(Outside::MainMenu(ours)) => {
                if let Some(tray) = &self.tray {
                    tray.check_explorer_main_menu(ours);
                }
                Task::none()
            }
            Message::Outside(Outside::Tray(TrayEvent::ExplorerMiniWindow)) => {
                self.toggle_explorer_mini_window();
                Task::none()
            }
            Message::Outside(Outside::Tray(TrayEvent::StartWithWindows)) => {
                self.toggle_start_with_windows();
                Task::none()
            }
            Message::Outside(Outside::Tray(TrayEvent::Exit)) => self.ask_to_exit(),
            Message::Outside(Outside::Tray(TrayEvent::Colors)) => {
                self.follow_windows_look(Instant::now());
                Task::none()
            }
            // Windows shuts down or signs out: the list of unfinished files is kept and the work
            // stops, at once and without asking (ADR 0064). Never held up.
            Message::Outside(Outside::EndSession(done)) => {
                info!("Windows is shutting down");
                self.exit_now();
                let _ = done.send(());
                Task::none()
            }
            Message::Outside(Outside::Tray(TrayEvent::EndSession)) => Task::none(),
        }
    }

    /// Whether Gracil was started with Windows and has shown nothing yet: then nothing is made
    /// until it is needed, so a Gracil waiting in the tray all day costs as little as it can.
    pub(super) fn resting_in_tray(&self) -> bool {
        self.resident && !self.window_shown && !self.mini_shown && self.mini.is_none()
    }

    fn toggle_explorer_menu(&mut self) {
        self.settings.explorer_menu = !self.settings.explorer_menu;
        if let Some(tray) = &self.tray {
            tray.check_explorer_menu(self.settings.explorer_menu);
        }
        self.save_settings();
        place::settle(self.settings.place());
    }

    fn toggle_start_with_windows(&mut self) {
        self.settings.start_with_windows = !self.settings.start_with_windows;
        if let Some(tray) = &self.tray {
            tray.check_start_with_windows(self.settings.start_with_windows);
        }
        self.save_settings();
        place::settle(self.settings.place());
    }

    fn toggle_explorer_mini_window(&mut self) {
        self.settings.explorer_mini_window = !self.settings.explorer_mini_window;
        if let Some(tray) = &self.tray {
            tray.check_explorer_mini_window(self.settings.explorer_mini_window);
        }
        self.save_settings();
    }

    fn save_settings(&self) {
        if let Err(error) = self.settings.save() {
            warn!(%error, "could not save the settings");
        }
    }
}

/// How long after starting a Gracil that no window or file has asked for it finds out what the
/// computer can do anyway, so the first file later starts at once (ADR 0066).
const ENGINE_WHEN_IDLE: Duration = Duration::from_secs(60);

/// Delivers `message` after `delay`, waited out on a thread of its own so none of Iced's workers
/// is held up.
fn after(delay: Duration, message: Message) -> Task<Message> {
    let (done, waited) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        let _ = done.send(());
    });
    Task::perform(waited, move |_| message.clone())
}
