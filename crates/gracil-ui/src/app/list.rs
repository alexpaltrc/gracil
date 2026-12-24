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
pub(super) async fn choose_files(text: &'static Text) -> Vec<PathBuf> {
    let media: Vec<&str> = gracil_core::media::VIDEO_EXTENSIONS
        .iter()
        .chain(gracil_core::media::IMAGE_EXTENSIONS)
        .copied()
        .collect();
    rfd::AsyncFileDialog::new()
        .set_title(text.choose_files)
        .add_filter(text.media_filter, &media)
        .add_filter(text.all_files_filter, &["*"])
        .pick_files()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|file| file.path().to_owned())
        .collect()
}

pub(super) async fn choose_folders(text: &'static Text) -> Vec<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(text.choose_folders)
        .pick_folders()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|folder| folder.path().to_owned())
        .collect()
}

impl Gracil {
    /// Retries only failed files that can be fixed at the same path, with their original choices.
    pub(super) fn retry_attention(&mut self) -> Task<Message> {
        if self.finished().is_none() || self.drawer_section != DrawerSection::Attention {
            return Task::none();
        }
        let mut copies = Vec::new();
        let mut replacements = Vec::new();
        let mut ask = Vec::new();
        for &id in &self.drawer_results.retry {
            let Some(job) = self.queue.get(id) else {
                continue;
            };
            match self.intents.get(&id) {
                Some(Choice::SaveCopy) => copies.push(job.path.clone()),
                Some(Choice::Replace) => replacements.push(job.path.clone()),
                None => ask.push(job.path.clone()),
            }
        }
        Task::batch([
            self.look_through(copies, None, Some(Choice::SaveCopy)),
            self.look_through(replacements, None, Some(Choice::Replace)),
            self.look_through(ask, None, None),
        ])
    }

    /// Adds what was asked for, and shows the window when the request wants it. Each new file
    /// keeps the choice from this request or the current preference.
    pub(super) fn on_request(&mut self, mut request: Request) -> Task<Message> {
        // File Explorer leaves the choice to **Always** (ADR 0058).
        if request.from_explorer && request.choice.is_none() {
            request.choice = self.settings.always;
        }
        self.requested = true;
        self.resident |= request.at_startup;
        let show = if request.shows_window() {
            self.show_main()
        } else if request.choice.is_some() && self.settings.explorer_mini_window {
            // The mini-window shows background work when the main window is out of sight.
            match self.main {
                None => self.open_mini(true),
                Some(id) => window::is_minimized(id).map(move |minimized| {
                    Message::MainMinimizedForMini(id, minimized == Some(true))
                }),
            }
        } else {
            Task::none()
        };
        // Files to compress: what the computer can do is found out at once, alongside looking
        // through them, and a Gracil resting in the tray makes its mini-window now (ADR 0066).
        let mut early = Vec::new();
        if !request.paths.is_empty() {
            early.push(self.start_engine());
            if self.tray.is_some() && self.mini.is_none() && self.resident {
                early.push(self.make_mini());
            }
        }
        let gather = self.look_through(
            request.paths,
            request.only,
            request.choice.or(self.settings.always),
        );
        Task::batch([show, gather].into_iter().chain(early))
    }

    /// Adds the files left unfinished last time, each with the choice File Explorer made for it.
    /// Whether they are still there is checked away from the window, as for File Explorer's
    /// files, since there can be thousands of them.
    pub(super) fn continue_unfinished(&mut self) -> Task<Message> {
        let offered = std::mem::take(&mut self.offered);
        let mut tasks = Vec::new();
        for choice in [None, Some(Choice::Replace), Some(Choice::SaveCopy)] {
            let paths: Vec<PathBuf> = offered
                .iter()
                .filter(|file| file.choice == choice)
                .map(|file| file.path.clone())
                .collect();
            tasks.push(self.look_through(paths, None, choice));
        }
        Task::batch(tasks)
    }

    /// Looks through files and folders away from the window, which a slow drive would otherwise
    /// freeze, however they came: dropped, chosen, from File Explorer or left unfinished. A folder
    /// brings in the videos and images inside it (ADR 0055), and files join the list folder by
    /// folder (ADR 0035, 0037), each with `choice` if File Explorer made one.
    pub(super) fn look_through(
        &mut self,
        paths: Vec<PathBuf>,
        only: Option<Kind>,
        choice: Option<Choice>,
    ) -> Task<Message> {
        if paths.is_empty() {
            return Task::none();
        }
        self.no_files_found = None;
        self.gathering += 1;
        let stops = self.stops;
        self.looks_started += 1;
        let look = self.looks_started;
        // Kept while the look goes on: if Gracil closes first, it is carried on with next time.
        self.looks.insert(look, (paths.clone(), choice));
        work::gather(paths, only).map(move |found| Message::Found(stops, look, choice, found))
    }

    pub(super) fn on_found(
        &mut self,
        stops: u64,
        look: u64,
        choice: Option<Choice>,
        found: work::Found,
    ) -> Task<Message> {
        if matches!(found, work::Found::Done { .. }) {
            self.looks.remove(&look);
        }
        if stops != self.stops {
            // Started before Stop: what it finds is kept to carry on with later, not compressed.
            match found {
                work::Found::Files(files) => self.offered.extend(
                    files
                        .into_iter()
                        .map(|(path, _)| Unfinished { path, choice }),
                ),
                work::Found::Done { .. } => self.abandoned = self.abandoned.saturating_sub(1),
            }
            return Task::none();
        }
        let files = match found {
            work::Found::Files(files) => files,
            work::Found::Done { found_files } => {
                self.gathering = self.gathering.saturating_sub(1);
                if !found_files && look == self.looks_started {
                    self.no_files_found = Some(look);
                }
                if self.gathering == 0
                    && !self.queue.is_empty()
                    && let Some(empty_look) = self.no_files_found
                {
                    return after(EMPTY_SCAN_FOR, Message::EmptyScanGone(empty_look));
                }
                return Task::none();
            }
        };
        let (paths, bytes): (Vec<PathBuf>, Vec<u64>) = files.into_iter().unzip();
        let added = self.add(paths.clone(), choice);
        self.weigh(&paths, &bytes);
        added
    }

    /// Adds files to the list, once [`Self::look_through`] found them. A file the list is done
    /// with (put in place, failed, cancelled) leaves it first, so the list never stops a file from
    /// being compressed again (spec §29). One still waiting, running or waiting for a choice stays
    /// as it is.
    pub(super) fn add(&mut self, paths: Vec<PathBuf>, choice: Option<Choice>) -> Task<Message> {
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
            return work::start_engine().map(Message::EngineStarted);
        }
        if added > 0 {
            // The first files: what the computer can do is found out now, if nothing asked yet.
            return Task::batch([self.start_engine(), self.schedule()]);
        }
        self.schedule()
    }

    pub(super) fn choose(&mut self, id: JobId, choice: Choice) -> Task<Message> {
        if !self
            .outcomes
            .get(&id)
            .is_some_and(|outcome| outcome.can_choose(choice))
        {
            return Task::none();
        }
        let Some(source) = self.queue.get(id).map(|job| job.path.clone()) else {
            return Task::none();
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
            return Task::none();
        };
        *placing = true;
        *problem = None;
        work::place(temp.clone(), source, extension.clone(), *original, choice)
            .map(move |placed| Message::Placed(id, choice, placed))
    }

    pub(super) fn placed(&mut self, id: JobId, choice: Choice, placed: Result<PathBuf, Failure>) {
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
                self.last_placed = Some(id);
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
    pub(super) fn remove(&mut self, id: JobId) {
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
        if self.selected == Some(id) {
            self.selected = None;
        }
        if self.last_placed == Some(id) {
            self.last_placed = None;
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
    pub(super) fn clear(&mut self, new_batch: bool) -> Task<Message> {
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
        if self.queue.is_empty() {
            // The empty window has no list to fold away.
            self.drawer_open = false;
            self.drawer_progress = 0.0;
            self.drawer_frame = None;
        }
        self.drawer_scroll = DrawerScroll::default();
        if taken.is_empty() {
            return Task::none();
        }
        self.clears += 1;
        self.cleared_for_new_batch = new_batch;
        self.cleared = Some(taken);
        Task::batch([
            after(UNDO_FOR, Message::UndoGone(self.clears)),
            crate::focus::restart(crate::focus::Scope::Main),
        ])
    }

    /// Undo: what Clear took off the list comes back where it was.
    pub(super) fn undo_clear(&mut self) -> Task<Message> {
        let Some(taken) = self.cleared.take() else {
            return Task::none();
        };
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
        Task::batch([
            self.schedule(),
            crate::focus::restart(crate::focus::Scope::Main),
        ])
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
        if self.main.is_none() {
            self.unseen_problem = Some(id);
            if self.mini_shown {
                self.problem_in_mini = Some(id);
            }
        }
    }
}
