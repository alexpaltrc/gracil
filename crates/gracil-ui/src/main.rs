//! Gracil: compress videos without thinking about it.

// Always a windowed app, never a console window, even in development builds, so what is tested
// is what users see. Logs and panics go to the log files instead (see `logging`).
#![windows_subsystem = "windows"]

mod app;
mod data;
mod estimate;
mod explorer;
mod hints;
mod logging;
mod numbers;
mod outside;
mod pace;
mod place;
mod request;
mod settings;
mod text;
mod ui;
mod unfinished;
mod work;

use app::Gracil;
use gpui::{AppContext, Entity, Global, QuitMode};
use gracil_windows::Forwarded;
use outside::Outside;
use request::Request;
use text::{Language, Text};
use tracing::{info, warn};

fn main() {
    // Started as an administrator to write or remove File Explorer's main menu (ADR 0058): that
    // is all, with no window and no claim on the running Gracil.
    let mut arguments = std::env::args_os().skip(1);
    if let (Some(flag), None) = (arguments.next(), arguments.next()) {
        for (asked, on) in [
            (place::ADD_MAIN_MENU, true),
            (place::REMOVE_MAIN_MENU, false),
        ] {
            if flag == asked {
                logging::init();
                let written = place::write_main_menu(on);
                logging::finish();
                std::process::exit(if written { 0 } else { 1 });
            }
        }
    }

    let request = Request::parse(std::env::args_os().skip(1));

    // One Gracil per session: a later launch hands its request over and leaves (ADR 0019). It
    // does so before opening the diary, which only the running Gracil writes, so handing over is
    // as quick as it can be (ADR 0066).
    match gracil_windows::claim() {
        Ok(true) => listen(),
        Ok(false) => match gracil_windows::forward(&request.to_arguments()) {
            Ok(Forwarded::Sent) => return,
            // It was closing: this is the Gracil now, and does what was asked.
            Ok(Forwarded::Claimed) => listen(),
            // The running Gracil doesn't answer; do the work here rather than lose it.
            Err(error) => {
                logging::init();
                warn!(%error, "the running Gracil didn't answer; working alone");
            }
        },
        Err(error) => {
            logging::init();
            warn!(%error, "could not check for a running Gracil");
        }
    }

    info!(version = gracil_core::VERSION, "Gracil started");
    // FFmpeg must never outlive Gracil, even if Gracil is killed (ADR 0018).
    if let Err(error) = gracil_windows::end_children_with_this_process() {
        warn!(%error, "FFmpeg may outlive a sudden close");
    }
    // Each tool and image thread is put in the background and kept low in memory as it starts
    // (ADR 0063).
    gracil_core::share::set_host(gracil_core::share::Host {
        tool_started: gracil_windows::quiet_tool,
        worker_started: gracil_windows::work_in_background,
        free_memory: gracil_windows::free_memory,
    });
    // Compressing runs below other programs; the window, drawn on this thread, does not (ADR 0040).
    gracil_windows::work_quietly();
    // While the computer sleeps, the work rests, and what sleep cut short is tried again
    // (ADR 0063).
    if let Err(error) = gracil_windows::on_sleep(pace::sleeping) {
        warn!(%error, "Gracil won't know when the computer sleeps");
    }
    // Too hot, and everything waits for the computer to cool down (ADR 0043).
    pace::watch(|breath| outside::send(Outside::Breath(breath)));
    outside::ask(request);

    // Gracil lives next to the clock, so it goes on with no window open and only leaves by itself.
    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx| {
            ui::start(cx);
            let text = Text::get(Language::detect());
            let gracil = cx.new(|cx| Gracil::start(text, cx));
            cx.on_text_scale_factor_change({
                let gracil = gracil.clone();
                move |cx| gracil.update(cx, Gracil::text_resized)
            })
            .detach();
            cx.set_global(Running(gracil));
        });
    logging::finish();
}

/// Keeps Gracil going while no window is open.
struct Running(#[expect(dead_code, reason = "held, not read")] Entity<Gracil>);

impl Global for Running {}

/// Opens the diary and takes what later launches ask for, as the one Gracil of the session.
fn listen() {
    logging::init();
    let serving = gracil_windows::serve(|arguments| outside::ask(Request::parse(arguments)));
    if let Err(error) = serving {
        warn!(%error, "later launches can't reach this Gracil");
    }
}
