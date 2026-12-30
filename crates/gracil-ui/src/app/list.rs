//! Files coming onto the list, the choice made for each finished one, and files leaving it.

use super::*;

/// How long Undo stays after Clear.
const UNDO_FOR: Duration = Duration::from_secs(6);
/// A scan with no matches briefly takes the status line of an existing batch.
const EMPTY_SCAN_FOR: Duration = Duration::from_secs(8);

/// A file Clear took off the list, with all Gracil knew of it, kept a moment for Undo.
pub struct Taken {
    job: Job,
    outcome: Option<Outcome>,
    intent: Option<Choice>,
    prepared: Option<work::Prepared>,
}

impl Taken {
    /// Lets it go for good: a result nobody chose for is deleted, away from the window; the
    /// original stays.
    fn let_go(self) {
        if let Some(Outcome::Ready { temp, original, .. }) = self.outcome {
            work::discard_later(temp, Some(self.job.path), Some(original));
        }
    }
}

/// The picker shows videos and images by default. Only a convenience: any video FFmpeg reads is
/// accepted.
pub(super) fn choose_files(
    text: &'static Text,
    over: Option<&Window>,
) -> impl Future<Output = Vec<PathBuf>> + 'static + use<> {
    let media: Vec<&str> = gracil_core::media::VIDEO_EXTENSIONS
        .iter()
        .chain(gracil_core::media::IMAGE_EXTENSIONS)
        .copied()
        .collect();
    let picked = picker(text.choose_files, over)
        .add_filter(text.media_filter, &media)
        .add_filter(text.all_files_filter, &["*"])
        .pick_files();
    async { paths(picked.await) }
}

pub(super) fn choose_folders(
    text: &'static Text,
    over: Option<&Window>,
) -> impl Future<Output = Vec<PathBuf>> + 'static + use<> {
    let picked = picker(text.choose_folders, over).pick_folders();
    async { paths(picked.await) }
}

fn picker(title: &str, over: Option<&Window>) -> rfd::AsyncFileDialog {
    let picker = rfd::AsyncFileDialog::new().set_title(title);
    match over {
        Some(window) => picker.set_parent(window),
        None => picker,
    }
}

fn paths(picked: Option<Vec<rfd::FileHandle>>) -> Vec<PathBuf> {
    picked
        .unwrap_or_default()
        .into_iter()
        .map(|file| file.path().to_owned())
        .collect()
}

impl Gracil {
    /// Retries only failed files that can be fixed at the same path, with their original choices.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if self.finished().is_none() {
            return;
        }
        let mut copies = Vec::new();
        let mut replacements = Vec::new();
        let mut ask = Vec::new();
        for &id in &self.results.retry {
            let Some(job) = self.queue.get(id) else {
                continue;
            };
            match self.intents.get(&id) {
                Some(Choice::SaveCopy) => copies.push(job.path.clone()),
                Some(Choice::Replace) => replacements.push(job.path.clone()),
                None => ask.push(job.path.clone()),
            }
        }
        self.start_intake();
        self.start_look(copies, None, Some(Choice::SaveCopy), cx);
        self.start_look(replacements, None, Some(Choice::Replace), cx);
        self.start_look(ask, None, None, cx);
    }

    /// Adds what was asked for, and shows the window when the request wants it. Each new file
    /// keeps the choice from this request or the current preference.
    pub(super) fn on_request(&mut self, mut request: Request, cx: &mut Context<Self>) {
        // File Explorer leaves the choice to **Always** (ADR 0058).
        if request.from_explorer && request.choice.is_none() {
            request.choice = self.settings.always;
        }
        self.requested = true;
        self.resident |= request.at_startup;
        if request.shows_window() {
            self.show_main(cx);
        } else if request.choice.is_some()
            && self.settings.explorer_mini_window
            && !self.main_in_view(cx)
        {
            // The mini-window shows background work when the main window is out of sight.
            self.open_mini(true, cx);
        }
        // Files to compress: what the computer can do is found out at once, alongside looking
        // through them (ADR 0066).
        if !request.paths.is_empty() {
            self.start_engine(cx);
        }
        let choice = request.choice.or(self.settings.always);
        self.look_through(request.paths, request.only, choice, cx);
    }

    /// Adds the files left unfinished last time, each with the choice File Explorer made for it.
    /// Whether they are still there is checked away from the window, as for File Explorer's
    /// files, since there can be thousands of them.
    pub fn continue_unfinished(&mut self, cx: &mut Context<Self>) {
        let offered = std::mem::take(&mut self.offered);
        self.start_intake();
        for choice in [None, Some(Choice::Replace), Some(Choice::SaveCopy)] {
            let paths: Vec<PathBuf> = offered
                .iter()
                .filter(|file| file.choice == choice)
                .map(|file| file.path.clone())
                .collect();
            self.start_look(paths, None, choice, cx);
        }
    }

    /// Looks through files and folders away from the window, which a slow drive would otherwise
    /// freeze, however they came: dropped, chosen, from File Explorer or left unfinished. A folder
    /// brings in the videos and images inside it (ADR 0055), and files join the list folder by
    /// folder (ADR 0035, 0037), each with `choice` if File Explorer made one.
    pub fn look_through(
        &mut self,
        paths: Vec<PathBuf>,
        only: Option<Kind>,
        choice: Option<Choice>,
        cx: &mut Context<Self>,
    ) {
        if !paths.is_empty() {
            self.start_intake();
            self.start_look(paths, only, choice, cx);
        }
    }

    /// The looks started from now on belong together: whether anything was found is said once,
    /// for all of them.
    fn start_intake(&mut self) {
        self.no_files_found = None;
        self.intake_from = self.looks_started + 1;
        self.intake_found = false;
    }

    fn start_look(
        &mut self,
        paths: Vec<PathBuf>,
        only: Option<Kind>,
        choice: Option<Choice>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let stops = self.stops;
        let look = self.number_look(paths.clone(), choice);
        Self::follow(work::gather(paths, only), cx, move |this, found, cx| {
            this.act(cx, |this, cx| this.on_found(stops, look, choice, found, cx));
        });
    }

    /// Keeps what a look goes through while it goes on: if Gracil closes first, it is carried on
    /// with next time.
    fn number_look(&mut self, paths: Vec<PathBuf>, choice: Option<Choice>) -> u64 {
        self.gathering += 1;
        self.looks_started += 1;
        self.looks.insert(self.looks_started, (paths, choice));
        self.looks_started
    }

    /// A look is over: once all of the latest intake are and none found files, that is said.
    fn look_done(&mut self, look: u64, found_files: bool) {
        self.looks.remove(&look);
        self.gathering = self.gathering.saturating_sub(1);
        if look < self.intake_from {
            return;
        }
        self.intake_found |= found_files;
        let looking = self.looks.keys().any(|&look| look >= self.intake_from);
        if !looking && !self.intake_found {
            self.no_files_found = Some(look);
        }
    }

    pub(super) fn on_found(
        &mut self,
        stops: u64,
        look: u64,
        choice: Option<Choice>,
        found: work::Found,
        cx: &mut Context<Self>,
    ) {
        if stops != self.stops {
            // Started before Stop: what it finds is kept to carry on with later, not compressed.
            match found {
                work::Found::Files(files) => self.offered.extend(
                    files
                        .into_iter()
                        .map(|(path, _)| Unfinished { path, choice }),
                ),
                work::Found::Done { .. } => {
                    self.looks.remove(&look);
                    self.abandoned = self.abandoned.saturating_sub(1);
                }
            }
            return;
        }
        let files = match found {
            work::Found::Files(files) => files,
            work::Found::Done { found_files } => {
                self.look_done(look, found_files);
                if self.gathering == 0
                    && !self.queue.is_empty()
                    && let Some(empty_look) = self.no_files_found
                {
                    Self::after(EMPTY_SCAN_FOR, cx, move |this, _| {
                        if this.no_files_found == Some(empty_look) {
                            this.no_files_found = None;
                        }
                    });
                }
                return;
            }
        };
        let (paths, bytes): (Vec<PathBuf>, Vec<u64>) = files.into_iter().unzip();
        self.add(paths.clone(), choice, cx);
        self.weigh(&paths, &bytes);
    }

    /// Adds files to the list, once [`Self::look_through`] found them. A file the list is done
    /// with (put in place, failed, cancelled) leaves it first, so the list never stops a file from
    /// being compressed again (spec §29). One still waiting, running or waiting for a choice stays
    /// as it is.
    fn add(&mut self, paths: Vec<PathBuf>, choice: Option<Choice>, cx: &mut Context<Self>) {
        let done_with: HashSet<JobId> = paths
            .iter()
            .filter_map(|path| self.queue.find(path))
            .filter(|job| {
                job.state.is_finished()
                    && self.can_remove(job)
                    && !matches!(self.outcomes.get(&job.id), Some(Outcome::Ready { .. }))
            })
            .map(|job| job.id)
            .collect();
        // All at once, as Clear does: one at a time, adding a folder of thousands again took
        // seconds.
        if !done_with.is_empty() {
            for job in self.queue.remove_all(&done_with) {
                self.taken(job).let_go();
            }
        }
        // A file left unfinished and added again is on the list now, so it isn't offered too.
        if !self.offered.is_empty() {
            let adding: HashSet<&PathBuf> = paths.iter().collect();
            self.offered
                .retain(|unfinished| !adding.contains(&unfinished.path));
        }
        let before = self.queue.len();
        let added = self.queue.add(paths);
        if added > 0 && self.cleared_for_new_batch {
            // The next batch has started. Undo should not put the previous results into it.
            self.let_go_cleared();
        }
        if let Some(choice) = choice {
            self.intents.extend(
                self.queue.jobs()[before..]
                    .iter()
                    .map(|job| (job.id, choice)),
            );
        }
        if added > 0 && matches!(self.engine, EngineState::Unavailable) {
            self.engine = EngineState::Starting;
            self.find_engine(cx);
        } else if added > 0 {
            // The first files: what the computer can do is found out now, if nothing asked yet.
            self.start_engine(cx);
        }
        self.schedule(cx);
    }

    pub fn choose(&mut self, id: JobId, choice: Choice, cx: &mut Context<Self>) {
        if !self
            .outcomes
            .get(&id)
            .is_some_and(|outcome| outcome.can_choose(choice))
        {
            return;
        }
        let Some(source) = self.queue.get(id).map(|job| job.path.clone()) else {
            return;
        };
        let Some(Outcome::Ready {
            temp,
            extension,
            original,
            placing,
            problem,
            ..
        }) = self.outcomes.get_mut(&id)
        else {
            return;
        };
        *placing = true;
        *problem = None;
        self.last_chosen = Some(id);
        let placed = work::place(temp.clone(), source, extension.clone(), *original, choice);
        Self::follow(placed, cx, move |this, placed, cx| {
            this.act(cx, |this, _| this.placed(id, choice, placed));
        });
    }

    fn placed(&mut self, id: JobId, choice: Choice, placed: Result<PathBuf, Failure>) {
        let Some(outcome) = self.outcomes.get_mut(&id) else {
            return;
        };
        let Outcome::Ready {
            sizes,
            placing,
            problem,
            ..
        } = outcome
        else {
            return;
        };
        match placed {
            Ok(path) => {
                let sizes = *sizes;
                *outcome = Outcome::Placed {
                    choice,
                    path,
                    sizes,
                };
                if self.unseen_problem == Some(id) {
                    self.unseen_problem = None;
                }
                if self.problem_in_mini == Some(id) {
                    self.problem_in_mini = None;
                }
            }
            Err(Failure::Changed) => {
                // The result was let go; the original stays as it is now.
                *outcome = Outcome::Failed(Failure::Changed);
                self.note_problem(id);
            }
            Err(failure) => {
                *placing = false;
                *problem = Some(failure);
                self.note_problem(id);
            }
        }
    }

    /// Takes a video off the list. A result nobody chose for is deleted, away from the window;
    /// the original stays.
    pub fn remove(&mut self, id: JobId) {
        if self.folder_problem == Some(id) {
            self.folder_problem = None;
        }
        if let Some(taken) = self.take(id) {
            taken.let_go();
        }
    }

    /// Takes a file off the list with all Gracil knows of it, so it can be put back.
    fn take(&mut self, id: JobId) -> Option<Taken> {
        let job = self
            .queue
            .get(id)
            .filter(|job| self.can_remove(job))
            .cloned()?;
        if !self.queue.remove(id) {
            return None;
        }
        Some(self.taken(job))
    }

    /// All Gracil knows of `job`, just taken off the list.
    fn taken(&mut self, job: Job) -> Taken {
        let id = job.id;
        if self.last_chosen == Some(id) {
            self.last_chosen = None;
        }
        Taken {
            job,
            outcome: self.outcomes.remove(&id),
            intent: self.intents.remove(&id),
            prepared: self.prepared.remove(&id),
        }
    }

    /// Clear: everything not being worked on leaves the list, and for a few seconds Undo puts it
    /// back. Results nobody chose for are deleted only once Undo is gone.
    pub fn clear(&mut self, new_batch: bool, cx: &mut Context<Self>) {
        self.no_files_found = None;
        self.folder_problem = None;
        self.let_go_cleared();
        // All at once: one at a time, a list of thousands took seconds to empty.
        let ids: HashSet<JobId> = self
            .queue
            .jobs()
            .iter()
            .filter(|job| self.can_remove(job))
            .map(|job| job.id)
            .collect();
        let removed = self.queue.remove_all(&ids);
        let taken: Vec<Taken> = removed.into_iter().map(|job| self.taken(job)).collect();
        if taken.is_empty() {
            return;
        }
        self.clears += 1;
        self.cleared_for_new_batch = new_batch;
        self.cleared = Some(taken);
        let clears = self.clears;
        Self::after(UNDO_FOR, cx, move |this, _| {
            if clears == this.clears {
                this.let_go_cleared();
            }
        });
    }

    /// Clear, from the open list: a list that will be empty folds away first, with its files.
    pub fn clear_open(&mut self, cx: &mut Context<Self>) {
        if self.queue.jobs().iter().all(|job| self.can_remove(job)) {
            self.emptying = Some(self.queue.jobs().iter().map(|job| job.id).collect());
            self.list_open = false;
        } else {
            self.clear(false, cx);
        }
    }

    /// The list has folded away. Files added meanwhile keep it.
    pub fn list_folded(&mut self, cx: &mut Context<Self>) {
        let Some(files) = self.emptying.take() else {
            return;
        };
        if files.iter().eq(self.queue.jobs().iter().map(|job| &job.id)) {
            self.clear(false, cx);
        }
    }

    /// Undo: what Clear took off the list comes back where it was.
    pub fn undo_clear(&mut self, cx: &mut Context<Self>) {
        let Some(taken) = self.cleared.take() else {
            return;
        };
        self.no_files_found = None;
        let jobs = taken.iter().map(|taken| taken.job.clone()).collect();
        let restored: HashSet<JobId> = self.queue.restore(jobs).into_iter().collect();
        for taken in taken {
            let id = taken.job.id;
            if !restored.contains(&id) {
                // Its file was added again meanwhile; the new entry stands.
                taken.let_go();
                continue;
            }
            if let Some(outcome) = taken.outcome {
                self.outcomes.insert(id, outcome);
            }
            if let Some(intent) = taken.intent {
                self.intents.insert(id, intent);
            }
            if let Some(prepared) = taken.prepared {
                self.prepared.insert(id, prepared);
            }
        }
        self.schedule(cx);
    }

    /// Undo is gone: what Clear took off the list is let go for good.
    pub(super) fn let_go_cleared(&mut self) {
        self.cleared_for_new_batch = false;
        for taken in self.cleared.take().into_iter().flatten() {
            taken.let_go();
        }
    }

    /// Results kept for Undo, which Gracil deletes on leaving like any other nobody chose for.
    pub(super) fn cleared_results(&self) -> impl Iterator<Item = &PathBuf> {
        self.cleared
            .iter()
            .flatten()
            .filter_map(|taken| match &taken.outcome {
                Some(Outcome::Ready { temp, .. }) => Some(temp),
                _ => None,
            })
    }

    /// Keeps background problems in the tray even if the mini-window loses focus.
    pub(super) fn note_problem(&mut self, id: JobId) {
        if !self.windows.main_is_open() {
            self.unseen_problem = Some(id);
            if self.mini_is_open() {
                self.problem_in_mini = Some(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::text::{Language, Text};

    /// Carrying on with unfinished files looks for those of each choice on their own.
    #[test]
    fn nothing_found_is_said_only_when_no_look_of_an_intake_found_any() {
        let said = |found: [bool; 2], first: usize| {
            let mut gracil = Gracil::new(Text::get(Language::English), Settings::default());
            gracil.start_intake();
            let looks = [None, Some(Choice::Replace)]
                .map(|choice| gracil.number_look(vec![PathBuf::from("a.jpg")], choice));
            for at in [first, 1 - first] {
                assert_eq!(gracil.no_files_found, None, "still looking");
                gracil.look_done(looks[at], found[at]);
            }
            assert_eq!((gracil.gathering, gracil.looks.len()), (0, 0));
            gracil.no_files_found.is_some()
        };
        for first in [0, 1] {
            assert!(!said([true, false], first));
            assert!(!said([false, true], first));
            assert!(said([false, false], first));
        }
    }
}
