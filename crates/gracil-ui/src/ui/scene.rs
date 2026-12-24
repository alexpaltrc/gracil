//! What is on the stage and in which words, worked out from the app's state alone, so both
//! windows say the same and it can be tested without one.

use gracil_core::job::JobState;
use gracil_core::queue::{Job, JobId};

use crate::app::{EngineState, Gracil};
use crate::text::{self, Text};
use crate::work::{Choice, Outcome};

/// What the window is for right now. There is only ever one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// Nothing on the list: files can come.
    Empty,
    /// Files are being made lighter, or wait to be.
    Working,
    /// A result waits for a choice.
    Choosing,
    /// Everything is done.
    Finished,
    /// Leaving would stop the work, so it is asked about.
    Leaving,
}

/// The color of the line around the picture, and of the words that go with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Going,
    Held,
    Good,
    Amiss,
}

/// One quiet line under the words: something else that may need a hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// Clear took files off the list, and they can still come back.
    Cleared,
    NothingFound,
    /// Files went wrong.
    Attention(usize),
    /// Results wait for a choice while the work goes on.
    Pending(usize),
    /// There are more files than the one shown.
    Listed,
    /// Files were left unfinished last time.
    Unfinished(usize),
    /// Results can be dragged out of the window.
    Shareable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub moment: Moment,
    /// The file in the middle.
    pub centre: Option<JobId>,
    /// The next files, the nearest first.
    pub next: Vec<JobId>,
    /// The last files done, the latest first.
    pub done: Vec<JobId>,
    /// How far around the picture the line has gone, when it stands for something.
    pub line: Option<f32>,
    pub tone: Tone,
    /// How large the middle's picture is drawn, next to its original.
    pub weight: f32,
    /// The one thing to read: a number, or a few words.
    pub big: String,
    pub is_number: bool,
    /// The file it is about, or how the whole list goes: `3 of 8`.
    pub name: String,
    /// The new format the file takes, where it is said beside its name.
    pub becomes: Option<String>,
    /// The name is the list's, and opens it.
    pub lists: bool,
    /// The list is open under it.
    pub above_list: bool,
    pub note: String,
    pub notice: Option<Notice>,
}

/// How many files are asked for each pile: the three it shows, and one to take the place of
/// whichever still stands in the middle.
const PILE: usize = 4;
/// How light a picture ever looks: past this it would be too small to recognize.
const LIGHTEST: f32 = 0.5;
/// How much lighter a picture looks while its file is on its way, before its size is known.
const ON_THE_WAY: f32 = 0.14;

/// How large to draw a file made smaller by `share`: its area is what it weighs.
fn weight_after(share: f64) -> f32 {
    ((1.0 - share).max(0.0).sqrt() as f32).clamp(LIGHTEST, 0.94)
}

/// What tells one thing to say from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject {
    pub moment: Moment,
    pub is_number: bool,
    file: Option<JobId>,
    lists: bool,
    above_list: bool,
}

impl Scene {
    /// The main window's.
    pub fn of(gracil: &Gracil) -> Self {
        if gracil.confirming_exit {
            let text = gracil.text;
            return Self {
                moment: Moment::Leaving,
                tone: Tone::Held,
                big: text.exit_question.to_owned(),
                is_number: false,
                name: String::new(),
                note: gracil.exit_explanation(),
                lists: false,
                notice: None,
                ..Self::about(gracil, gracil.current())
            };
        }
        if gracil.emptying.is_some() {
            return Self::about(gracil, None);
        }
        let scene = Self::about(gracil, gracil.current());
        if gracil.list_open && !gracil.queue.is_empty() {
            scene.above_the_list(gracil)
        } else {
            scene
        }
    }

    /// Over the open list, whose rows speak for each file, only the whole is left to say.
    fn above_the_list(mut self, gracil: &Gracil) -> Self {
        self.above_list = true;
        let text = gracil.text;
        let files = text.files(gracil.queue.len());
        let (sizes, smaller) = gracil.total();
        let change = if smaller > 0 {
            text.change(sizes)
        } else {
            String::new()
        };
        match self.moment {
            Moment::Working if self.lists && self.is_number => Self {
                note: change,
                ..self
            },
            Moment::Choosing => Self {
                big: text.ready(gracil.waiting_count()),
                is_number: false,
                tone: Tone::Going,
                name: files,
                lists: true,
                note: change,
                ..self
            },
            _ if !self.lists => Self {
                name: files,
                lists: true,
                ..self
            },
            _ => self,
        }
    }

    /// The mini-window's: a file that went wrong unseen comes first.
    pub fn in_mini(gracil: &Gracil) -> Self {
        if gracil.mini_shows_problem()
            && let Some(job) = gracil.mini_job()
        {
            return Self::problem(gracil, job).naming_format(gracil);
        }
        Self::about(gracil, gracil.mini_job()).naming_format(gracil)
    }

    /// Where the ways to save leave no room for more, a change of format goes with the name.
    fn naming_format(mut self, gracil: &Gracil) -> Self {
        if self.moment == Moment::Choosing
            && let Some(format) = self.centre.and_then(|id| new_format(gracil, id))
        {
            self.becomes = Some(format!(" → {format}"));
        }
        self
    }

    fn about(gracil: &Gracil, job: Option<&Job>) -> Self {
        let text = gracil.text;
        let base = Self {
            moment: Moment::Empty,
            centre: job.map(|job| job.id),
            next: Vec::new(),
            done: Vec::new(),
            line: None,
            tone: Tone::Going,
            weight: 1.0,
            big: String::new(),
            is_number: false,
            name: job.map(Job::file_name).unwrap_or_default(),
            becomes: None,
            lists: false,
            above_list: false,
            note: String::new(),
            notice: notice(gracil),
        };
        let Some(job) = job else {
            return Self::empty(gracil, base);
        };
        if let Some(finished) = gracil.finished() {
            return Self::finished(gracil, job, &finished, base);
        }
        // The last of a list is still on its way until it is where it goes.
        let landing = gracil.queue.len() > 1 && gracil.is_landing(job.id);
        if gracil.left() > 0 || gracil.gathering > 0 || landing {
            return Self::working(gracil, job, base);
        }
        let outcome = gracil.outcomes.get(&job.id);
        let weight = outcome
            .and_then(Outcome::sizes)
            .map_or(1.0, |sizes| weight_after(sizes.smaller_by()));
        let base = Self {
            moment: Moment::Choosing,
            tone: Tone::Good,
            weight,
            line: Some(1.0),
            next: gracil.also_waiting(job.id, PILE),
            done: gracil.recent(PILE, Some(job.id)),
            // The rest of the list is one press away.
            notice: match base.notice {
                None | Some(Notice::Unfinished(_)) if gracil.queue.len() > 1 => {
                    Some(Notice::Listed)
                }
                notice => notice,
            },
            ..base
        };
        match outcome {
            Some(Outcome::Ready {
                sizes,
                placing,
                problem,
                ..
            }) => {
                let change = text.change(*sizes);
                let note = match problem {
                    Some(failure) => text.failure(*failure).to_owned(),
                    None if *placing => text.saving.to_owned(),
                    // A change of format is said before choosing.
                    None => match new_format(gracil, job.id) {
                        Some(format) => format!("{change} · {format}"),
                        None => change,
                    },
                };
                Self {
                    big: text.shrunk(sizes.smaller_by()),
                    is_number: true,
                    tone: if problem.is_some() {
                        Tone::Amiss
                    } else {
                        Tone::Good
                    },
                    note,
                    ..base
                }
            }
            _ => Self {
                big: text.interrupted.to_owned(),
                tone: Tone::Held,
                line: None,
                note: status(gracil, job).label,
                ..base
            },
        }
    }

    fn empty(gracil: &Gracil, base: Self) -> Self {
        let text = gracil.text;
        // Nothing added here could be compressed, so that comes before asking for files.
        if let Some(reason) = cannot_start(gracil) {
            return Self {
                big: text.cannot_start.to_owned(),
                note: reason.to_owned(),
                tone: Tone::Amiss,
                ..base
            };
        }
        let looking = gracil.gathering > 0;
        let big = if looking {
            text.looking
        } else if gracil.no_files_found.is_some() {
            text.no_files_found
        } else {
            text.drop_files_here
        };
        Self {
            big: big.to_owned(),
            note: match gracil.always() {
                Some(Choice::SaveCopy) => text.copies_beside_originals,
                Some(Choice::Replace) => text.replace_on_intake,
                None => text.ask_on_intake,
            }
            .to_owned(),
            // That is said above, and leaves room for what can be carried on with.
            notice: match base.notice {
                Some(Notice::NothingFound) => {
                    (!gracil.offered.is_empty()).then_some(Notice::Unfinished(gracil.offered.len()))
                }
                notice => notice,
            },
            ..base
        }
    }

    fn working(gracil: &Gracil, job: &Job, base: Self) -> Self {
        let text = gracil.text;
        let progress = gracil.list_progress();
        let own = if job.state.is_finished() {
            1.0
        } else {
            job.fraction.unwrap_or(0.0).clamp(0.0, 1.0) as f32
        };
        let share = progress.map_or(own, |list| list.fraction.clamp(0.0, 1.0) as f32);
        let status = status(gracil, job);
        let base = Self {
            moment: Moment::Working,
            weight: 1.0 - ON_THE_WAY * own,
            line: Some(share),
            next: gracil.upcoming(job.id, PILE),
            done: gracil.recent(PILE, Some(job.id)),
            ..base
        };
        let files = gracil.queue.len();
        let count = match progress {
            Some(list) => Some(text.counter(list.done, list.files)),
            None => (files > 1).then(|| text.counter(files - gracil.left(), files)),
        };
        // Nothing can start: the reason is what matters.
        if let Some(reason) = status.reason {
            return Self {
                big: status.label,
                lists: count.is_some(),
                name: count.unwrap_or_default(),
                note: reason.to_owned(),
                tone: Tone::Amiss,
                line: Some(0.0),
                ..base
            };
        }
        let held = gracil.paused || gracil.waiting_for_battery(job.state);
        let how = match gracil.time_left() {
            _ if gracil.gathering > 0 => text.looking_for_more.to_owned(),
            Some(time) if !held => text.time_left(time),
            // The number above is the only one: how far this file is, its picture says.
            _ if job.state == JobState::Compressing && !held => text.compressing.to_owned(),
            _ => status.label,
        };
        let base = Self {
            big: text::progress(f64::from(share)),
            is_number: true,
            tone: if held { Tone::Held } else { Tone::Going },
            ..base
        };
        // The number is the whole list's, and so is what stands right under it.
        match count {
            Some(count) => Self {
                note: base.name,
                name: if how == text.compressing {
                    count
                } else {
                    format!("{count} · {how}")
                },
                lists: true,
                ..base
            },
            None => Self { note: how, ..base },
        }
    }

    fn finished(gracil: &Gracil, job: &Job, finished: &crate::app::Finished, base: Self) -> Self {
        let text = gracil.text;
        let stopped = gracil.interrupted();
        let clean = finished.failed == 0 && !stopped;
        let (sizes, smaller) = gracil.total();
        let alone = gracil.queue.len() == 1;
        let headline = text.headline(finished, stopped);
        let base = Self {
            moment: Moment::Finished,
            done: gracil.recent(PILE, None),
            tone: if finished.failed > 0 {
                Tone::Amiss
            } else if clean && smaller > 0 {
                Tone::Good
            } else {
                Tone::Held
            },
            lists: !alone,
            ..base
        };
        // A lone file that went wrong or stayed the same says why.
        if alone && smaller == 0 {
            let status = status(gracil, job);
            return Self {
                big: status.label,
                note: match gracil.outcomes.get(&job.id) {
                    Some(Outcome::Failed(failure)) => text.failure(*failure).to_owned(),
                    _ => String::new(),
                },
                ..base
            };
        }
        if smaller == 0 {
            return Self {
                big: headline,
                name: text.summary(finished),
                lists: true,
                ..base
            };
        }
        // Whatever came last, the picture is of a file that was saved.
        let centre = base
            .centre
            .filter(|id| base.done.contains(id))
            .or(base.done.first().copied());
        let change = text.change(sizes);
        // Copies take room of their own; only replacing frees any.
        let whole = match text.space_freed(finished) {
            Some(freed) => format!("{change} · {freed}"),
            None => (text.copies_size)(&change),
        };
        // Those that need attention have a line of their own.
        let fine = crate::app::Finished {
            failed: 0,
            ..*finished
        };
        Self {
            big: text.shrunk(sizes.smaller_by()),
            is_number: true,
            name: if alone {
                gracil.saved_name(job.id).unwrap_or(base.name)
            } else {
                text.summary(&fine)
            },
            note: match (gracil.folder_problem, alone, stopped) {
                (Some(_), ..) => text.cannot_show_in_folder.to_owned(),
                (None, true, _) => format!("{change} · {}", status(gracil, job).label),
                (None, false, false) => whole,
                (None, false, true) if finished.failed > 0 => text.need_attention(finished.failed),
                (None, false, true) => headline,
            },
            centre,
            // As light as it was on its way, until the others join it.
            weight: if alone {
                weight_after(sizes.smaller_by())
            } else {
                1.0 - ON_THE_WAY
            },
            line: alone.then_some(1.0),
            ..base
        }
    }

    /// The mini-window on a file that went wrong.
    fn problem(gracil: &Gracil, job: &Job) -> Self {
        let status = status(gracil, job);
        Self {
            moment: match gracil.outcomes.get(&job.id) {
                Some(Outcome::Ready { .. }) => Moment::Choosing,
                _ => Moment::Finished,
            },
            centre: Some(job.id),
            next: Vec::new(),
            done: Vec::new(),
            line: Some(1.0),
            tone: Tone::Amiss,
            weight: 1.0,
            big: status.label,
            is_number: false,
            name: job.file_name(),
            becomes: None,
            lists: false,
            above_list: false,
            note: status.reason.unwrap_or_default().to_owned(),
            notice: None,
        }
    }

    /// What tells one thing to say from another: words fade in when it changes, and numbers that
    /// only move on don't.
    pub fn subject(&self) -> Subject {
        let subject = match self.moment {
            Moment::Working | Moment::Choosing => self.centre,
            _ => None,
        };
        Subject {
            moment: self.moment,
            file: subject,
            is_number: self.is_number,
            lists: self.lists,
            above_list: self.above_list,
        }
    }

    /// Whether an empty window has files left behind to carry on with.
    pub fn offers(&self) -> bool {
        self.moment == Moment::Empty && matches!(self.notice, Some(Notice::Unfinished(_)))
    }

    /// The one file that pulling the picture carries out, unless it is all of them.
    pub fn carries(&self) -> Option<JobId> {
        self.centre.filter(|_| self.done.len() < 2)
    }

    /// Everything in one sentence, for screen readers.
    pub fn sentence(&self) -> String {
        let name = self.name.clone() + self.becomes.as_deref().unwrap_or_default();
        [self.big.as_str(), &name, &self.note]
            .into_iter()
            .filter(|words| !words.is_empty())
            .collect::<Vec<_>>()
            .join(". ")
    }

    /// What is worth saying aloud when it changes: not each step of a number.
    pub fn news(&self) -> String {
        if self.moment == Moment::Working && self.is_number {
            if self.lists { &self.note } else { &self.name }.clone()
        } else {
            self.sentence()
        }
    }

    /// What the list is called.
    pub fn files_label(&self, gracil: &Gracil) -> String {
        gracil.text.files(gracil.queue.len())
    }
}

fn notice(gracil: &Gracil) -> Option<Notice> {
    let attention = gracil.attention_count();
    let pending = gracil.waiting_count();
    let working = gracil.left() > 0 || gracil.gathering > 0;
    if gracil.cleared.is_some() {
        Some(Notice::Cleared)
    } else if gracil.no_files_found.is_some() {
        Some(Notice::NothingFound)
    } else if gracil.interrupted() && !gracil.offered.is_empty() && pending == 0 {
        // Carrying on comes first; the words above say what needs attention.
        Some(Notice::Unfinished(gracil.offered.len()))
    } else if attention > 0 && gracil.queue.len() > 1 {
        Some(Notice::Attention(attention))
    } else if pending > usize::from(!working) {
        Some(Notice::Pending(pending))
    } else if !gracil.offered.is_empty() {
        Some(Notice::Unfinished(gracil.offered.len()))
    } else if gracil.finished().is_some_and(|done| done.compressed > 0) && gracil.show_drag_hint() {
        Some(Notice::Shareable)
    } else {
        None
    }
}

/// The format a result waiting for a choice would have, when it is not its original's.
pub fn new_format(gracil: &Gracil, id: JobId) -> Option<String> {
    let Some(Outcome::Ready { extension, .. }) = gracil.outcomes.get(&id) else {
        return None;
    };
    let job = gracil.queue.get(id)?;
    (job.path.extension() != Some(extension)).then(|| extension.to_string_lossy().to_uppercase())
}

/// Why nothing can be compressed, when part of Gracil is not where it should be.
fn cannot_start(gracil: &Gracil) -> Option<&'static str> {
    if crate::place::inside_zip() {
        Some(gracil.text.inside_zip)
    } else if matches!(gracil.engine, EngineState::Unavailable) {
        Some(gracil.text.ffmpeg_missing)
    } else {
        None
    }
}

/// A file's state in a few words, with why when something is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub label: String,
    pub reason: Option<&'static str>,
}

impl Status {
    fn plain(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            reason: None,
        }
    }
}

/// A file's state as the list says it.
pub fn status(gracil: &Gracil, job: &Job) -> Status {
    let text: &Text = gracil.text;
    match job.state {
        JobState::Pending | JobState::Preparing | JobState::Prepared | JobState::Compressing
            if gracil.paused =>
        {
            Status::plain(text.paused)
        }
        // A laptop's battery running low holds the work quietly, saying why (ADR 0063).
        JobState::Pending | JobState::Preparing | JobState::Prepared | JobState::Compressing
            if gracil.waiting_for_battery(job.state) =>
        {
            Status::plain(text.low_battery)
        }
        JobState::Pending | JobState::Prepared => match gracil.engine {
            EngineState::Starting if gracil.current().is_some_and(|now| now.id == job.id) => {
                Status::plain(text.getting_ready)
            }
            EngineState::Starting | EngineState::Ready(_) => Status::plain(text.waiting),
            EngineState::Unavailable => Status {
                label: text.cannot_start.into(),
                reason: cannot_start(gracil),
            },
        },
        // A file kept only online comes down first, at the connection's pace (ADR 0066).
        JobState::Preparing if gracil.is_downloading(job.id) => Status::plain(text.downloading),
        JobState::Preparing => Status::plain(text.getting_ready),
        JobState::Compressing => Status::plain(match job.fraction {
            Some(fraction) => text::progress(fraction),
            None => text.compressing.to_owned(),
        }),
        JobState::Paused => Status::plain(text.paused),
        JobState::Finalizing => Status::plain(text.saving),
        JobState::Completed | JobState::Failed | JobState::Cancelled => {
            match gracil.outcomes.get(&job.id) {
                Some(Outcome::Ready { placing: true, .. }) => Status::plain(text.saving),
                Some(Outcome::Ready { problem, .. }) => Status {
                    label: text.to_save.to_owned(),
                    reason: problem.map(|failure| text.failure(failure)),
                },
                Some(Outcome::Placed { choice, .. }) => Status::plain(match choice {
                    Choice::Replace => text.replaced,
                    Choice::SaveCopy => text.copy_saved,
                }),
                Some(Outcome::Failed(failure))
                    if gracil.outcomes.get(&job.id).is_some_and(Outcome::is_fault) =>
                {
                    Status {
                        label: text.not_compressed.into(),
                        reason: Some(text.failure(*failure)),
                    }
                }
                // Left as it was, in the same words either way (ADR 0055).
                Some(Outcome::Failed(_)) => Status::plain(text.already_compressed),
                _ => Status::plain(text.cancelled),
            }
        }
    }
}
