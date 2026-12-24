//! What the person asks for from a window, a button or a key.
//!
//! While leaving is being asked about, only the answer counts: nothing here does anything.

use super::*;

impl Gracil {
    /// Asks for files, which join the list with the choice that was set when they were asked for.
    pub fn choose_files(&mut self, cx: &mut Context<Self>) {
        self.pick(list::choose_files(self.text), cx);
    }

    pub fn choose_folders(&mut self, cx: &mut Context<Self>) {
        self.pick(list::choose_folders(self.text), cx);
    }

    fn pick(
        &mut self,
        picking: impl Future<Output = Vec<PathBuf>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.confirming_exit {
            return;
        }
        let always = self.settings.always;
        cx.spawn(async move |this, cx| {
            let paths = picking.await;
            let _ = this.update(cx, |this, cx| {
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

    /// Shows a file in its folder: the result, once it is in place, or the original.
    pub fn show_in_folder(&mut self, id: JobId) {
        let path = match self.outcomes.get(&id) {
            Some(Outcome::Placed { path, .. }) => Some(path.clone()),
            _ => self.queue.get(id).map(|job| job.path.clone()),
        };
        let Some(path) = path else { return };
        self.folder_problem = match gracil_windows::show_in_folder(&path) {
            Ok(()) => None,
            Err(error) => {
                warn!(%error, "could not show a file in its folder");
                Some(id)
            }
        };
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
