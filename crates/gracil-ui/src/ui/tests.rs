//! Both windows drawn off the screen with the real letters and the real renderer: what must
//! always hold of them, and pictures of every moment to look at.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, AppContext as _, Entity, ExternalPaths, FileDropEvent, Modifiers, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    Size, TestAppContext, point, px, size,
};
use gracil_core::job::JobEvent;

use gracil_core::queue::JobId;
use gracil_windows::TaskbarProgress;

use super::picture::Pictures;
use super::scene::{Moment as Saying, Notice, Scene};
use super::theme::{Palette, Theme};
use super::{MainWindow, MiniWindow, controls, larger_by, mini_size, theme};
use crate::app::Gracil;
use crate::settings::Settings;
use crate::text::{Language, Text};
use crate::unfinished::Unfinished;
use crate::work::{Choice, Failure, Outcome, Sizes};

const MAIN: Size<Pixels> = size(px(440.0), px(480.0));
const FRAME: Duration = Duration::from_millis(8);

const NAMES: [&str; 8] = [
    "Atardecer en la playa.mov",
    "Vacaciones de verano con toda la familia en San Miguel de Allende y Guanajuato (última \
     noche, versión completa) 2026.mov",
    "Cumpleaños de Sofía.mp4",
    "Montañas.jpg",
    "Captura de pantalla.png",
    "Entrevista.mp4",
    "Retrato.jpg",
    "Concierto.mkv",
];

/// The names in the pictures the README shows (`scripts/readme-images.ps1`).
const ENGLISH_NAMES: [&str; 8] = [
    "Sunset at the beach.mov",
    "Summer holidays.jpg",
    "Family trip.jpg",
    "Mountains.jpg",
    "Lake in autumn.png",
    "Desert road.jpg",
    "Garden.jpg",
    "Night sky.jpg",
];

/// Spanish, whatever language Windows is in, unless `GRACIL_LANGUAGE` is `en`.
fn language() -> Language {
    match std::env::var("GRACIL_LANGUAGE").as_deref() {
        Ok("en") => Language::English,
        _ => Language::Spanish,
    }
}

/// A window with a Gracil of its own, apart from Windows and from any file.
struct Stand {
    cx: TestAppContext,
    window: AnyWindowHandle,
    gracil: Entity<Gracil>,
}

impl Stand {
    fn new(mini: bool, palette: Palette, scale: f32, always: Option<Choice>) -> Self {
        let cx = TestAppContext::builder()
            .with_text_system(gpui_platform::current_text_system())
            .with_renderer_factory(gpui_platform::current_headless_renderer)
            .build();
        let gracil = cx.update(|cx| {
            cx.set_global(Theme::new(palette, false));
            cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
            controls::bind_keys(cx);
            let settings = Settings {
                always,
                ..Settings::default()
            };
            cx.new(|_| Gracil::new(Text::get(language()), settings))
        });
        let shown = gracil.clone();
        let text = cx.update(|cx| theme::text_scale(cx));
        let window: AnyWindowHandle = if mini {
            cx.open_headless_window(mini_size(text), |window, cx| {
                cx.new(|cx| MiniWindow::new(shown, window, cx))
            })
            .unwrap()
            .into()
        } else {
            cx.open_headless_window(MAIN + larger_by(text), |window, cx| {
                cx.new(|cx| MainWindow::new(shown, window, cx))
            })
            .unwrap()
            .into()
        };
        cx.platform()
            .window(window)
            .unwrap()
            .simulate_scale_factor_change(scale);
        let mut stand = Self { cx, window, gracil };
        stand.settle();
        stand
    }

    fn main() -> Self {
        Self::new(false, Palette::new(true, None), 1.0, Some(Choice::SaveCopy))
    }

    fn change<T>(&mut self, change: impl FnOnce(&mut Gracil) -> T) -> T {
        let mut done = None;
        self.gracil.update(&mut self.cx, |gracil, cx| {
            gracil.act(cx, |gracil, _| done = Some(change(gracil)));
            cx.notify();
        });
        done.unwrap()
    }

    fn see<T>(&mut self, see: impl FnOnce(&Gracil) -> T) -> T {
        self.gracil.read_with(&self.cx, |gracil, _| see(gracil))
    }

    fn add(&mut self, files: usize) -> Vec<JobId> {
        let ids = self.add_plain(files);
        self.show_pictures();
        ids
    }

    /// The first files get a picture each.
    fn show_pictures(&mut self) {
        let ids = self.see(|gracil| {
            gracil
                .queue
                .jobs()
                .iter()
                .map(|job| job.id)
                .collect::<Vec<_>>()
        });
        for (at, id) in ids.into_iter().take(24).enumerate() {
            let picture = sample(at);
            self.cx.update(|cx| Pictures::put(id, picture, cx));
        }
        self.change(|_| ());
    }

    /// Files with no picture of their own.
    fn add_plain(&mut self, files: usize) -> Vec<JobId> {
        self.change(|gracil| {
            let (names, photo) = match language() {
                Language::English => (ENGLISH_NAMES, "Photo"),
                Language::Spanish => (NAMES, "Foto"),
            };
            let name = |at: usize| match names.get(at) {
                Some(name) => (*name).to_owned(),
                None => format!("{photo} {at}.jpg"),
            };
            let from = gracil.queue.len();
            gracil
                .queue
                .add((from..from + files).map(|at| PathBuf::from(r"C:\Fotos").join(name(at))));
            gracil.queue.jobs()[from..]
                .iter()
                .map(|job| job.id)
                .collect::<Vec<_>>()
        })
    }

    fn compress(&mut self, id: JobId, fraction: f64) {
        self.change(|gracil| {
            for event in [JobEvent::Start, JobEvent::Ready, JobEvent::BeginCompressing] {
                gracil.queue.apply(id, event).unwrap();
            }
            gracil.queue.set_fraction(id, Some(fraction));
            gracil.runs_for_test(id, true);
        });
    }

    fn finish(&mut self, id: JobId, outcome: Outcome) {
        self.change(|gracil| {
            let failed = matches!(outcome, Outcome::Failed(_));
            let _ = gracil.queue.apply(id, JobEvent::BeginFinalizing);
            let end = if failed {
                JobEvent::Fail
            } else {
                JobEvent::Complete
            };
            gracil.queue.apply(id, end).unwrap();
            gracil.outcomes.insert(id, outcome);
            gracil.runs_for_test(id, false);
        });
    }

    fn input(&mut self, event: PlatformInput) {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.dispatch_event(event, cx);
            })
            .unwrap();
        self.frame();
    }

    fn point_at(&mut self, position: Point<Pixels>) {
        self.input(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: Modifiers::default(),
        }));
    }

    fn click(&mut self, position: Point<Pixels>, click_count: usize) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        // What only shows under the pointer comes up first.
        self.point_at(position);
        self.frame();
        self.input(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        }));
        self.input(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count,
        }));
    }

    fn frame(&mut self) {
        self.cx.advance_clock(FRAME);
        self.cx.run_until_parked_with_frame();
    }

    fn settle(&mut self) {
        for _ in 0..160 {
            self.frame();
        }
    }

    fn draws(&mut self) -> usize {
        self.cx.platform().window(self.window).unwrap().draw_count()
    }

    fn picture(&mut self) -> image::RgbaImage {
        let shot = self.cx.capture_screenshot(self.window).unwrap();
        let size = shot.size();
        image::RgbaImage::from_raw_bgra(size.width.into(), size.height.into(), shot.into_bytes())
            .unwrap()
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(self.window, keys);
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.cx.quit();
        self.cx.run_until_parked();
    }
}

/// The pictures in the folder `GRACIL_PICTURES`, or plain colors.
fn sample(at: usize) -> gracil_windows::Picture {
    if let Ok(folder) = std::env::var("GRACIL_PICTURES")
        && let Ok(picture) = image::open(PathBuf::from(folder).join(format!("{at}.png")))
    {
        let picture = picture.into_rgba8();
        let (width, height) = picture.dimensions();
        let mut bgra = picture.into_raw();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        return gracil_windows::Picture {
            width,
            height,
            bgra,
        };
    }
    let color = [
        90 + 13 * (at as u8 % 9),
        120,
        210 - 17 * (at as u8 % 9),
        255,
    ];
    gracil_windows::Picture {
        width: 192,
        height: 128,
        bgra: color.repeat(192 * 128),
    }
}

const SIZES: Sizes = Sizes {
    original: 128 << 20,
    compressed: 47 << 20,
};

fn copied() -> Outcome {
    Outcome::Placed {
        choice: Choice::SaveCopy,
        path: PathBuf::from(r"C:\Fotos\Gracil-Foto.jpg"),
        sizes: SIZES,
    }
}

fn ready() -> Outcome {
    Outcome::ready_for_test(PathBuf::from("x.tmp"), OsString::from("mp4"), SIZES)
}

#[test]
fn nothing_is_drawn_at_rest() {
    let mut stand = Stand::main();
    let still = |stand: &mut Stand, when: &str| {
        stand.settle();
        let before = stand.draws();
        stand.settle();
        assert_eq!(stand.draws(), before, "drew while {when}");
    };
    still(&mut stand, "empty");
    let ids = stand.add(8);
    stand.compress(ids[0], 0.4);
    still(&mut stand, "compressing with no news");
    stand.change(|gracil| gracil.show_list(None));
    still(&mut stand, "showing the list");
    for id in ids {
        if stand.see(|gracil| gracil.queue.get(id).unwrap().fraction.is_none()) {
            stand.compress(id, 0.9);
        }
        stand.finish(id, copied());
    }
    still(&mut stand, "finished");

    // The small window has no room for the files that wait, and must not keep trying.
    let mut stand = Stand::new(true, Palette::new(true, None), 1.0, Some(Choice::SaveCopy));
    working(&mut stand, 6, 1);
    still(&mut stand, "files wait in the mini-window");
}

/// The controls that can wait come with the pointer and leave with it, even while the work goes on
/// drawing the window.
#[test]
fn the_controls_leave_with_the_pointer() {
    for mini in [false, true] {
        let mut stand = Stand::new(mini, Palette::new(true, None), 1.0, Some(Choice::SaveCopy));
        working(&mut stand, 6, 1);
        stand.settle();
        let away = stand.picture();
        let inside = point(px(1.0), px(1.0));
        stand.point_at(inside);
        stand.settle();
        assert!(stand.picture() != away, "nothing came, mini: {mini}");
        stand.input(PlatformInput::MouseExited(MouseExitEvent {
            position: inside,
            pressed_button: None,
            modifiers: Modifiers::default(),
        }));
        stand.change(|_| {});
        stand.settle();
        assert!(stand.picture() == away, "something stayed, mini: {mini}");
    }
}

/// The keyboard goes past the rows in view, and the list follows it.
#[test]
fn the_list_follows_the_keyboard() {
    let mut stand = Stand::main();
    finished(&mut stand, 30, false);
    stand.change(|gracil| gracil.show_list(None));
    stand.settle();
    let top = |stand: &mut Stand| {
        let window = stand.window.downcast::<MainWindow>().unwrap();
        window
            .read_with(&stand.cx, |window, _| window.top_row())
            .unwrap()
    };
    assert_eq!(top(&mut stand), 0);
    for _ in 0..40 {
        stand.press("tab");
        stand.frame();
    }
    assert!(top(&mut stand) > 8, "stayed at row {}", top(&mut stand));
}

/// Whatever empties the list, the empty window has its own buttons in view.
#[test]
fn an_empty_list_is_never_open() {
    let mut stand = Stand::main();
    let ids = stand.add(2);
    stand.change(|gracil| gracil.show_list(None));
    stand.settle();
    for id in ids {
        stand.change(|gracil| gracil.remove(id));
    }
    assert!(!stand.see(|gracil| gracil.list_open));

    let ids = stand.add(3);
    stand.compress(ids[0], 0.3);
    stand.change(|gracil| gracil.show_list(None));
    stand.change(Gracil::stop);
    assert!(!stand.see(|gracil| gracil.list_open));
}

/// Files held over the window are looked through once let go, and never start carrying out the
/// results they pass over.
#[test]
fn files_are_dropped_over_the_results() {
    let mut stand = Stand::main();
    finished(&mut stand, 3, false);
    stand.settle();
    let paths = ExternalPaths(vec![PathBuf::from(r"C:\Fotos\Nueva.jpg")].into());
    let position = point(px(220.0), px(120.0));
    let over = |event| PlatformInput::FileDrop(event);
    stand.input(over(FileDropEvent::Entered { position, paths }));
    for step in 0..12 {
        let position = point(px(220.0 + f64::from(step) as f32), px(120.0));
        stand.input(over(FileDropEvent::Pending { position }));
    }
    assert!(!stand.see(|gracil| gracil.is_carrying() || gracil.pressed.is_some()));
    stand.input(over(FileDropEvent::Submit { position }));
    assert_eq!(stand.see(|gracil| gracil.gathering), 1);
}

#[test]
fn the_taskbar_button_follows_the_work() {
    let mut stand = Stand::main();
    let shown = |stand: &mut Stand| stand.see(Gracil::taskbar_progress);
    let ids = stand.add(1);
    assert_eq!(
        shown(&mut stand),
        TaskbarProgress::None,
        "nothing has started"
    );
    stand.compress(ids[0], 0.426);
    assert_eq!(shown(&mut stand), TaskbarProgress::Working(42));
    stand.change(|gracil| gracil.paused = true);
    assert_eq!(shown(&mut stand), TaskbarProgress::Paused(42));
    stand.change(|gracil| gracil.paused = false);
    stand.finish(ids[0], Outcome::Failed(Failure::Unreadable));
    assert_eq!(
        shown(&mut stand),
        TaskbarProgress::None,
        "done, whatever came of it"
    );
}

#[test]
fn space_resumes_and_escape_closes_the_list() {
    let mut stand = Stand::main();
    let ids = stand.add(2);
    stand.compress(ids[0], 0.4);
    stand.settle();
    stand.change(|gracil| gracil.paused = true);
    stand.settle();
    stand.press("space");
    assert!(!stand.see(|gracil| gracil.paused));
    stand.change(|gracil| gracil.show_list(None));
    stand.settle();
    stand.press("escape");
    assert!(!stand.see(|gracil| gracil.list_open));
}

#[test]
fn every_control_is_reached_with_the_keyboard() {
    let mut stand = Stand::main();
    // From the start: files, folders, and how to save.
    stand.press("tab tab tab enter");
    stand.settle();
    stand.press("left");
    assert_eq!(stand.see(Gracil::always), None, "one to the left: ask");
    stand.press("left");
    assert_eq!(stand.see(Gracil::always), Some(Choice::Replace));
}

/// The keyboard goes into the choice for new files as it opens, and back to it as it closes.
#[test]
fn the_keyboard_keeps_its_place_in_the_setting() {
    let mut stand = Stand::main();
    stand.press("tab tab tab enter");
    stand.settle();
    stand.press("left escape");
    stand.settle();
    assert_eq!(stand.see(Gracil::always), None);
    stand.press("enter");
    stand.settle();
    stand.press("left enter");
    assert_eq!(stand.see(Gracil::always), Some(Choice::Replace));
}

/// The second press of a double click must not choose for a file that has not been seen yet.
#[test]
fn a_double_click_chooses_for_one_file() {
    let mut stand = Stand::new(false, Palette::new(true, None), 1.0, None);
    let ids = stand.add(3);
    for id in &ids {
        stand.compress(*id, 0.9);
        stand.finish(*id, ready());
    }
    stand.settle();
    let position = point(px(160.0), px(354.0));
    let mut click = |click_count| {
        stand.click(position, click_count);
        // There is no result to put in place here: whichever was chosen for is taken as saved.
        stand.change(|gracil| {
            for id in &ids {
                let chosen = matches!(
                    gracil.outcomes.get(id),
                    Some(Outcome::Ready { placing, problem, .. }) if *placing || problem.is_some()
                );
                if chosen {
                    gracil.outcomes.insert(*id, copied());
                }
            }
        });
        for _ in 0..30 {
            stand.frame();
        }
        stand.see(|gracil| {
            let placed =
                |id: &&JobId| matches!(gracil.outcomes.get(id), Some(Outcome::Placed { .. }));
            ids.iter().filter(placed).count()
        })
    };
    assert_eq!(click(1), 1);
    assert_eq!(click(2), 1, "chose for the next one too");
    assert_eq!(click(3), 2, "a third press in a row was not heard");
}

/// The next row comes up under the pointer: the second press is not for it.
#[test]
fn a_double_click_removes_one_file() {
    let mut stand = Stand::main();
    stand.add(5);
    stand.change(|gracil| gracil.list_open = true);
    stand.settle();
    let left = |stand: &mut Stand| stand.see(|gracil| gracil.queue.len());
    // Wherever the first row and its button are.
    let mut place = None;
    for y in (130..300).step_by(8) {
        let at = point(px(406.0), px(y as f32));
        stand.click(at, 1);
        if left(&mut stand) == 4 {
            place = Some(at);
            break;
        }
    }
    let place = place.expect("no file could be removed");
    stand.click(place, 2);
    assert_eq!(left(&mut stand), 4, "removed the next one too");
    stand.click(place, 1);
    assert_eq!(left(&mut stand), 3);
}

/// Files that never started leave with the rest, once the list has folded away.
#[test]
fn clear_empties_a_list_that_waits() {
    let mut stand = Stand::main();
    stand.add(3);
    stand.change(|gracil| gracil.list_open = true);
    stand.settle();
    stand.click(point(px(388.0), px(109.0)), 1);
    stand.settle();
    assert_eq!(stand.see(|gracil| gracil.queue.len()), 0);
}

/// While the last file is being put in place it stays in the middle, on its way, and the line
/// closes around it.
#[test]
fn the_last_file_lands_before_the_end() {
    let mut stand = Stand::main();
    let ids = stand.add(3);
    for id in &ids[..2] {
        stand.compress(*id, 0.5);
        stand.finish(*id, copied());
        stand.settle();
    }
    stand.compress(ids[2], 0.9);
    stand.settle();
    let scene = |stand: &mut Stand| stand.see(Scene::of);
    stand.finish(ids[2], ready());
    stand.change(|gracil| gracil.lands_for_test(ids[2], Choice::SaveCopy));
    for _ in 0..40 {
        stand.frame();
        let now = scene(&mut stand);
        assert_eq!(now.moment, Saying::Working);
        assert_eq!(now.centre, Some(ids[2]));
        assert_eq!(now.big, "100%");
        assert_eq!(now.line, Some(1.0));
    }
    let weight = scene(&mut stand).weight;
    stand.change(|gracil| gracil.outcomes.insert(ids[2], copied()));
    let end = scene(&mut stand);
    assert_eq!(end.moment, Saying::Finished);
    assert_eq!(end.centre, Some(ids[2]));
    assert_eq!(end.weight, weight);
}

/// A file on a slower drive may land after those that came later: it is the one shown then.
#[test]
fn a_file_still_landing_is_the_one_shown() {
    let mut stand = Stand::main();
    let ids = stand.add(2);
    for id in &ids {
        stand.compress(*id, 0.9);
        stand.finish(*id, ready());
        stand.change(|gracil| gracil.lands_for_test(*id, Choice::SaveCopy));
    }
    stand.change(|gracil| gracil.outcomes.insert(ids[1], copied()));
    let now = stand.see(Scene::of);
    assert_eq!((now.moment, now.centre), (Saying::Working, Some(ids[0])));
}

/// Pressing the picture pauses, in the mini-window too.
#[test]
fn the_picture_pauses_in_the_mini_window() {
    let mut stand = Stand::new(true, Palette::new(true, None), 1.0, Some(Choice::SaveCopy));
    let ids = stand.add(2);
    stand.compress(ids[0], 0.4);
    stand.settle();
    stand.click(point(px(54.0), px(60.0)), 1);
    assert!(stand.see(|gracil| gracil.paused));
}

/// What was left unfinished can be carried on with whatever else there is to say.
#[test]
fn unfinished_files_stay_on_offer() {
    let mut stand = Stand::main();
    let file = |name: &str| Unfinished {
        path: PathBuf::from(name),
        choice: None,
    };
    stand.change(|gracil| {
        gracil.offered = vec![file("a.jpg"), file("b.jpg")];
        gracil.no_files_found = Some(1);
    });
    assert!(stand.see(|gracil| Scene::of(gracil).offers()));
}

/// With results waiting there is always a way to the list, even after stopping the rest.
#[test]
fn the_list_is_reached_while_choosing() {
    let mut stand = Stand::new(false, Palette::new(true, None), 1.0, None);
    let ids = stand.add(4);
    for id in &ids[..2] {
        stand.compress(*id, 0.9);
        stand.finish(*id, ready());
    }
    stand.change(Gracil::stop);
    let notice = stand.see(|gracil| Scene::of(gracil).notice);
    assert_eq!(notice, Some(Notice::Pending(2)));
}

#[test]
fn thousands_of_files_draw_as_fast_as_a_few() {
    let mut stand = Stand::main();
    let ids = stand.add(5_000);
    stand.compress(ids[0], 0.5);
    stand.change(|gracil| gracil.show_list(None));
    stand.settle();
    let asked = std::time::Instant::now();
    for step in 0..30 {
        stand.change(|gracil| {
            gracil
                .queue
                .set_fraction(ids[0], Some(0.5 + f64::from(step) / 100.0))
        });
        stand.frame();
    }
    // Far more than it takes even unoptimized, and far less than drawing every row would.
    assert!(
        asked.elapsed() < Duration::from_secs(6),
        "{:?}",
        asked.elapsed()
    );
}

/// `GRACIL_CAPTURES=<folder>` saves every moment, in every theme and at every scale.
#[test]
#[ignore = "saves pictures to look at"]
fn captures() {
    let folder = PathBuf::from(std::env::var("GRACIL_CAPTURES").unwrap());
    let contrast = Palette::contrasting(gracil_windows::Contrast {
        background: [0x20, 0x20, 0x20],
        text: [0xFF, 0xFF, 0xFF],
        highlight: [0x8E, 0xE3, 0xF0],
        highlight_text: [0x26, 0x3B, 0x50],
        disabled: [0xA6, 0xA6, 0xA6],
    });
    let themes = [
        ("claro", Palette::new(false, None)),
        ("oscuro", Palette::new(true, None)),
        ("contraste", contrast),
    ];
    let only = std::env::var("GRACIL_ONLY").unwrap_or_default();
    for (theme, palette) in themes {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            // The other scales are about sharpness, which one theme of each kind shows.
            if theme == "contraste" && scale != 1.0 {
                continue;
            }
            for (moment, prepare) in MOMENTS {
                let name = format!("{theme}-{}-{moment}", (scale * 100.0) as u32);
                if !name.contains(&only) {
                    continue;
                }
                let mini = moment.starts_with("mini");
                let always = (!moment.contains("elegir")).then_some(Choice::SaveCopy);
                let mut stand = Stand::new(mini, palette, scale, always);
                prepare(&mut stand);
                // With the controls that only show under the pointer.
                stand.point_at(point(px(1.0), px(1.0)));
                stand.settle();
                stand
                    .picture()
                    .save(folder.join(format!("{name}.png")))
                    .unwrap();
            }
        }
    }
}

type Moment = (&'static str, fn(&mut Stand));

const MOMENTS: [Moment; 14] = [
    ("1-vacia", |_| {}),
    ("2-comprimiendo", |stand| working(stand, 8, 3)),
    ("3-lista", |stand| {
        working(stand, 5_000, 4);
        stand.change(|gracil| gracil.show_list(None));
    }),
    ("4-pausa-larga", |stand| {
        let ids = stand.add(4);
        stand.compress(ids[1], 0.6);
        stand.compress(ids[0], 0.1);
        stand.finish(ids[0], Outcome::Failed(Failure::InUse));
        stand.change(|gracil| gracil.paused = true);
    }),
    ("5-elegir", |stand| {
        let ids = stand.add(1);
        stand.compress(ids[0], 0.9);
        stand.finish(ids[0], ready());
    }),
    ("6-final", |stand| finished(stand, 8, false)),
    ("7-final-con-error", |stand| {
        finished(stand, 6, true);
        stand.change(|gracil| gracil.show_list(None));
    }),
    ("8-final-uno", |stand| finished(stand, 1, false)),
    ("9-salir", |stand| {
        working(stand, 8, 3);
        stand.change(|gracil| gracil.confirming_exit = true);
    }),
    ("a-sin-miniatura", |stand| {
        let ids = stand.add_plain(3);
        stand.compress(ids[0], 0.4);
        stand.change(|gracil| gracil.show_list(None));
    }),
    ("mini-1-comprimiendo", |stand| working(stand, 4, 1)),
    ("mini-2-elegir", |stand| {
        let ids = stand.add(1);
        stand.compress(ids[0], 0.9);
        stand.finish(ids[0], ready());
    }),
    ("mini-3-final", |stand| finished(stand, 3, false)),
    ("mini-4-fallo", |stand| {
        let ids = stand.add(3);
        for id in &ids[..2] {
            stand.compress(*id, 0.9);
        }
        stand.finish(ids[0], Outcome::Failed(Failure::Unreadable));
        stand.finish(ids[1], copied());
        stand.change(|gracil| gracil.problem_in_mini = Some(ids[0]));
    }),
];

fn working(stand: &mut Stand, files: usize, done: usize) {
    let ids = stand.add(files);
    for id in &ids[..done] {
        stand.compress(*id, 0.9);
        stand.finish(*id, copied());
    }
    stand.compress(ids[done], 0.55);
}

fn finished(stand: &mut Stand, files: usize, amiss: bool) {
    working(stand, files, files - 1);
    let last = stand.see(|gracil| gracil.queue.jobs().last().unwrap().id);
    let outcome = if amiss {
        Outcome::Failed(Failure::Unreadable)
    } else {
        copied()
    };
    stand.finish(last, outcome);
}

/// Files done one after another faster than they can be seen: the place in the middle is never
/// left empty, and it never shows a file for less than an instant.
#[test]
fn the_middle_is_never_empty() {
    let mut stand = Stand::main();
    let ids = stand.add(8);
    stand.compress(ids[0], 0.2);
    stand.settle();
    let middle = |stand: &mut Stand| {
        let window = stand.window.downcast::<MainWindow>().unwrap();
        window
            .read_with(&stand.cx, |window, _| window.middle_is_taken())
            .unwrap()
    };
    for pair in ids.windows(2) {
        stand.finish(pair[0], copied());
        stand.compress(pair[1], 0.3);
        for frame in 0..23 {
            stand.frame();
            assert!(middle(&mut stand), "empty {frame} frames after a file");
        }
    }
    stand.finish(ids[7], copied());
    for frame in 0..200 {
        stand.frame();
        assert!(middle(&mut stand), "empty {frame} frames after the last");
    }
}

/// `GRACIL_CAPTURES=<folder>` saves every change of the window, a picture every 40 ms.
#[test]
#[ignore = "saves pictures to look at"]
fn films() {
    let folder = PathBuf::from(std::env::var("GRACIL_CAPTURES").unwrap());
    let only = std::env::var("GRACIL_ONLY").unwrap_or_default();
    for (theme, dark) in [("claro", false), ("oscuro", true)] {
        for (name, prepare, change) in FILMS {
            let name = format!("{theme}-{name}");
            if !name.contains(&only) {
                continue;
            }
            let mini = name.contains("mini");
            let mut stand = Stand::new(mini, Palette::new(dark, None), 1.0, Some(Choice::SaveCopy));
            prepare(&mut stand);
            // With the controls that only show under the pointer.
            stand.point_at(point(px(1.0), px(1.0)));
            stand.settle();
            let folder = folder.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            for at in 0..30 {
                change(&mut stand, at);
                stand
                    .picture()
                    .save(folder.join(format!("{:04}.png", at * 40)))
                    .unwrap();
                for _ in 0..5 {
                    stand.frame();
                }
            }
        }
    }
}

/// How the window stands before, and what happens at each picture.
type Film = (&'static str, fn(&mut Stand), fn(&mut Stand, usize));

const FILMS: [Film; 14] = [
    (
        "1-entran",
        |_| {},
        |stand, at| {
            if at == 1 {
                let ids = stand.add(8);
                stand.compress(ids[0], 0.02);
            }
        },
    ),
    ("2-siguiente", |stand| working(stand, 8, 3), next),
    (
        "3-abre-lista",
        |stand| working(stand, 8, 3),
        |stand, at| {
            if at == 1 {
                stand.change(|gracil| gracil.show_list(None));
            }
        },
    ),
    ("4-cierra-lista", list_shown, |stand, at| {
        if at == 1 {
            stand.press("escape");
        }
    }),
    (
        "5-se-arrepiente",
        |stand| working(stand, 8, 3),
        |stand, at| match at {
            1 => stand.change(|gracil| gracil.show_list(None)),
            5 => stand.press("escape"),
            9 => stand.change(|gracil| gracil.show_list(None)),
            _ => {}
        },
    ),
    ("6-termina", |stand| working(stand, 8, 7), last),
    (
        "7-lista-nueva",
        |stand| finished(stand, 8, false),
        |stand, at| {
            if at == 1 {
                stand.gracil.update(&mut stand.cx, |gracil, cx| {
                    gracil.act(cx, |gracil, cx| gracil.clear(true, cx));
                });
            }
        },
    ),
    (
        "8-guardar",
        |stand| working(stand, 8, 3),
        |stand, at| match at {
            1 => stand.press("shift-tab enter"),
            12 => stand.press("left"),
            20 => stand.press("escape"),
            _ => {}
        },
    ),
    (
        "9-pregunta-al-salir",
        |stand| working(stand, 8, 3),
        |stand, at| match at {
            1 => stand.change(|gracil| gracil.confirming_exit = true),
            14 => stand.change(Gracil::keep_working),
            _ => {}
        },
    ),
    (
        "a-eleccion",
        |stand| {
            let ids = stand.add(1);
            stand.compress(ids[0], 0.9);
        },
        |stand, at| match at {
            1 => {
                let id = stand.see(|gracil| gracil.queue.jobs()[0].id);
                stand.finish(id, ready());
            }
            15 => {
                let id = stand.see(|gracil| gracil.queue.jobs()[0].id);
                stand.change(|gracil| gracil.outcomes.insert(id, copied()));
            }
            _ => {}
        },
    ),
    (
        "b-vacia-desde-lista",
        |stand| {
            finished(stand, 8, true);
            stand.change(|gracil| gracil.show_list(None));
        },
        |stand, at| {
            if at == 1 {
                stand.gracil.update(&mut stand.cx, |gracil, cx| {
                    gracil.act(cx, Gracil::clear_open);
                });
            }
        },
    ),
    (
        "c-foto-tarda",
        |stand| {
            let ids = stand.add_plain(5);
            stand.compress(ids[0], 0.3);
        },
        |stand, at| {
            if at == 1 {
                stand.show_pictures();
            }
        },
    ),
    (
        "mini-entran",
        |_| {},
        |stand, at| {
            if at == 1 {
                let ids = stand.add(3);
                stand.compress(ids[0], 0.02);
            }
        },
    ),
    ("mini-termina", |stand| working(stand, 3, 2), last),
];

fn list_shown(stand: &mut Stand) {
    working(stand, 8, 3);
    stand.change(|gracil| gracil.show_list(None));
}

fn next(stand: &mut Stand, at: usize) {
    let ids = stand.see(|gracil| {
        gracil
            .queue
            .jobs()
            .iter()
            .map(|job| job.id)
            .collect::<Vec<_>>()
    });
    if at == 1 {
        stand.finish(ids[3], copied());
        stand.compress(ids[4], 0.05);
    }
}

fn last(stand: &mut Stand, at: usize) {
    if at == 1 {
        let last = stand.see(|gracil| gracil.queue.jobs().last().unwrap().id);
        stand.finish(last, copied());
    }
}

/// Clearing the open list folds it away with its files still in it, and only then empties it.
#[test]
fn the_open_list_folds_away_before_it_is_cleared() {
    let mut stand = Stand::main();
    finished(&mut stand, 3, false);
    stand.change(|gracil| gracil.show_list(None));
    stand.settle();
    let clear = |stand: &mut Stand| {
        stand.gracil.update(&mut stand.cx, |gracil, cx| {
            gracil.act(cx, Gracil::clear_open);
        });
    };
    clear(&mut stand);
    stand.frame();
    assert_eq!(stand.see(|gracil| gracil.queue.len()), 3);
    stand.settle();
    assert_eq!(stand.see(|gracil| gracil.queue.len()), 0);
    assert!(
        stand.see(|gracil| gracil.cleared.is_some()),
        "can be undone"
    );
}

/// A file done, taken off the list and brought back is still one file.
#[test]
fn a_file_brought_back_is_shown_once() {
    let mut stand = Stand::main();
    finished(&mut stand, 1, false);
    stand.settle();
    stand.gracil.update(&mut stand.cx, |gracil, cx| {
        gracil.act(cx, |gracil, cx| gracil.clear(false, cx));
        gracil.act(cx, Gracil::undo_clear);
    });
    assert_eq!(stand.see(|gracil| gracil.recent(3, None).len()), 1);
}

/// The window closed while the list folds away: it is cleared at once, and never later, with
/// other files in it.
#[test]
fn closing_the_window_ends_a_clear_under_way() {
    let mut stand = Stand::main();
    finished(&mut stand, 3, false);
    stand.change(|gracil| gracil.show_list(None));
    stand.settle();
    stand.gracil.update(&mut stand.cx, |gracil, cx| {
        gracil.act(cx, Gracil::clear_open);
        gracil.main_closed(cx);
    });
    assert_eq!(stand.see(|gracil| gracil.queue.len()), 0);
}

/// As many files as there were, but not the same ones, are never cleared.
#[test]
fn a_clear_under_way_never_takes_other_files() {
    let mut stand = Stand::main();
    let ids = stand.add(2);
    stand.gracil.update(&mut stand.cx, |gracil, cx| {
        gracil.act(cx, Gracil::clear_open);
        gracil.act(cx, |gracil, _| gracil.remove(ids[1]));
    });
    stand.add_plain(1);
    stand.gracil.update(&mut stand.cx, |gracil, cx| {
        gracil.act(cx, Gracil::list_folded);
    });
    assert_eq!(stand.see(|gracil| gracil.queue.len()), 2);
}
