//! What Gracil looks like: both windows, drawn from the app's state.
//!
//! The person's file is the interface. Its picture stands on a [`stage`], gets lighter as the work
//! goes on and moves over to the files already done; a [`scene`] says, from the app's state alone,
//! what is on the stage and in which words. The main window and the mini-window show the same
//! scene, each with a stage of its own.

mod controls;
mod files;
mod icons;
mod main_window;
mod mini_window;
mod picture;
mod scene;
mod spring;
mod stage;
pub mod theme;
mod words;

pub use main_window::{MainWindow, larger_by};
pub use mini_window::{MiniWindow, mini_size};

/// Sets up what both windows need, before the first one opens.
pub fn start(cx: &mut gpui::App) {
    theme::start(cx);
    controls::bind_keys(cx);
}

#[cfg(test)]
mod tests;
