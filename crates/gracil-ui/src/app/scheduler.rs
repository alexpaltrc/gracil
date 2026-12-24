//! Which files are got ready and compressed when, and how their progress is followed
//! (ADR 0040): one video at a time, images beside it, at the pace the computer allows.

use super::*;

impl Gracil {
    /// Starts whatever there is room for (ADR 0040), once the engine is ready. Videos: one
    /// compresses while the next one gets ready. Images: a few at once beside it, as many as
    /// [`pace::Room`] allows, each read ahead of its turn. Nothing new starts while paused,
    /// while resting a moment because the computer runs warm, once Gracil is exiting, or while a
    /// laptop's battery is low (ADR 0063).
    pub(super) fn schedule(&mut self, cx: &mut Context<Self>) {
        self.start_what_fits(cx);
        self.tell_pace();
    }

    /// Tells [`pace`] what Gracil is doing, so the computer is read only as much as that needs,
    /// and the right graphics card is watched (ADR 0063).
    fn tell_pace(&self) {
        let video_running = self.running.keys().any(|&id| {
            self.queue
                .get(id)
                .is_some_and(|job| job.kind == Kind::Video)
        });
        let card = match &self.engine {
            EngineState::Ready(engine) if video_running => plan::attempts(engine.capabilities)
                .first()
                .and_then(|attempt| match attempt.encoder {
                    VideoEncoder::Nvenc => Some(gracil_windows::Card::Nvidia),
                    VideoEncoder::Qsv => Some(gracil_windows::Card::Intel),
                    VideoEncoder::Amf => Some(gracil_windows::Card::Amd),
                    VideoEncoder::X265 => None,
                }),
            _ => None,
        };
        let activity = if !self.running.is_empty() {
            pace::Activity::Working { card }
        } else if self.queue.count_all(|state| !state.is_finished()) > 0 {
            pace::Activity::Waiting
        } else {
            pace::Activity::Nothing
        };
        pace::working(activity);
    }

    /// Whether a file in `state` waits for the laptop to be plugged in (ADR 0063): with the
    /// battery low, those not started yet; with it very low, those being worked on too.
    pub fn waiting_for_battery(&self, state: JobState) -> bool {
        match self.breath.battery {
            pace::Battery::Fine => false,
            pace::Battery::Low => matches!(state, JobState::Pending | JobState::Prepared),
            pace::Battery::VeryLow => matches!(
                state,
                JobState::Pending
                    | JobState::Preparing
                    | JobState::Prepared
                    | JobState::Compressing
            ),
        }
    }

    fn start_what_fits(&mut self, cx: &mut Context<Self>) {
        // With the battery low, the files under way finish and nothing new starts (ADR 0063).
        if self.exiting || self.held || self.breath.battery != pace::Battery::Fine {
            return;
        }
        let EngineState::Ready(engine) = &self.engine else {
            return;
        };
        let engine = engine.clone();
        let compressing = JobState::is_compressing;
        let getting_ready = JobState::is_getting_ready;

        // Videos.
        if self.queue.count(Kind::Video, compressing) == 0
            && let Some(id) = self.queue.next_prepared(Kind::Video).map(|job| job.id)
        {
            self.start_compressing(&engine, id, cx);
        }
        // The next video gets ready beside one compressing only with memory to spare (ADR 0063),
        // read once the compression has taken what it needs, and again every few seconds while
        // the next one waits (ADR 0067).
        let video_compressing = self.queue.count(Kind::Video, compressing) > 0;
        let settled = self
            .video_started
            .is_none_or(|at| at.elapsed() >= pace::MEMORY_SETTLES);
        let room_beside = !video_compressing
            || (settled
                && pace::room_to_prepare_beside(
                    gracil_windows::total_memory(),
                    gracil_windows::free_memory(),
                ));
        if self.queue.count(Kind::Video, getting_ready) == 0 {
            if room_beside
                && let Some(id) = self.queue.start_preparing(Kind::Video).map(|job| job.id)
            {
                self.start_preparing(&engine, id, cx);
            } else if video_compressing
                && self
                    .queue
                    .count(Kind::Video, |state| state == JobState::Pending)
                    > 0
                && !std::mem::replace(&mut self.room_asked, true)
            {
                Self::after(pace::ROOM_AGAIN_EVERY, cx, |this, cx| {
                    this.room_asked = false;
                    this.schedule(cx);
                });
            }
        }

        // Images.
        let video_on_processor = self.queue.count(Kind::Video, compressing) > 0
            && plan::attempts(engine.capabilities)
                .first()
                .is_some_and(|attempt| attempt.encoder == VideoEncoder::X265);
        let room = pace::Room::now(video_on_processor, self.breath);
        let at_once = room.images_at_once();
        let mut memory = room.memory_for_images();
        let mut images = self.queue.count(Kind::Image, compressing);
        while images < at_once {
            let Some(id) = self.queue.next_prepared(Kind::Image).map(|job| job.id) else {
                break;
            };
            let need = pace::image_memory(self.prepared.get(&id).and_then(work::Prepared::pixels));
            // A large image waits for others to finish, but one always goes ahead.
            if images > 0 && need > memory {
                break;
            }
            memory = memory.saturating_sub(need);
            self.start_compressing(&engine, id, cx);
            images += 1;
        }
        // Reading is mostly waiting on a network or cloud drive, so a few more are read ahead,
        // as long as the images read and waiting their turn hold no more than a quarter of the
        // memory images may take (ADR 0064). How big the next one is isn't known until it is
        // read, so the last one read ahead can go past that a little.
        let read_ahead = room.memory_for_images() / 4;
        while self.queue.count(Kind::Image, getting_ready) < at_once + pace::READ_AHEAD {
            let waiting: u64 = self.prepared.values().map(work::Prepared::bytes).sum();
            if waiting > read_ahead {
                break;
            }
            let Some(id) = self.queue.start_preparing(Kind::Image).map(|job| job.id) else {
                break;
            };
            self.start_preparing(&engine, id, cx);
        }
    }

    /// Starts getting a file ready; it was just marked as getting ready in the list.
    fn start_preparing(&mut self, engine: &Arc<Engine>, id: JobId, cx: &mut Context<Self>) {
        let Some(path) = self.queue.get(id).map(|job| job.path.clone()) else {
            return;
        };
        let control = JobControl::default();
        self.running.insert(id, control.clone());
        let reports = work::prepare_file(engine.clone(), path, control);
        Self::follow(reports, cx, move |this, report, cx| {
            this.on_report(id, report, cx)
        });
    }

    /// Starts compressing a file that was got ready.
    fn start_compressing(&mut self, engine: &Arc<Engine>, id: JobId, cx: &mut Context<Self>) {
        let path = self.queue.get(id).map(|job| job.path.clone());
        let (Some(path), Some(prepared)) = (path, self.prepared.remove(&id)) else {
            return;
        };
        self.transition(id, JobEvent::BeginCompressing);
        if self
            .queue
            .get(id)
            .is_some_and(|job| job.kind == Kind::Video)
        {
            self.video_started = Some(Instant::now());
        }
        let control = JobControl::default();
        self.running.insert(id, control.clone());
        let reports = work::compress_file(engine.clone(), path, prepared, control);
        Self::follow(reports, cx, move |this, report, cx| {
            this.on_report(id, report, cx)
        });
    }

    /// Takes what the work on a file says. How far it is changes nothing the counts depend on,
    /// and is by far what comes most often, so those aren't worked out again for it.
    fn on_report(&mut self, id: JobId, report: Report, cx: &mut Context<Self>) {
        match report {
            Report::Progress(fraction) => {
                if self.running.contains_key(&id) {
                    self.queue.set_fraction(id, fraction);
                }
                self.settle(cx);
            }
            Report::Downloading(downloading) => {
                if downloading && self.running.contains_key(&id) {
                    self.downloading.insert(id);
                } else {
                    self.downloading.remove(&id);
                }
                self.settle(cx);
            }
            Report::Prepared(prepared) => {
                self.act(cx, |this, cx| this.on_prepared(id, prepared, cx));
            }
            Report::Done(outcome) => self.act(cx, |this, cx| this.on_done(id, outcome, cx)),
        }
    }

    /// A file is ready to be compressed; it waits its turn.
    fn on_prepared(&mut self, id: JobId, prepared: work::Prepared, cx: &mut Context<Self>) {
        // Stopped meanwhile (ADR 0044): it is let go.
        if self.running.remove(&id).is_none() {
            return;
        }
        // A video that got ready may have taught a new level: kept now, not on a timer.
        if self
            .queue
            .get(id)
            .is_some_and(|job| job.kind == Kind::Video)
        {
            hints::keep_soon();
        }
        self.transition(id, JobEvent::Ready);
        self.prepared.insert(id, prepared);
        self.schedule(cx);
    }

    /// Work on a file is over, however it went.
    fn on_done(&mut self, id: JobId, outcome: Outcome, cx: &mut Context<Self>) {
        if self.running.remove(&id).is_none() {
            // Stopped already (ADR 0044): a result made meanwhile is deleted, away from the
            // window, since it may be on a slow drive.
            if let Outcome::Ready { temp, original, .. } = outcome {
                let source = self.queue.get(id).map(|job| job.path.clone());
                work::discard_later(temp, source, Some(original));
            }
            return;
        }
        let events: &[JobEvent] = match outcome {
            Outcome::Ready { .. } | Outcome::Placed { .. } => &[
                // It may have finished just as it was paused.
                JobEvent::Resume,
                JobEvent::BeginCompressing,
                JobEvent::BeginFinalizing,
                JobEvent::Complete,
            ],
            Outcome::Failed(_) => &[JobEvent::Fail],
            Outcome::Cancelled => &[JobEvent::Cancel],
        };
        for &event in events {
            // Events that already happened (e.g. compressing had begun) are skipped.
            let _ = self.queue.apply(id, event);
        }
        if outcome.is_fault() {
            self.note_problem(id);
        }
        self.outcomes.insert(id, outcome);
        self.prepared.remove(&id);
        // This job keeps the saving choice it received when it entered the list.
        if let Some(&choice) = self.intents.get(&id) {
            self.choose(id, choice, cx);
        }
        self.schedule(cx);
    }

    /// Pauses or resumes at the person's request (spec §47, §77.3). Pausing with nothing being
    /// worked on does nothing.
    pub fn pause(&mut self, paused: bool, cx: &mut Context<Self>) {
        if self.paused == paused || (paused && self.running.is_empty()) {
            return;
        }
        self.paused = paused;
        self.hold();
        self.schedule(cx);
    }

    /// Freezes or thaws every file being worked on, all together, while paused or resting a
    /// moment. Nothing new starts while frozen. Only the person's own pause shows. A failure
    /// leaves a file as it was and is only logged.
    pub(super) fn hold(&mut self) {
        let held = self.paused || self.breath.resting;
        if self.held != held {
            self.held = held;
            for control in self.running.values() {
                let result = if held {
                    control.pause(gracil_windows::set_suspended)
                } else {
                    control.resume()
                };
                if let Err(error) = result {
                    warn!(%error, held, "could not pause or resume");
                }
            }
        }
        let shown: Vec<JobId> = self.running.keys().copied().collect();
        for id in shown {
            match (self.paused, self.queue.get(id).map(|job| job.state)) {
                (true, Some(JobState::Compressing)) => self.transition(id, JobEvent::Pause),
                (false, Some(JobState::Paused)) => self.transition(id, JobEvent::Resume),
                _ => {}
            }
        }
    }

    fn transition(&mut self, id: JobId, event: JobEvent) {
        if let Err(error) = self.queue.apply(id, event) {
            warn!(%error, "ignored job transition");
        }
    }

    /// Stop (ADR 0044): the whole list stops at once. Every file not finished leaves the list
    /// and is offered to carry on with later, with the choice made for it. Work under way is told
    /// to stop, and whatever it still reports is let go. A result being put in place finishes.
    pub fn stop(&mut self) {
        self.stopped_in_round = true;
        self.stops += 1;
        self.abandoned += std::mem::take(&mut self.gathering);
        for control in self.running.values() {
            control.cancel();
        }
        self.running.clear();
        self.prepared.clear();
        let stopped: HashSet<JobId> = self
            .queue
            .jobs()
            .iter()
            .filter(|job| !job.state.is_finished())
            .map(|job| job.id)
            .collect();
        for &id in &stopped {
            let _ = self.queue.apply(id, JobEvent::Cancel);
        }
        // All at once: one at a time, a list of thousands took seconds to empty.
        for job in self.queue.remove_all(&stopped) {
            let choice = self.intents.remove(&job.id);
            self.offered.push(Unfinished {
                path: job.path,
                choice,
            });
        }
        self.paused = false;
        self.hold();
        self.tell_pace();
    }
}
