//! What the person asks for from a window, a button or a key.
//!
//! While leaving is being asked about, only the answer counts: nothing here does anything.

use super::*;

impl Gracil {
    /// Asks for files, which join the list with the choice that was set when they were asked for.
    pub fn choose_files(&mut self, cx: &mut Context<Self>) {
        self.pick(list::choose_files, cx);
    }

    pub fn choose_folders(&mut self, cx: &mut Context<Self>) {
        self.pick(list::choose_folders, cx);
    }

    /// Asks with one of Windows' own windows, which stays in front of the main one until it is
    /// answered. One at a time: a double click must not ask twice.
    fn pick<P>(&mut self, picker: fn(&'static Text, Option<&Window>) -> P, cx: &mut Context<Self>)
    where
        P: Future<Output = Vec<PathBuf>> + 'static,
    {
        if self.confirming_exit || self.picking {
            return;
        }
        self.picking = true;
        let (text, always) = (self.text, self.settings.always);
        cx.spawn(async move |this, cx| {
            let main = Self::main_once_open(&this, cx).await;
            let picking = main
                .and_then(|main| {
                    main.update(cx, |_, window, _| picker(text, Some(window)))
                        .ok()
                })
                .unwrap_or_else(|| picker(text, None));
            let paths = picking.await;
            let _ = this.update(cx, |this, cx| {
                this.picking = false;
                this.act(cx, |this, cx| this.look_through(paths, None, always, cx));
            });
        })
        .detach();
    }

    /// Adds the files copied in File Explorer.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        if !self.confirming_exit {
            let paths = gracil_windows::copied_paths();
            self.look_through(paths, None, self.settings.always, cx);
        }
    }

    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        if !self.confirming_exit {
            self.pause(!self.paused, cx);
        }
    }

    /// Saves every result that waits, the ones counted on the button that was pressed.
    pub fn choose_all(&mut self, choice: Choice, cx: &mut Context<Self>) {
        for &id in self.pending_for(choice).iter() {
            self.choose(id, choice, cx);
        }
    }

    /// Where a file is now: the result, once it is in place, or the original.
    pub fn where_is(&self, id: JobId) -> Option<&Path> {
        match self.outcomes.get(&id) {
            Some(Outcome::Placed { path, .. }) => Some(path),
            _ => self.queue.get(id).map(|job| job.path.as_path()),
        }
    }

    /// What the result put in place is called.
    pub fn saved_name(&self, id: JobId) -> Option<String> {
        let Some(Outcome::Placed { path, .. }) = self.outcomes.get(&id) else {
            return None;
        };
        Some(path.file_name()?.to_string_lossy().into_owned())
    }

    /// Shows a file in its folder. Finding it can take a while where the drive is slow, so it
    /// happens away from the window.
    pub fn show_in_folder(&mut self, id: JobId, cx: &mut Context<Self>) {
        let Some(path) = self.where_is(id).map(Path::to_owned) else {
            return;
        };
        self.folder_problem = None;
        let showing = cx
            .background_executor()
            .spawn(async move { gracil_windows::show_in_folder(&path) });
        cx.spawn(async move |this, cx| {
            if let Err(error) = showing.await {
                warn!(%error, "could not show a file in its folder");
                let _ = this.update(cx, |this, cx| {
                    this.act(cx, |this, _| this.folder_problem = Some(id));
                });
            }
        })
        .detach();
    }

    /// Lets go of the files left unfinished; they stay as they are.
    pub fn forget_unfinished(&mut self) {
        self.offered.clear();
    }

    pub fn keep_working(&mut self) {
        self.confirming_exit = false;
    }

    /// What Exit would stop, in words.
    pub fn exit_explanation(&self) -> String {
        self.text.exit_explanation(
            self.being_worked_on(),
            self.waiting_to_compress(),
            self.waiting_count(),
            self.gathering > 0,
        )
    }

    /// The main window's title: how the work goes, as beside the tray icon.
    pub fn title(&self) -> String {
        self.look().1
    }
}
