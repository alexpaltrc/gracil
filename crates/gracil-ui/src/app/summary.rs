//! What the window and the tray show about the list, worked out from it.

use std::collections::BTreeSet;

use super::*;

/// Lists up to this long have their counts checked against a full count after every change in
/// debug builds; longer ones would make those builds crawl.
const CHECKED_UP_TO: usize = 2048;

/// How the whole list went, once it is done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Finished {
    pub copies: Sizes,
    pub replacements: Sizes,
    pub compressed: usize,
    /// Files that were already about as small as they get.
    pub already: usize,
    /// Files that couldn't be compressed for another reason.
    pub failed: usize,
}

/// Whether a file of a finished batch is to be looked at first, second or last.
fn turn(outcome: Option<&Outcome>) -> usize {
    match outcome {
        Some(outcome) if outcome.needs_attention() => 0,
        Some(Outcome::Placed { .. }) => 1,
        _ => 2,
    }
}

/// A finished batch in the order it is reviewed: what needs attention, what was saved and what
/// stayed the same. Worked out once per batch or removal, not while the list moves.
#[derive(Default)]
pub(super) struct Results {
    /// How many files take each turn, to tell when they change.
    counts: Option<[usize; 3]>,
    order: Vec<JobId>,
    /// The files that failed and can be tried again from the same path.
    pub(super) retry: Vec<JobId>,
}

/// How far along the whole list is (see [`Gracil::list_progress`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListProgress {
    /// The round of work it belongs to, by its first file.
    pub round: JobId,
    /// Files in the round, and how many of them are done.
    pub files: usize,
    pub done: usize,
    /// Share of the whole round done, `0.0..=1.0`.
    pub fraction: f64,
}

/// Counts and picks over the whole list, worked out after each change rather than each time the
/// window is drawn: with thousands of files on the list, going through it again for every frame
/// and every bit of progress kept the window from keeping up. Kept up to date from the files that
/// changed alone (see [`Tally`], ADR 0065).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    /// Files not finished yet: waiting, getting ready or compressing.
    pub left: usize,
    /// Files that haven't started compressing yet, including those already got ready.
    pub waiting_to_compress: usize,
    /// Results waiting for a choice.
    pub waiting_for_choice: usize,
    /// Every file that came out smaller, added together, and how many there are.
    pub total: (Sizes, usize),
    /// How the whole list went, once it is done (see [`Gracil::finished`]).
    pub finished: Option<Finished>,
    /// The file shown as being worked on (see [`Gracil::working`]).
    pub(super) working: Option<JobId>,
    /// The first result waiting for a choice.
    pub(super) first_waiting_for_choice: Option<JobId>,
    /// The next file to compress.
    pub(super) next_to_compress: Option<JobId>,
    /// The last file finished.
    pub(super) last_finished: Option<JobId>,
    /// The first file of this round of work: the files done since Gracil last started working,
    /// and those still to do (ADR 0034, item 13).
    pub(super) round_from: Option<JobId>,
    /// Files in this round, and how many of them are done.
    pub(super) round: usize,
    pub(super) round_done: usize,
    /// Files being compressed, whose progress moves the line between whole files.
    pub(super) compressing: Vec<JobId>,
    /// Results not put in place yet, chosen for or not.
    pub(super) ready: usize,
    /// Files that can leave the list now (see [`Gracil::can_remove`]).
    pub(super) removable: usize,
    /// This round's work by kind, in bytes (ADR 0069).
    pub(super) work: [Weighed; 2],
}

/// The results of the files on the list, by file. Remembers which ones changed, so the
/// [`Summary`] is kept up to date from those alone.
#[derive(Debug, Default)]
pub struct Outcomes {
    map: HashMap<JobId, Outcome>,
    /// The files in the order they were done, with some that have left the list since. One that
    /// came back, or was compressed again, is here more than once.
    order: Vec<JobId>,
    touched: Vec<JobId>,
}

impl Outcomes {
    pub fn get(&self, id: &JobId) -> Option<&Outcome> {
        self.map.get(id)
    }

    pub fn values(&self) -> impl Iterator<Item = &Outcome> {
        self.map.values()
    }

    pub(super) fn get_mut(&mut self, id: &JobId) -> Option<&mut Outcome> {
        self.touched.push(*id);
        self.map.get_mut(id)
    }

    pub(crate) fn insert(&mut self, id: JobId, outcome: Outcome) {
        self.touched.push(id);
        if self.map.insert(id, outcome).is_none() {
            self.order.push(id);
        }
        if self.order.len() > 2 * self.map.len() + 1024 {
            self.order.retain(|id| self.map.contains_key(id));
        }
    }

    pub(super) fn remove(&mut self, id: &JobId) -> Option<Outcome> {
        self.touched.push(*id);
        self.map.remove(id)
    }

    fn take_touched(&mut self) -> Vec<JobId> {
        std::mem::take(&mut self.touched)
    }
}

/// How much each file on the list weighs, in bytes, for the time left (ADR 0069). Remembers which
/// ones changed, as [`Outcomes`] does.
#[derive(Debug, Default)]
pub struct Weights {
    map: HashMap<JobId, u64>,
    touched: Vec<JobId>,
}

impl Weights {
    fn get(&self, id: JobId) -> u64 {
        self.map.get(&id).copied().unwrap_or(0)
    }

    fn set(&mut self, id: JobId, bytes: u64) {
        if self.map.insert(id, bytes) != Some(bytes) {
            self.touched.push(id);
        }
    }

    fn take_touched(&mut self) -> Vec<JobId> {
        std::mem::take(&mut self.touched)
    }

    /// Lets go of files no longer on the list, once they are many: now and then rather than as
    /// each one leaves.
    fn tidy(&mut self, queue: &Queue) {
        if self.map.len() > 2 * queue.len() + 1024 {
            self.map.retain(|&id, _| queue.get(id).is_some());
        }
    }
}

/// One kind's work in the round, in bytes: all of it and what is finished.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Weighed {
    pub(super) total: u64,
    pub(super) done: u64,
}

/// Where a kind's counts are kept: videos, then images.
fn slot(kind: Kind) -> usize {
    match kind {
        Kind::Video => 0,
        Kind::Image => 1,
    }
}

/// What one file adds to the [`Summary`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Part {
    kind: Option<Kind>,
    /// Its size in bytes, as it was found (ADR 0069).
    bytes: u64,
    state: Option<JobState>,
    in_round: bool,
    /// A result waiting for a choice.
    choosing: bool,
    replaceable: bool,
    /// A result not put in place yet.
    ready: bool,
    removable: bool,
    /// Its sizes, when it came out smaller.
    smaller: Option<Sizes>,
    placed: Option<(Choice, Sizes)>,
    already: bool,
    failed: bool,
    attention: bool,
}

impl Part {
    fn of(job: &Job, outcome: Option<&Outcome>, bytes: u64, round_from: Option<JobId>) -> Self {
        Self {
            kind: Some(job.kind),
            bytes,
            state: Some(job.state),
            in_round: round_from.is_some_and(|from| job.id >= from),
            choosing: outcome.is_some_and(Outcome::is_waiting),
            replaceable: outcome.is_some_and(|outcome| outcome.can_choose(Choice::Replace)),
            ready: matches!(outcome, Some(Outcome::Ready { .. })),
            removable: can_remove(job, outcome),
            smaller: outcome.and_then(Outcome::sizes),
            placed: match outcome {
                Some(Outcome::Placed { choice, sizes, .. }) => Some((*choice, *sizes)),
                _ => None,
            },
            already: matches!(
                outcome,
                Some(Outcome::Failed(
                    Failure::AsSmallAsItGets | Failure::NotSmaller
                ))
            ),
            failed: matches!(
                outcome,
                Some(Outcome::Failed(failure))
                    if !matches!(failure, Failure::AsSmallAsItGets | Failure::NotSmaller)
            ),
            attention: outcome.is_some_and(Outcome::needs_attention),
        }
    }

    fn is(&self, test: fn(JobState) -> bool) -> bool {
        self.state.is_some_and(test)
    }
}

/// Counts that add up over the files.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Counts {
    left: usize,
    waiting: usize,
    choosing: usize,
    ready: usize,
    removable: usize,
    round: usize,
    round_done: usize,
    total: (Sizes, usize),
    finished: Finished,
    /// The round's work by kind (see [`slot`]).
    work: [Weighed; 2],
}

impl Counts {
    /// Adds `part`, or takes it off again.
    fn count(&mut self, part: &Part, add: bool) {
        let step = |count: &mut usize, yes: bool| {
            if yes {
                *count = if add { *count + 1 } else { *count - 1 };
            }
        };
        let sizes = |total: &mut Sizes, sizes: Option<Sizes>| {
            if let Some(sizes) = sizes {
                *total = if add { *total + sizes } else { *total - sizes };
            }
        };
        let finished = part.is(JobState::is_finished);
        step(&mut self.left, part.state.is_some() && !finished);
        step(&mut self.waiting, part.is(JobState::is_waiting));
        step(&mut self.choosing, part.choosing);
        step(&mut self.ready, part.ready);
        step(&mut self.removable, part.removable);
        step(&mut self.round, part.in_round);
        step(&mut self.round_done, part.in_round && finished);
        sizes(&mut self.total.0, part.smaller);
        step(&mut self.total.1, part.smaller.is_some());
        if let Some((choice, placed)) = part.placed {
            let total = match choice {
                Choice::SaveCopy => &mut self.finished.copies,
                Choice::Replace => &mut self.finished.replacements,
            };
            sizes(total, Some(placed));
        }
        step(&mut self.finished.compressed, part.placed.is_some());
        step(&mut self.finished.already, part.already);
        step(&mut self.finished.failed, part.failed);
        if let Some(kind) = part.kind.filter(|_| part.in_round) {
            let weigh = |bytes: &mut u64, yes: bool| {
                if yes {
                    *bytes = if add {
                        *bytes + part.bytes
                    } else {
                        *bytes - part.bytes
                    };
                }
            };
            let work = &mut self.work[slot(kind)];
            weigh(&mut work.total, true);
            weigh(&mut work.done, finished);
        }
    }
}

/// The [`Summary`]'s counts, kept up to date file by file (ADR 0065): after a change, only the
/// files that changed are counted again, however long the list.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Tally {
    parts: HashMap<JobId, Part>,
    counts: Counts,
    /// The files in each of these situations, in list order, for the first or last of them.
    compressing: BTreeSet<JobId>,
    video_compressing: BTreeSet<JobId>,
    active: BTreeSet<JobId>,
    choosing: Arc<BTreeSet<JobId>>,
    replaceable: Arc<BTreeSet<JobId>>,
    /// Being put where they were chosen to go.
    placing: BTreeSet<JobId>,
    finished: BTreeSet<JobId>,
    attention: BTreeSet<JobId>,
    /// The first file of the round the parts were counted for.
    round_from: Option<JobId>,
}

impl Tally {
    /// Counts the whole list again.
    fn of(
        queue: &Queue,
        outcomes: &Outcomes,
        weights: &Weights,
        round_from: Option<JobId>,
    ) -> Self {
        let mut tally = Self {
            round_from,
            ..Self::default()
        };
        for job in queue.jobs() {
            let part = Part::of(job, outcomes.get(&job.id), weights.get(job.id), round_from);
            tally.set(job.id, Some(part));
        }
        tally
    }

    /// Counts again the files in `ids`, as they are now.
    fn recount(
        &mut self,
        queue: &Queue,
        outcomes: &Outcomes,
        weights: &Weights,
        ids: impl IntoIterator<Item = JobId>,
    ) {
        let round_from = self.round_from;
        for id in ids {
            let part = queue
                .get(id)
                .map(|job| Part::of(job, outcomes.get(&id), weights.get(id), round_from));
            self.set(id, part);
        }
    }

    /// Puts `part` in place of what file `id` added before; `None` when it left the list.
    fn set(&mut self, id: JobId, part: Option<Part>) {
        let old = self.parts.get(&id).copied();
        for (ids, before, after) in [
            (
                &mut self.choosing,
                old.is_some_and(|p| p.choosing),
                part.is_some_and(|p| p.choosing),
            ),
            (
                &mut self.replaceable,
                old.is_some_and(|p| p.replaceable),
                part.is_some_and(|p| p.replaceable),
            ),
        ] {
            if before != after {
                let ids = Arc::make_mut(ids);
                if after {
                    ids.insert(id);
                } else {
                    ids.remove(&id);
                }
            }
        }
        if let Some(old) = self.parts.remove(&id) {
            if part == Some(old) {
                self.parts.insert(id, old);
                return;
            }
            self.counts.count(&old, false);
            for set in [
                &mut self.compressing,
                &mut self.video_compressing,
                &mut self.active,
                &mut self.placing,
                &mut self.finished,
                &mut self.attention,
            ] {
                set.remove(&id);
            }
        }
        let Some(part) = part else { return };
        self.counts.count(&part, true);
        let compressing = part.is(JobState::is_compressing);
        for (set, yes) in [
            (&mut self.compressing, compressing),
            (
                &mut self.video_compressing,
                compressing && part.kind == Some(Kind::Video),
            ),
            (&mut self.active, part.is(JobState::is_active)),
            (&mut self.placing, part.ready && !part.choosing),
            (&mut self.finished, part.is(JobState::is_finished)),
            (&mut self.attention, part.attention),
        ] {
            if yes {
                set.insert(id);
            }
        }
        self.parts.insert(id, part);
    }
}

/// Whether a file can leave the list now: it is not running and not being put in place.
fn can_remove(job: &Job, outcome: Option<&Outcome>) -> bool {
    job.state.is_removable() && !matches!(outcome, Some(Outcome::Ready { placing: true, .. }))
}

impl Gracil {
    /// Orders the files of a batch once it is finished, and again when some leave it.
    pub(super) fn sync_results(&mut self) {
        let Some(finished) = self.finished() else {
            self.results = Results::default();
            return;
        };
        let attention = self.tally.attention.len();
        let counts = [
            attention,
            finished.compressed,
            self.queue.len() - attention - finished.compressed,
        ];
        if self.results.counts == Some(counts) {
            return;
        }
        let jobs = self.queue.jobs();
        let mut order: Vec<JobId> = jobs.iter().map(|job| job.id).collect();
        // Files taking the same turn stay in the order they came.
        order.sort_by_key(|id| turn(self.outcomes.get(id)));
        let retry = jobs
            .iter()
            .map(|job| job.id)
            .filter(|id| self.outcomes.get(id).is_some_and(Outcome::can_retry))
            .collect();
        self.results = Results {
            counts: Some(counts),
            order,
            retry,
        };
    }

    /// The file on row `index` of the list: in the order they came while there is work to do,
    /// in the order to review them once there isn't.
    pub fn row(&self, index: usize) -> Option<&Job> {
        match self.results.counts {
            Some(_) => self.queue.get(*self.results.order.get(index)?),
            None => self.queue.jobs().get(index),
        }
    }

    /// What the files from row `index` on have in common, on the first of each kind, when a
    /// finished list has more than one.
    pub fn heading(&self, index: usize) -> Option<String> {
        let counts = self.results.counts?;
        let kinds = counts.iter().filter(|&&count| count > 0).count();
        let mut first = 0;
        for (turn, count) in counts.into_iter().enumerate() {
            if index == first && count > 0 && kinds > 1 {
                return Some(self.text.turn(turn, count));
            }
            first += count;
        }
        None
    }

    /// The row of the list file `id` is on.
    pub fn row_of(&self, id: JobId) -> Option<usize> {
        match self.results.counts {
            Some(_) => self.results.order.iter().position(|&other| other == id),
            None => self
                .queue
                .jobs()
                .binary_search_by_key(&id, |job| job.id)
                .ok(),
        }
    }

    pub fn retry_count(&self) -> usize {
        self.results.retry.len()
    }

    /// Files on the list that haven't started compressing yet, including those already got ready.
    pub fn waiting_to_compress(&self) -> usize {
        self.summary.waiting_to_compress
    }

    /// Files on the list not finished yet; it counts down to nothing as the work goes on.
    pub fn left(&self) -> usize {
        self.summary.left
    }

    /// Works out everything the window and the tray show about the list (see [`Summary`]),
    /// counting again only the files that changed since the last time (ADR 0065).
    pub(super) fn summarize(&mut self) -> Summary {
        let changed = self.queue.take_changed();
        let touched = self.outcomes.take_touched();
        let weighed = self.weights.take_touched();
        let whole = changed.is_none();
        let ids = changed.into_iter().flatten().chain(touched).chain(weighed);
        self.tally
            .recount(&self.queue, &self.outcomes, &self.weights, ids);
        // Files taken off the list now may still come back with Undo, with their weight.
        if self.cleared.is_none() {
            self.weights.tidy(&self.queue);
        }
        // A round starts when work begins with nothing left to do, so every file before the first
        // one not done belongs to an earlier round.
        let next_to_compress = self.queue.first_waiting();
        let first_unfinished = next_to_compress
            .into_iter()
            .chain(self.tally.active.first().copied())
            .min();
        let round_from = self.round_from.or(first_unfinished);
        if whole || round_from != self.tally.round_from {
            self.tally = Tally::of(&self.queue, &self.outcomes, &self.weights, round_from);
        } else if cfg!(debug_assertions) && self.queue.len() <= CHECKED_UP_TO {
            debug_assert_eq!(
                self.tally,
                Tally::of(&self.queue, &self.outcomes, &self.weights, round_from),
                "the summary drifted from the list"
            );
        }

        let tally = &self.tally;
        let counts = tally.counts;
        // The one shown stays until it is done, so what is seen is followed to its end.
        let shown = self
            .summary
            .working
            .filter(|id| tally.active.contains(id) && !tally.choosing.contains(id));
        let busy =
            !self.running.is_empty() || self.gathering > 0 || counts.left > 0 || counts.ready > 0;
        let finished = (!busy
            && counts.finished.compressed + counts.finished.already + counts.finished.failed > 0)
            .then_some(counts.finished);
        Summary {
            left: counts.left,
            waiting_to_compress: counts.waiting,
            waiting_for_choice: counts.choosing,
            total: counts.total,
            finished,
            working: shown.or_else(|| {
                [&tally.video_compressing, &tally.compressing, &tally.active]
                    .into_iter()
                    .find_map(|set| set.first().copied())
            }),
            first_waiting_for_choice: tally.choosing.first().copied(),
            next_to_compress,
            last_finished: tally.finished.last().copied(),
            // Everything done: the next file starts a fresh round.
            round_from: round_from.filter(|_| counts.left > 0),
            round: counts.round,
            round_done: counts.round_done,
            compressing: tally.compressing.iter().copied().collect(),
            ready: counts.ready,
            removable: counts.removable,
            work: counts.work,
        }
    }

    /// Remembers how much the files just found weigh, for the time left (ADR 0069).
    pub(super) fn weigh(&mut self, paths: &[PathBuf], bytes: &[u64]) {
        for (path, &bytes) in paths.iter().zip(bytes) {
            if let Some(id) = self.queue.find(path).map(|job| job.id) {
                self.weights.set(id, bytes);
            }
        }
    }

    /// Follows the time left in this round of work (ADR 0069), after every message: from the
    /// counts kept up to date and the few files being compressed, so it costs the same however
    /// long the list.
    pub(super) fn follow_time_left(&mut self, now: Instant) {
        let summary = &self.summary;
        let mut work = summary.work.map(|weighed| estimate::Work {
            total: weighed.total as f64,
            done: weighed.done as f64,
        });
        let mut compressing = [false; 2];
        // The files being compressed count partway.
        for &id in &summary.compressing {
            if let Some(job) = self.queue.get(id) {
                let fraction = job.fraction.unwrap_or(0.0).clamp(0.0, 1.0);
                compressing[slot(job.kind)] = true;
                work[slot(job.kind)].done += fraction * self.weights.get(id) as f64;
            }
        }
        let reading = estimate::Reading {
            round: summary.round_from,
            work,
            compressing,
            files_done: summary.round_done,
            working: self.is_working(),
            gathering: self.gathering > 0,
        };
        self.estimate.follow(now, &reading);
    }

    /// Whether work is going on, as the time left counts it: the short rests that go with working
    /// warm are part of it, or the time left would come and go with each one.
    fn is_working(&self) -> bool {
        let resting = self.breath.resting && !self.breath.short;
        !self.paused
            && !resting
            && self.breath.battery == pace::Battery::Fine
            && !self.running.is_empty()
    }

    /// About how long this round of work has left, when that is known well enough to show
    /// (ADR 0069).
    pub fn time_left(&self) -> Option<TimeLeft> {
        self.estimate.time_left()
    }

    /// How far along the whole list is, for the line around the picture and the tray, when this
    /// round of work has more than one file (ADR 0034, item 13): one equal part per file, and the
    /// files being compressed partway through theirs. Adding files makes the parts smaller, so the marble
    /// moves back a little. While folders are still being looked through, more files may come,
    /// so it counts one more file than it knows of and never fills before the real end.
    pub fn list_progress(&self) -> Option<ListProgress> {
        let summary = &self.summary;
        let round = summary.round_from.filter(|_| summary.round >= 2)?;
        let parts = summary.round + usize::from(self.gathering > 0);
        let partway: f64 = summary
            .compressing
            .iter()
            .filter_map(|&id| self.queue.get(id)?.fraction)
            .map(|fraction| fraction.clamp(0.0, 1.0))
            .sum();
        Some(ListProgress {
            round,
            files: summary.round,
            done: summary.round_done,
            fraction: ((summary.round_done as f64 + partway) / parts as f64).min(1.0),
        })
    }

    /// How many files are being worked on, so Exit would stop them.
    pub fn being_worked_on(&self) -> usize {
        self.running.len()
    }

    /// What Gracil is busy with, shown large: the file being
    /// worked on (see [`Self::working`]); otherwise a result waiting for a choice; otherwise the
    /// next one waiting; otherwise the one just chosen for; otherwise the last one done.
    pub fn current(&self) -> Option<&Job> {
        let summary = &self.summary;
        self.working()
            .or_else(|| self.job(summary.first_waiting_for_choice))
            .or_else(|| self.job(summary.next_to_compress))
            .or_else(|| {
                // One on a slower drive may still be landing after those chosen later.
                let placing = &self.tally.placing;
                let last = self.last_chosen.filter(|id| placing.contains(id));
                self.job(last.or(placing.last().copied()).or(self.last_chosen))
            })
            .or_else(|| self.job(summary.last_finished))
    }

    /// `id` is being put where the choice made when it was added says, so it is still on its way.
    pub fn is_landing(&self, id: JobId) -> bool {
        self.intents.contains_key(&id)
            && matches!(
                self.outcomes.get(&id),
                Some(Outcome::Ready { placing: true, .. })
            )
    }

    /// Of the files being worked on, the one shown, until it is done: the video being compressed, which takes
    /// longest; otherwise the first file being compressed; otherwise the first getting ready.
    pub fn working(&self) -> Option<&Job> {
        self.job(self.summary.working)
    }

    pub(super) fn job(&self, id: Option<JobId>) -> Option<&Job> {
        id.and_then(|id| self.queue.get(id))
    }

    /// Every file in the list that came out smaller, added together, and how many there are.
    pub fn total(&self) -> (Sizes, usize) {
        self.summary.total
    }

    /// The whole list is done, when it is (spec §77.3, ADR 0039): nothing is waiting, being worked
    /// on, waiting for a choice or still being looked for, and at least one file finished rather
    /// than being stopped.
    pub fn finished(&self) -> Option<Finished> {
        self.summary.finished
    }

    /// What the mini-window shows: the video being compressed, else the first result waiting for
    /// a choice, else what the big window shows.
    pub fn mini_job(&self) -> Option<&Job> {
        self.job(self.problem_in_mini)
            .or_else(|| self.working())
            .or_else(|| self.job(self.summary.first_waiting_for_choice))
            .or_else(|| self.current())
    }

    /// Whether the mini-window opened on a file that went wrong rather than on the work.
    pub fn mini_shows_problem(&self) -> bool {
        self.problem_in_mini.is_some()
    }

    pub fn pending_for(&self, choice: Choice) -> Arc<BTreeSet<JobId>> {
        Arc::clone(match choice {
            Choice::Replace => &self.tally.replaceable,
            Choice::SaveCopy => &self.tally.choosing,
        })
    }

    /// The next files to be worked on after `after`, up to `most`.
    pub fn upcoming(&self, after: JobId, most: usize) -> Vec<JobId> {
        let jobs = self.queue.jobs();
        let from = jobs.partition_point(|job| job.id <= after);
        jobs[from..]
            .iter()
            .filter(|job| !job.state.is_finished())
            .map(|job| job.id)
            .take(most)
            .collect()
    }

    /// The next results waiting for a choice after `after`, up to `most`.
    pub fn also_waiting(&self, after: JobId, most: usize) -> Vec<JobId> {
        let choosing = self.tally.choosing.iter().copied();
        choosing.filter(|&id| id != after).take(most).collect()
    }

    /// The last files done, the latest first, up to `most`: those that came out smaller, if any.
    pub fn recent(&self, most: usize, except: Option<JobId>) -> Vec<JobId> {
        let done = || {
            let done = self.outcomes.order.iter().rev().copied();
            let mut seen = HashSet::new();
            done.filter(move |&id| {
                Some(id) != except && self.outcomes.map.contains_key(&id) && seen.insert(id)
            })
        };
        let smaller: Vec<JobId> = done()
            .take(64)
            .filter(|id| self.outcomes.get(id).is_some_and(|it| it.sizes().is_some()))
            .take(most)
            .collect();
        if smaller.is_empty() {
            done().take(most).collect()
        } else {
            smaller
        }
    }

    pub fn show_drag_hint(&self) -> bool {
        !self.settings.shared_result
    }

    pub fn waiting_count(&self) -> usize {
        self.summary.waiting_for_choice
    }

    /// Whether the result of `id` is waiting for a choice.
    pub fn is_waiting(&self, id: JobId) -> bool {
        self.outcomes.get(&id).is_some_and(Outcome::is_waiting)
    }

    /// Whether a video can leave the list now: it is not running and not being put in place.
    pub fn can_remove(&self, job: &Job) -> bool {
        can_remove(job, self.outcomes.get(&job.id))
    }

    /// Whether any file can leave the list now, so Clear has something to do.
    pub fn any_removable(&self) -> bool {
        self.summary.removable > 0
    }

    /// Opens the list on a file that went wrong: the first one, or, pressed again, the one after
    /// the last shown, round to the first after the last (ADR 0066).
    pub fn show_problem(&mut self) {
        let problems = &self.tally.attention;
        let next = self
            .last_problem
            .and_then(|last| problems.range(last..).find(|&&id| id > last))
            .or(problems.first())
            .copied();
        self.last_problem = next;
        self.show_list(next);
    }

    /// Opens the list on the first result waiting for a choice.
    pub fn show_pending(&mut self) {
        self.show_list(self.summary.first_waiting_for_choice);
    }

    /// Opens the list, on a file if one is given, and otherwise on the one being worked on.
    pub fn show_list(&mut self, on: Option<JobId>) {
        self.folder_problem = None;
        self.list_open = true;
        self.emptying = None;
        self.reveal = on.or(self.summary.working);
    }

    /// Whether a file kept only online is being downloaded to be got ready (ADR 0066).
    pub fn is_downloading(&self, id: JobId) -> bool {
        self.downloading.contains(&id)
    }

    /// Files left unfinished from an earlier time don't count against a newer batch.
    pub fn interrupted(&self) -> bool {
        self.stopped_in_round && (!self.offered.is_empty() || self.abandoned > 0)
    }

    /// How many files need attention.
    pub fn attention_count(&self) -> usize {
        self.tally.attention.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts again only what changed, as [`Gracil::summarize`] does.
    fn follow(
        tally: &mut Tally,
        queue: &mut Queue,
        outcomes: &mut Outcomes,
        weights: &mut Weights,
    ) {
        let changed = queue.take_changed().unwrap_or_default();
        let ids = changed
            .into_iter()
            .chain(outcomes.take_touched())
            .chain(weights.take_touched());
        tally.recount(queue, outcomes, weights, ids);
    }

    fn sizes(original: u64, compressed: u64) -> Sizes {
        Sizes {
            original,
            compressed,
        }
    }

    #[test]
    fn the_short_rests_of_working_warm_count_as_work() {
        let mut gracil = Gracil::new(
            crate::text::Text::get(crate::text::Language::English),
            crate::settings::Settings::default(),
        );
        gracil.queue.add([PathBuf::from("a.mp4")]);
        let id = gracil.queue.jobs()[0].id;
        gracil.runs_for_test(id, true);
        let mut rest = |resting, short, paused| {
            gracil.breath.resting = resting;
            gracil.breath.short = short;
            gracil.paused = paused;
            gracil.hold();
            gracil.is_working()
        };
        assert!(rest(false, false, false));
        assert!(rest(true, true, false), "a short rest, warm");
        assert!(!rest(true, false, false), "asleep, or the battery very low");
        assert!(!rest(true, true, true), "paused");
    }

    #[test]
    fn a_batch_uses_only_the_eligible_files_shown_when_clicked() {
        let mut queue = Queue::default();
        queue.add(["first.jpg", "second.jpg"].map(PathBuf::from));
        let first = queue.jobs()[0].id;
        let second = queue.jobs()[1].id;
        let ready = Part {
            choosing: true,
            replaceable: true,
            ..Part::default()
        };
        let mut tally = Tally::default();
        tally.set(first, Some(ready));
        let clicked = Arc::clone(&tally.replaceable);
        tally.set(second, Some(ready));
        tally.set(
            first,
            Some(Part {
                replaceable: false,
                ..ready
            }),
        );
        assert_eq!(*clicked, BTreeSet::from([first]));
        assert_eq!(*tally.replaceable, BTreeSet::from([second]));
        assert_eq!(*tally.choosing, BTreeSet::from([first, second]));
    }

    #[test]
    fn counting_what_changed_matches_counting_everything() {
        let mut queue = Queue::default();
        let mut outcomes = Outcomes::default();
        queue.add((0..30).map(|i| {
            let extension = if i % 4 == 0 { "jpg" } else { "mp4" };
            PathBuf::from(format!(r"C:\V\{i}.{extension}"))
        }));
        let from = queue.jobs()[3].id;
        let mut weights = Weights::default();
        let mut tally = Tally::of(&queue, &outcomes, &weights, Some(from));
        queue.take_changed();
        let check = |tally: &mut Tally,
                     queue: &mut Queue,
                     outcomes: &mut Outcomes,
                     weights: &mut Weights| {
            follow(tally, queue, outcomes, weights);
            assert_eq!(*tally, Tally::of(queue, outcomes, weights, Some(from)));
        };
        // Weighed after they joined the list, as files found are.
        let ids: Vec<JobId> = queue.jobs().iter().map(|job| job.id).collect();
        for &id in &ids {
            weights.set(id, 1000);
        }
        check(&mut tally, &mut queue, &mut outcomes, &mut weights);
        // Files 3 to 29 are in the round: 20 videos and 7 images.
        assert_eq!(tally.counts.work[0].total, 20_000);
        assert_eq!(tally.counts.work[1].total, 7000);

        let mut done = Vec::new();
        for (round, kind) in [Kind::Video, Kind::Image, Kind::Video]
            .into_iter()
            .enumerate()
        {
            let id = queue.start_preparing(kind).unwrap().id;
            check(&mut tally, &mut queue, &mut outcomes, &mut weights);
            queue.apply(id, JobEvent::Ready).unwrap();
            queue.apply(id, JobEvent::BeginCompressing).unwrap();
            check(&mut tally, &mut queue, &mut outcomes, &mut weights);
            queue.apply(id, JobEvent::BeginFinalizing).unwrap();
            queue.apply(id, JobEvent::Complete).unwrap();
            let outcome = match round {
                0 => Outcome::Placed {
                    choice: Choice::Replace,
                    path: PathBuf::from(r"C:\V\done.mp4"),
                    sizes: sizes(100, 40),
                },
                1 => Outcome::Failed(Failure::NotSmaller),
                _ => Outcome::Failed(Failure::CouldNotCompress),
            };
            outcomes.insert(id, outcome);
            check(&mut tally, &mut queue, &mut outcomes, &mut weights);
            done.push(id);
        }
        // The first files of each kind are done, whichever round they are in.
        let done_in_round = |kind| {
            done.iter()
                .filter(|&&id| id >= from && queue.get(id).unwrap().kind == kind)
                .count() as u64
                * 1000
        };
        assert_eq!(tally.counts.work[0].done, done_in_round(Kind::Video));
        assert_eq!(tally.counts.work[1].done, done_in_round(Kind::Image));
        assert_eq!(tally.counts.finished.compressed, 1);
        assert_eq!(tally.counts.finished.replacements, sizes(100, 40));
        assert_eq!(tally.counts.finished.copies, Sizes::default());
        assert_eq!(
            tally.attention.iter().copied().collect::<Vec<_>>(),
            [done[2]]
        );
        assert_eq!(tally.counts.finished.already, 1);
        assert_eq!(tally.counts.finished.failed, 1);
        assert_eq!(tally.counts.total, (sizes(100, 40), 1));
        assert_eq!(tally.finished.last(), done.last());

        // A file leaving the list takes its result with it.
        queue.remove(done[0]);
        outcomes.remove(&done[0]);
        check(&mut tally, &mut queue, &mut outcomes, &mut weights);
        assert_eq!(tally.counts.total, (Sizes::default(), 0));

        let ids: HashSet<JobId> = queue.jobs()[..10].iter().map(|job| job.id).collect();
        let taken = queue.remove_all(&ids);
        check(&mut tally, &mut queue, &mut outcomes, &mut weights);
        queue.restore(taken);
        check(&mut tally, &mut queue, &mut outcomes, &mut weights);
        assert_eq!(tally.counts.removable, queue.len());
        // A file weighed again counts again.
        weights.set(queue.jobs()[20].id, 5000);
        check(&mut tally, &mut queue, &mut outcomes, &mut weights);
    }

    /// The window's counts over thirty thousand files, kept up to date as each file is got ready
    /// and compressed: each change costs about the same however long the list is.
    #[test]
    fn a_huge_list_is_counted_file_by_file() {
        let mut queue = Queue::default();
        let mut outcomes = Outcomes::default();
        queue.add((0..30_000).map(|i| PathBuf::from(format!(r"C:\P\{i}.jpg"))));
        let mut weights = Weights::default();
        let first = queue.first_waiting();
        let mut tally = Tally::of(&queue, &outcomes, &weights, first);
        queue.take_changed();
        let started = Instant::now();
        while let Some(id) = queue.start_preparing(Kind::Image).map(|job| job.id) {
            follow(&mut tally, &mut queue, &mut outcomes, &mut weights);
            for event in [
                JobEvent::Ready,
                JobEvent::BeginCompressing,
                JobEvent::BeginFinalizing,
                JobEvent::Complete,
            ] {
                queue.apply(id, event).unwrap();
            }
            outcomes.insert(id, Outcome::Failed(Failure::NotSmaller));
            follow(&mut tally, &mut queue, &mut outcomes, &mut weights);
        }
        let took = started.elapsed();
        assert_eq!(tally.counts.finished.already, 30_000);
        assert_eq!(tally.counts.round_done, 30_000);
        // Counting the whole list after each change took minutes in all.
        assert!(took < Duration::from_secs(2), "{took:?}");
    }
}
