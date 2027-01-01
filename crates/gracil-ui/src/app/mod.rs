//! What Gracil knows and does. Both windows draw from it and tell it what the user asked for.
//!
//! This file holds the state and what happens after every change ([`Gracil::settle`]). The rest
//! is in one file per subject, each adding to `Gracil` on its own:
//!
//! - `list`: files coming onto the list, the choice for each finished one, files leaving it.
//! - `scheduler`: which files are got ready and compressed when, and their progress.
//! - `summary`: what the windows and the tray show about the list.
//! - `windows`: the main window, the mini-window and the tray icon.
//! - `leaving`: asking before leaving, keeping unfinished files, tidying up.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc::Receiver;
use gpui::{Context, Pixels, Point, Window};
use gracil_core::capabilities::VideoEncoder;
use gracil_core::compress::Engine;
use gracil_core::encode::JobControl;
use gracil_core::job::{JobEvent, JobState};
use gracil_core::media::Kind;
use gracil_core::plan;
use gracil_core::queue::{Job, JobId, Queue};
use gracil_windows::{Tray, TrayEvent, TrayMenu, TrayState};
use tracing::{info, warn};

use crate::estimate::{self, Estimate, TimeLeft};
use crate::hints;
use crate::logging;
use crate::outside::{self, Outside};
use crate::pace::{self, Breath};
use crate::place;
use crate::request::Request;
use crate::settings::Settings;
use crate::text::Text;
use crate::ui::theme;
use crate::unfinished::{self, Unfinished};
use crate::work::{self, Choice, Failure, Outcome, Report, Sizes};

mod commands;
mod leaving;
mod list;
mod scheduler;
mod summary;
mod windows;

use leaving::Kept;
pub use summary::Finished;
use summary::{Outcomes, Results, Summary, Tally, Weights};
use windows::Windows;

pub struct Gracil {
    pub queue: Queue,
    pub outcomes: Outcomes,
    pub engine: EngineState,
    /// The interface's words, in the Windows display language.
    pub text: &'static Text,
    /// The main window shows the whole list.
    pub list_open: bool,
    /// The whole list, these files, is to be cleared once it has folded away.
    pub emptying: Option<Vec<JobId>>,
    /// The file the list is to bring into view next.
    pub reveal: Option<JobId>,
    /// What the last Clear took off the list, while Undo can still put it back.
    pub cleared: Option<Vec<list::Taken>>,
    /// That Clear was for a new batch.
    pub cleared_for_new_batch: bool,
    /// How many times Clear was pressed, so only the last one's Undo goes away on time.
    clears: u64,
    /// The file whose result couldn't be shown in its folder.
    pub folder_problem: Option<JobId>,
    /// The last file put in place, so the window stays on it once nothing else needs a choice.
    last_chosen: Option<JobId>,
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
    windows: Windows,
    /// Whether any request has arrived yet; until then there is nothing to be done or finished.
    requested: bool,
    /// Whether Gracil was started with Windows. It then stays in the tray for the whole session
    /// instead of leaving when background work is done (ADR 0024).
    resident: bool,
    /// Automatic choices captured when files were added. An absent choice means ask.
    intents: HashMap<JobId, Choice>,
    /// Windows is asking which files or folders to add.
    picking: bool,
    /// How many lots of files and folders are still being looked through (ADR 0037): dropped,
    /// chosen, from File Explorer or left unfinished.
    pub gathering: usize,
    /// The latest intake found nothing. Its number keeps an older timer from clearing it.
    pub no_files_found: Option<u64>,
    /// Results being carried out of a window: let go back on one, they are left alone (ADR 0083).
    carrying: bool,
    /// Where a result was pressed, to be carried once the pointer pulls it away from there.
    pub pressed: Option<(Option<JobId>, Point<Pixels>)>,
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
    pub problem_in_mini: Option<JobId>,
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
    /// The files of a finished batch, in the order they are reviewed.
    results: Results,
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
    /// The first look of the latest intake, which can take several (one for each choice), and
    /// whether any of them found files.
    intake_from: u64,
    intake_found: bool,
    /// Stop was pressed in this round of work: the files it set aside mean the list isn't all
    /// done, so the finished view has no check mark (ADR 0066).
    stopped_in_round: bool,
    /// The last file that went wrong the list was opened on, so asking again shows the next one.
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

/// How long after starting a Gracil that no window or file has asked for it finds out what the
/// computer can do anyway, so the first file later starts at once (ADR 0066).
const ENGINE_WHEN_IDLE: Duration = Duration::from_secs(60);

impl Gracil {
    /// Takes `id` for being worked on, or for being done with, with no engine behind it.
    #[cfg(test)]
    pub fn runs_for_test(&mut self, id: JobId, runs: bool) {
        if runs {
            self.running.insert(id, JobControl::default());
        } else {
            self.running.remove(&id);
        }
    }

    /// Starts putting `id` where the choice made when it was added says, with nothing to put.
    #[cfg(test)]
    pub fn lands_for_test(&mut self, id: JobId, choice: Choice) {
        self.intents.insert(id, choice);
        if let Some(Outcome::Ready { placing, .. }) = self.outcomes.get_mut(&id) {
            *placing = true;
            self.last_chosen = Some(id);
        }
    }

    /// Starts without a window: the first request (from the command line) decides whether one
    /// is needed (spec §62).
    pub fn start(text: &'static Text, cx: &mut Context<Self>) -> Self {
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
            version: named_version(gracil_windows::NAME, gracil_core::VERSION),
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
        if let Some(mut news) = outside::news() {
            cx.spawn(async move |this, cx| {
                while let Some(news) = news.next().await {
                    let told = this.update(cx, |this, cx| {
                        this.act(cx, |this, cx| this.on_news(news, cx));
                    });
                    if told.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        // The engine starts once the first window is in view or the first files come, whichever
        // is first (ADR 0066); a Gracil resting in the tray starts it a while later regardless.
        Self::after(ENGINE_WHEN_IDLE, cx, Self::start_engine);
        Self {
            tray,
            offered: unfinished::load(),
            windows: Windows::remembered(),
            ..Self::new(text, settings)
        }
    }

    /// Gracil with an empty list and nothing around it.
    pub fn new(text: &'static Text, settings: Settings) -> Self {
        Self {
            queue: Queue::default(),
            outcomes: Outcomes::default(),
            engine: EngineState::Starting,
            text,
            list_open: false,
            emptying: None,
            reveal: None,
            cleared: None,
            cleared_for_new_batch: false,
            clears: 0,
            folder_problem: None,
            last_chosen: None,
            running: HashMap::new(),
            prepared: HashMap::new(),
            video_started: None,
            room_asked: false,
            paused: false,
            breath: Breath::default(),
            held: false,
            windows: Windows::default(),
            requested: false,
            resident: false,
            intents: HashMap::new(),
            picking: false,
            gathering: 0,
            no_files_found: None,
            carrying: false,
            pressed: None,
            stops: 0,
            abandoned: 0,
            exiting: false,
            tray: None,
            tray_shown: None,
            confirming_exit: false,
            unseen_problem: None,
            problem_in_mini: None,
            settings,
            summary: Summary::default(),
            tally: Tally::default(),
            weights: Weights::default(),
            estimate: Estimate::default(),
            round_from: None,
            results: Results::default(),
            offered: Vec::new(),
            kept: None,
            leaving_with: None,
            engine_asked: false,
            downloading: HashSet::new(),
            looks: HashMap::new(),
            looks_started: 0,
            intake_from: 0,
            intake_found: false,
            stopped_in_round: false,
            last_problem: None,
        }
    }

    /// Makes a change the user or the computer asked for, and everything that follows from it.
    pub fn act(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        change(self, cx);
        if self.queue.is_empty() {
            // The empty window has no list to show.
            self.list_open = false;
        }
        self.summary = self.summarize();
        self.round_from = self.summary.round_from;
        self.sync_results();
        // New work after Stop is a new round: what Stop set aside no longer counts against it.
        if self.summary.left > 0 {
            self.stopped_in_round = false;
        }
        self.settle(cx);
    }

    /// What follows any change, however small: the time left, the unfinished files kept, leaving
    /// when it is time to, the tray and the windows.
    fn settle(&mut self, cx: &mut Context<Self>) {
        // Only files still being got ready can be downloading.
        if !self.downloading.is_empty() {
            let running = &self.running;
            self.downloading.retain(|id| running.contains_key(id));
        }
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
        if self.background_work_done() && !outside::request_waiting() {
            info!("background work done; leaving");
            self.leave();
        }
        self.sync_tray();
        self.sync_title(cx);
        self.sync_taskbar(cx);
        cx.notify();
    }

    /// Hands each thing `news` brings to `then`, as it arrives.
    fn follow<T: 'static>(
        mut news: Receiver<T>,
        cx: &Context<Self>,
        mut then: impl FnMut(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            while let Some(news) = news.next().await {
                let told = this.update(cx, |this, cx| then(this, news, cx));
                if told.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Makes a change once `delay` has passed.
    fn after(
        delay: Duration,
        cx: &Context<Self>,
        change: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| this.act(cx, change));
        })
        .detach();
    }

    /// Starts finding FFmpeg and what the computer can do, unless that has started already.
    fn start_engine(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.engine_asked, true) {
            self.find_engine(cx);
        }
    }

    fn find_engine(&mut self, cx: &mut Context<Self>) {
        Self::follow(work::start_engine(), cx, |this, engine, cx| {
            this.act(cx, |this, cx| {
                this.engine = engine.map_or(EngineState::Unavailable, EngineState::Ready);
                this.schedule(cx);
            });
        });
    }

    fn on_news(&mut self, news: Outside, cx: &mut Context<Self>) {
        match news {
            // Asked for too late to be done now: kept for next time, on leaving.
            Outside::Request if self.exiting => {}
            Outside::Request => {
                if let Some(request) = outside::take_request() {
                    self.on_request(request, cx);
                }
            }
            Outside::Breath(breath) => {
                self.breath = breath;
                self.hold();
                self.schedule(cx);
            }
            Outside::MainMenu(ours) => {
                if let Some(tray) = &self.tray {
                    tray.check_explorer_main_menu(ours);
                }
            }
            // Windows shuts down or signs out: the list of unfinished files is kept and the work
            // stops, at once and without asking (ADR 0064). Never held up.
            Outside::EndSession(done) => {
                info!("Windows is shutting down");
                self.exit_now();
                let _ = done.send(());
            }
            Outside::Tray(event) => self.on_tray(event, cx),
        }
    }

    fn on_tray(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        match event {
            TrayEvent::Toggle => self.toggle_mini(cx),
            TrayEvent::Open => self.show_main(cx),
            TrayEvent::Exit => self.ask_to_exit(cx),
            TrayEvent::Colors => theme::follow_windows(cx),
            TrayEvent::ExplorerMainMenu => {
                // Windows asks for permission; the menu shows the outcome once it is known.
                let on = !place::main_menu_is_ours();
                place::set_main_menu(on, |ours| outside::send(Outside::MainMenu(ours)));
            }
            TrayEvent::ExplorerMenu => {
                self.settings.explorer_menu = !self.settings.explorer_menu;
                self.settle_in_windows();
            }
            TrayEvent::StartWithWindows => {
                self.settings.start_with_windows = !self.settings.start_with_windows;
                self.settle_in_windows();
            }
            TrayEvent::ExplorerMiniWindow => {
                self.settings.explorer_mini_window = !self.settings.explorer_mini_window;
                self.settle_in_windows();
            }
            // Handed over as `Outside::EndSession`.
            TrayEvent::EndSession => {}
        }
    }

    /// Keeps a setting changed in the tray's menu, checks it there and puts it into effect.
    fn settle_in_windows(&mut self) {
        if let Some(tray) = &self.tray {
            tray.check_explorer_menu(self.settings.explorer_menu);
            tray.check_start_with_windows(self.settings.start_with_windows);
            tray.check_explorer_mini_window(self.settings.explorer_mini_window);
        }
        self.save_settings();
        place::settle(self.settings.place());
    }

    /// What happens to every finished file without asking; `None` asks (ADR 0025).
    pub fn always(&self) -> Option<Choice> {
        self.settings.always
    }

    pub fn set_always(&mut self, always: Option<Choice>) {
        self.settings.always = always;
        self.save_settings();
    }

    fn save_settings(&self) {
        if let Err(error) = self.settings.save() {
            warn!(%error, "could not save the settings");
        }
    }
}

/// A Gracil's name and its version as people read it: 1.2 for 1.2.0 (ADR 0099).
fn named_version(name: &str, version: &str) -> String {
    let short = version
        .strip_suffix(".0")
        .filter(|short| short.contains('.'))
        .unwrap_or(version);
    format!("{name} {short}")
}

#[cfg(test)]
mod tests {
    use super::named_version;

    #[test]
    fn the_version_reads_as_in_the_changelog() {
        assert_eq!(named_version("Gracil", "1.2.0"), "Gracil 1.2");
        assert_eq!(named_version("Gracil", "1.2.1"), "Gracil 1.2.1");
        assert_eq!(named_version("Gracil", "2.0.0"), "Gracil 2.0");
        assert_eq!(
            named_version("Gracil Dev", "1.3.0-dev"),
            "Gracil Dev 1.3.0-dev"
        );
    }
}
