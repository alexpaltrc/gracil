//! Leaving Gracil: asking first when work would be lost, keeping the list of unfinished
//! files (ADR 0042), and tidying up before the process ends.

use super::*;

/// The longest Gracil waits, on leaving, to tidy up the files it no longer needs.
const TIDY_BEFORE_LEAVING: Duration = Duration::from_secs(3);

/// A quick likeness of the list of unfinished files: when it changes, the list is kept again.
pub(super) type Kept = (usize, usize, usize, usize, usize);

/// The list of unfinished files is kept at most this often while it keeps changing, so a long
/// list isn't written out for every file done. A sudden close loses at most this much: those
/// files are simply compressed again. Longer lists take longer to write out, so they are kept
/// less often, up to [`KEEP_LONG_LISTS_EVERY`] (ADR 0066).
const KEEP_EVERY: Duration = Duration::from_secs(30);
const KEEP_LONG_LISTS_EVERY: Duration = Duration::from_secs(180);

/// How often a list of `files` is kept: every [`KEEP_EVERY`] up to a thousand files, then that
/// much more for each thousand, up to [`KEEP_LONG_LISTS_EVERY`].
fn keep_every(files: usize) -> Duration {
    let thousands = u32::try_from(files.div_ceil(1000).max(1)).unwrap_or(u32::MAX);
    KEEP_EVERY
        .saturating_mul(thousands)
        .min(KEEP_LONG_LISTS_EVERY)
}

/// What `request` asked for, as files to carry on with; `always` is the choice of the **Always**
/// setting, for a request without its own.
fn to_do_later(request: Request, always: Option<Choice>) -> Vec<Unfinished> {
    let choice = request.choice.or(always);
    let paths = request.paths.into_iter();
    paths.map(|path| Unfinished { path, choice }).collect()
}

impl Gracil {
    /// Exit (spec §54.1): straight away when nothing is in progress; otherwise the window opens
    /// and says what would stop.
    pub(super) fn ask_to_exit(&mut self, cx: &mut Context<Self>) {
        if self.nothing_to_lose() {
            self.exit_now();
            return;
        }
        self.confirming_exit = true;
        self.show_main(cx);
    }

    /// Whether leaving now loses nothing: no file is being worked on or waiting its turn, no
    /// result waits for a choice (each would be let go, to be made again next time), and no
    /// folder is still being looked through (ADR 0066).
    pub(super) fn nothing_to_lose(&self) -> bool {
        self.running.is_empty()
            && self.waiting_to_compress() == 0
            && self.waiting_count() == 0
            && self.gathering == 0
    }

    /// Stops every file being worked on, leaving their originals as they were, and leaves once
    /// they have tidied up (see `settle`). Files still waiting are not started.
    pub fn exit_now(&mut self) {
        // Leaving already: what was left is written down, and stopped files no longer count as
        // left.
        if self.exiting {
            return;
        }
        // From here on, a launch waits for this Gracil to end and does its work itself.
        gracil_windows::stop_serving();
        self.remember_main_position();
        self.exiting = true;
        self.confirming_exit = false;
        // Stopping marks the files being worked on as stopped; they are still to be done.
        let mut list = self.unfinished();
        list.extend(self.asked_late());
        unfinished::save_now(&list);
        hints::keep_soon();
        self.leaving_with = Some(list);
        // Nothing is waited for but a result being put in place (ADR 0044): work stuck reading a
        // slow drive ends with Gracil, and what it leaves behind is removed at the next start.
        for control in self.running.values() {
            control.cancel();
        }
        self.running.clear();
    }

    /// Whether nothing is in the middle of being compressed or put in place, so leaving loses no
    /// work and leaves no half-written file.
    pub(super) fn settled(&self) -> bool {
        self.running.is_empty()
            && !self
                .outcomes
                .values()
                .any(|outcome| matches!(outcome, Outcome::Ready { placing: true, .. }))
    }

    /// Ends Gracil. Results nobody chose for are deleted; their originals stay as they were
    /// (ADR 0009).
    pub(super) fn leave(&self) -> ! {
        let mut list = self
            .leaving_with
            .clone()
            .unwrap_or_else(|| self.unfinished());
        // What was still being put in place when leaving began is done by now.
        let placed: HashSet<&PathBuf> = self
            .queue
            .jobs()
            .iter()
            .filter(|job| matches!(self.outcomes.get(&job.id), Some(Outcome::Placed { .. })))
            .map(|job| &job.path)
            .collect();
        list.retain(|file| !placed.contains(&file.path));
        // Nothing more is taken in; what arrived at the last moment is kept for next time.
        gracil_windows::stop_serving();
        list.extend(self.asked_late());
        unfinished::save_now(&list);
        if let Some(tray) = &self.tray {
            tray.remove();
        }
        let unchosen: Vec<PathBuf> = self
            .outcomes
            .values()
            .filter_map(|outcome| match outcome {
                Outcome::Ready { temp, .. } => Some(temp.clone()),
                _ => None,
            })
            .chain(self.cleared_results().cloned())
            .collect();
        // Deleting on a slow drive, and a replaced video's parked original still in another
        // program's hands, are waited for only so long (ADR 0044); anything left after this is
        // removed at the next start.
        let (done, tidied) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            hints::keep();
            // Results already let go are deleted first, then the rest, here and now.
            work::finish_discarding(TIDY_BEFORE_LEAVING);
            for temp in &unchosen {
                work::discard(temp);
            }
            gracil_core::output::finish_tidying(TIDY_BEFORE_LEAVING);
            let _ = done.send(());
        });
        let _ = tidied.recv_timeout(TIDY_BEFORE_LEAVING);
        info!("Gracil exited");
        logging::finish();
        std::process::exit(0)
    }

    /// The files asked for once there was no time left for them.
    fn asked_late(&self) -> Vec<Unfinished> {
        std::iter::from_fn(outside::take_request)
            .flat_map(|request| to_do_later(request, self.settings.always))
            .collect()
    }

    /// Whether this Gracil was started only for background work and that work is over: nothing
    /// waiting or running, and no result left for anyone to decide on (spec §53). While the
    /// mini-window is open, the user is still looking, so Gracil waits for it to close.
    /// A problem nobody has seen yet keeps it too, so the marble in the warning color stays until
    /// it is clicked (ADR 0066).
    pub(super) fn background_work_done(&self) -> bool {
        self.requested
            && !self.resident
            && !self.windows.main_was_shown()
            && !self.mini_is_open()
            && self.unseen_problem.is_none()
            && self.gathering == 0
            && self.running.is_empty()
            && self.waiting_to_compress() == 0
            && self.summary.ready == 0
    }

    /// The files not finished yet, to carry on with if Gracil closes now (ADR 0042): those still
    /// offered from last time, every file waiting or being worked on, every result nobody chose
    /// for yet, which is deleted on leaving and so has to be made again, and what is still being
    /// looked through, looked through again next time (ADR 0066).
    pub(super) fn unfinished(&self) -> Vec<Unfinished> {
        let mut list = self.offered.clone();
        for (paths, choice) in self.looks.values() {
            list.extend(paths.iter().map(|path| Unfinished {
                path: path.clone(),
                choice: *choice,
            }));
        }
        list.extend(
            self.queue
                .jobs()
                .iter()
                .filter(|job| {
                    !job.state.is_finished()
                        || matches!(self.outcomes.get(&job.id), Some(Outcome::Ready { .. }))
                })
                .map(|job| Unfinished {
                    path: job.path.clone(),
                    choice: self.intents.get(&job.id).copied(),
                }),
        );
        list
    }

    /// Keeps the list of unfinished files when it has changed, at most every [`keep_every`]
    /// while there is work under way, and at once when there is none: nothing would bring it here
    /// again, and a finished file must never be offered.
    pub(super) fn keep_unfinished(&mut self) {
        let likeness = (
            self.summary.left,
            // Those being put in place too: once there, they are finished.
            self.summary.ready,
            self.queue.len(),
            self.offered.len(),
            self.looks.len(),
        );
        let nothing_left = likeness.0 == 0 && likeness.1 == 0 && likeness.3 == 0 && likeness.4 == 0;
        let at_rest = self.running.is_empty() && self.looks.is_empty();
        let due = match self.kept {
            Some((kept, _)) if kept == likeness => false,
            Some((_, at)) => at_rest || at.elapsed() >= keep_every(self.queue.len()),
            // Nothing kept yet this time: a list from last time stays until it is let go.
            None => !nothing_left,
        };
        if due {
            unfinished::save(self.unfinished());
            self.kept = Some((likeness, Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_while_leaving_is_kept_for_next_time() {
        let request = Request::parse(["--save-copy", r"C:\a.mov", r"C:\b.png"].map(Into::into));
        let kept = to_do_later(request, Some(Choice::Replace));
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[1].path, PathBuf::from(r"C:\b.png"));
        assert!(
            kept.iter()
                .all(|file| file.choice == Some(Choice::SaveCopy))
        );

        let explorer = Request::parse(["--explorer", r"C:\a.mov"].map(Into::into));
        let kept = to_do_later(explorer, Some(Choice::Replace));
        assert_eq!(kept[0].choice, Some(Choice::Replace));
    }

    #[test]
    fn longer_lists_are_kept_less_often() {
        assert_eq!(keep_every(0), KEEP_EVERY);
        assert_eq!(keep_every(1000), KEEP_EVERY);
        assert_eq!(keep_every(2500), Duration::from_secs(90));
        assert_eq!(keep_every(30_000), KEEP_LONG_LISTS_EVERY);
    }
}
