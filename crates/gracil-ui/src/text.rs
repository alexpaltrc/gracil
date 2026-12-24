//! Every word the interface shows, in English and Spanish (ADR 0011).
//!
//! Gracil follows the Windows display language and has no language setting. Screens never spell
//! out text themselves; they ask [`Text`], so adding a language only touches this file.

use gracil_windows::TrayState;

use crate::app::Finished;
use crate::estimate::TimeLeft;
use crate::numbers::Numbers;
use crate::work::{Failure, Sizes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Spanish,
}

impl Language {
    /// The Windows display language. `GRACIL_LANGUAGE=en` or `es` overrides it during development.
    pub fn detect() -> Self {
        match std::env::var("GRACIL_LANGUAGE").as_deref() {
            Ok("es") => Self::Spanish,
            Ok("en") => Self::English,
            _ if gracil_windows::display_language_is_spanish() => Self::Spanish,
            _ => Self::English,
        }
    }
}

/// The interface's words in one language.
pub struct Text {
    pub release_to_add: &'static str,
    /// Folders from File Explorer are being looked through and nothing was found yet (ADR 0037).
    pub looking: &'static str,
    /// The same, once some files are on the list already.
    pub looking_for_more: &'static str,
    pub drop_files_here: &'static str,
    pub copies_beside_originals: &'static str,
    pub replace_on_intake: &'static str,
    pub ask_on_intake: &'static str,
    pub no_files_found: &'static str,
    pub add_to_batch: &'static str,
    pub add_folders_to_batch: &'static str,
    pub new_batch: &'static str,
    pub section_attention: &'static str,
    pub section_saved: &'static str,
    pub section_other: &'static str,
    pub review_files: &'static str,
    pub retry_files: fn(&str) -> String,
    pub view_files: &'static str,
    pub show_in_folder: &'static str,
    pub cannot_show_in_folder: &'static str,
    pub hide_files: &'static str,
    pub pending: &'static str,
    pub to_save: &'static str,
    pub drag_ring: fn(usize, &str) -> String,
    pub output_format: &'static str,
    pub automatic_replace: &'static str,
    pub explorer_integration: &'static str,
    pub close_default: &'static str,
    pub carry_on: &'static str,
    /// After Clear, for a few seconds: the list was cleared, and Undo puts it back.
    pub list_cleared: &'static str,
    pub new_batch_started: &'static str,
    pub undo: &'static str,
    pub replace: &'static str,
    pub save_copy: &'static str,
    pub replace_one: &'static str,
    pub replace_all: fn(&str) -> String,
    pub save_all_copies: fn(&str) -> String,
    pub clear: &'static str,
    pub remove_from_list: &'static str,
    pub getting_ready: &'static str,
    pub waiting: &'static str,
    pub ffmpeg_missing: &'static str,
    /// Gracil was opened from inside its zip, which has to be extracted first (ADR 0064).
    pub inside_zip: &'static str,
    pub compressing: &'static str,
    pub paused: &'static str,
    /// A laptop's battery is low: the file waits to be plugged in (ADR 0063).
    pub low_battery: &'static str,
    /// What the dial's bottom button does, shown in place of its square under the pointer.
    pub stop_all: &'static str,
    pub saving: &'static str,
    pub not_compressed: &'static str,
    /// A file already about as small as it gets (ADR 0029, ADR 0033).
    pub already_compressed: &'static str,
    pub cancelled: &'static str,
    pub replaced: &'static str,
    pub copy_saved: &'static str,
    pub replaced_the_original: &'static str,
    pub choose_files: &'static str,
    pub choose_folders: &'static str,
    pub media_filter: &'static str,
    pub all_files_filter: &'static str,
    pub open_gracil: &'static str,
    pub exit: &'static str,
    pub exit_question: &'static str,
    pub keep_working: &'static str,
    /// The tray menu's setting for Gracil in File Explorer's Send to (ADR 0058).
    pub explorer_menu: &'static str,
    /// The tray menu's setting for Gracil in File Explorer's main menu, which asks for an
    /// administrator's permission (ADR 0058).
    pub explorer_main_menu: &'static str,
    /// File Explorer's commands: for picked files, then for a folder's videos and images, its
    /// videos only and its images only.
    pub explorer_commands: [&'static str; 4],
    pub explorer_mini_window: &'static str,
    /// The tray menu's setting for starting with Windows (ADR 0054).
    pub start_with_windows: &'static str,
    /// "Always", before the pill that picks what to do with every finished file (ADR 0025).
    pub always: &'static str,
    /// The pill's three places: always replace, ask each time, always save a copy.
    pub always_choices: [&'static str; 3],
    /// The big line once everything is done, when nothing came out smaller and nothing failed.
    pub nothing_to_shrink: &'static str,
    /// The same, when nothing came out smaller and something failed.
    pub nothing_compressed: &'static str,
    pub interrupted: &'static str,
    review_needed: &'static str,
    pub done: &'static str,
    /// What the "Always" line is for, when the pointer rests on it.
    pub always_tip: &'static str,
    /// What the "×" on the unfinished-files line does.
    pub forget_unfinished: &'static str,
    /// A file that can't start because part of Gracil is missing.
    pub cannot_start: &'static str,
    /// The tray's tip and the window's title while the work is getting ready, before 1%.
    pub tray_getting_ready: &'static str,
    /// A file kept only online is being downloaded before it is got ready (ADR 0066).
    pub downloading: &'static str,
    /// The tray's tip and the window's title while it is.
    pub tray_downloading: &'static str,
    /// The tray's tip and the window's title while a laptop's low battery holds the work.
    pub tray_low_battery: &'static str,
    /// The tray's tip and the window's title once the list is done and nothing came out smaller.
    pub tray_done: &'static str,
    tray_review: &'static str,
    /// The tray's tip and the window's title while results wait for a choice and nothing runs.
    tray_waiting: fn(usize, &str) -> String,
    smaller: fn(u32) -> String,
    in_all: fn(&str, u32) -> String,
    copies_size: fn(&str) -> String,
    space_freed: fn(&str) -> String,
    /// The count, and the count written in the user's number format.
    compressing_files: fn(usize, &str) -> String,
    files_left: fn(usize, &str) -> String,
    unfinished: fn(usize, &str) -> String,
    ready: fn(usize, &str) -> String,
    compressed: fn(usize, &str) -> String,
    already: fn(usize, &str) -> String,
    failed: fn(usize, &str) -> String,
    saved_as: fn(&str) -> String,
    replaced_by: fn(&str) -> String,
    tray_tip: fn(TrayState) -> String,
    /// The time left by itself, for the tray's tip and the window's title, and after the count
    /// of files left, each with the time written in the user's number format (ADR 0069).
    time_left: fn(TimeLeft, &str) -> String,
    about: fn(TimeLeft, &str) -> String,
    /// What Exit stops: how many files are being worked on, how many wait, and how many results
    /// wait for a choice, each also written; and whether folders are still being looked through.
    exit_explanation: fn([usize; 3], [&str; 3], bool) -> String,
    failures: Failures,
}

struct Failures {
    no_video: &'static str,
    unreadable: &'static str,
    could_not_compress: &'static str,
    not_smaller: &'static str,
    as_small_as_it_gets: &'static str,
    could_not_save: &'static str,
    could_not_place: &'static str,
    name_taken: &'static str,
    in_use: &'static str,
    gone: &'static str,
    animated: &'static str,
    not_accepted: &'static str,
    hdr: &'static str,
    no_encoder: &'static str,
    no_room: &'static str,
    too_large: &'static str,
    changed: &'static str,
    read_only: &'static str,
}

impl Text {
    pub fn get(language: Language) -> &'static Self {
        match language {
            Language::English => &ENGLISH,
            Language::Spanish => &SPANISH,
        }
    }

    /// `smaller_by` is a share of the original, from 0 to 1.
    pub fn smaller(&self, smaller_by: f64) -> String {
        (self.smaller)(rounded_percent(smaller_by))
    }

    /// A file size the way File Explorer counts it, in KB, MB or GB: `78 MB`, `1.2 GB`.
    pub fn size(&self, bytes: u64) -> String {
        const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
        let mut value = (bytes as f64 / 1024.0).max(1.0);
        let mut unit = 0;
        while value >= 999.5 && unit < UNITS.len() - 1 {
            value /= 1024.0;
            unit += 1;
        }
        let number = if value < 9.95 && unit > 0 {
            Numbers::system().one_decimal(value)
        } else {
            Numbers::system().whole(value.round() as u64)
        };
        format!("{number} {}", UNITS[unit])
    }

    /// The size before and after: `120 MB → 78 MB`.
    pub fn change(&self, sizes: Sizes) -> String {
        format!(
            "{} → {}",
            self.size(sizes.original),
            self.size(sizes.compressed)
        )
    }

    /// The whole list together: `In all: 3.4 GB → 2.2 GB, 35% smaller`.
    pub fn in_all(&self, sizes: Sizes) -> String {
        (self.in_all)(&self.change(sizes), rounded_percent(sizes.smaller_by()))
    }

    /// The size of added copies and the space freed by replacements, when present.
    pub fn placed_sizes(&self, finished: &Finished) -> impl Iterator<Item = String> {
        [
            (finished.copies.original > 0)
                .then(|| (self.copies_size)(&self.size(finished.copies.compressed))),
            (finished.replacements.original > 0).then(|| {
                (self.space_freed)(
                    &self.size(finished.replacements.original - finished.replacements.compressed),
                )
            }),
        ]
        .into_iter()
        .flatten()
    }

    /// The drawer's short form: `−35%`.
    pub fn shrunk(&self, smaller_by: f64) -> String {
        format!("−{}%", rounded_percent(smaller_by))
    }

    /// Files on the list not finished yet.
    /// What the ring stands for while it shows the whole list (ADR 0034, item 13).
    pub fn compressing_files(&self, count: usize) -> String {
        (self.compressing_files)(count, &number(count))
    }

    pub fn files_left(&self, count: usize) -> String {
        (self.files_left)(count, &number(count))
    }

    /// The count of files left with about how long they take (ADR 0069): `12 to compress, about
    /// 20 min`.
    pub fn files_left_about(&self, count: usize, time: TimeLeft) -> String {
        format!(
            "{}, {}",
            self.files_left(count),
            (self.about)(time, &time_number(time))
        )
    }

    /// The tray's tip and the window's title while compressing, with about how long is left when
    /// that is known (ADR 0069): `Gracil · compressing 42% · about 20 min left`.
    pub fn tray_compressing(&self, done: f32, time: Option<TimeLeft>) -> String {
        let tip = self.tray_tip(TrayState::Processing(done));
        match time {
            Some(time) => format!("{tip} · {}", (self.time_left)(time, &time_number(time))),
            None => tip,
        }
    }

    /// Files left unfinished the last time Gracil closed.
    pub fn unfinished(&self, count: usize) -> String {
        (self.unfinished)(count, &number(count))
    }

    pub fn ready(&self, count: usize) -> String {
        (self.ready)(count, &number(count))
    }

    /// The big line once the whole list is done: how much room it saved, or, when nothing came
    /// out smaller, whether that is because nothing could be or because something went wrong.
    pub fn headline(&self, finished: &Finished, interrupted: bool) -> String {
        if finished.compressed > 0 && finished.failed > 0 {
            self.review_needed.to_owned()
        } else if finished.failed > 0 {
            self.nothing_compressed.to_owned()
        } else if interrupted {
            self.interrupted.to_owned()
        } else if finished.compressed > 0 {
            self.done.to_owned()
        } else {
            self.nothing_to_shrink.to_owned()
        }
    }

    /// How many files were saved, were already small, or need attention.
    pub fn summary(&self, finished: &Finished) -> String {
        [
            (finished.compressed, self.compressed),
            (finished.already, self.already),
            (finished.failed, self.failed),
        ]
        .into_iter()
        .filter(|&(count, _)| count > 0)
        .map(|(count, words)| words(count, &number(count)))
        .collect::<Vec<_>>()
        .join("  ·  ")
    }

    pub fn saved_as(&self, name: &str) -> String {
        (self.saved_as)(name)
    }

    pub fn replaced_by(&self, name: &str) -> String {
        (self.replaced_by)(name)
    }

    /// What the tray icon says when the pointer rests on it.
    pub fn tray_tip(&self, state: TrayState) -> String {
        (self.tray_tip)(state)
    }

    /// What Exit will do to the work in progress (spec §54.1): how many files being worked on
    /// stop, how many files waiting are kept for next time, how many results nobody chose for
    /// are let go, to be made again next time (ADR 0009, ADR 0042), and, when folders are still
    /// being looked through, that they are kept too (ADR 0066).
    pub fn exit_explanation(
        &self,
        stopping: usize,
        waiting: usize,
        unchosen: usize,
        looking: bool,
    ) -> String {
        let counts = [stopping, waiting, unchosen];
        let written = counts.map(number);
        (self.exit_explanation)(counts, [&written[0], &written[1], &written[2]], looking)
    }

    /// The tray's tip and the window's title while results wait for a choice and nothing else
    /// goes on: `Gracil · 2 files to save`.
    pub fn tray_waiting(&self, count: usize) -> String {
        (self.tray_waiting)(count, &number(count))
    }

    /// The tray's tip and the window's title once the whole list is done.
    pub fn tray_done(&self, finished: &Finished, interrupted: bool) -> String {
        let mut words = if finished.failed > 0 {
            self.tray_review.to_owned()
        } else if interrupted {
            format!("Gracil · {}", self.interrupted)
        } else if finished.compressed == 0 && finished.already > 0 {
            format!("Gracil · {}", self.section_other)
        } else {
            self.tray_done.to_owned()
        };
        for size in self.placed_sizes(finished) {
            words.push_str(" · ");
            words.push_str(&size);
        }
        words
    }

    /// Why something went wrong, as the "!" explains it.
    pub fn failure(&self, failure: Failure) -> &'static str {
        let failures = &self.failures;
        match failure {
            Failure::NoVideo => failures.no_video,
            Failure::Unreadable => failures.unreadable,
            Failure::CouldNotCompress => failures.could_not_compress,
            Failure::NotSmaller => failures.not_smaller,
            Failure::AsSmallAsItGets => failures.as_small_as_it_gets,
            Failure::CouldNotSave => failures.could_not_save,
            Failure::CouldNotPlace => failures.could_not_place,
            Failure::NameTaken => failures.name_taken,
            Failure::InUse => failures.in_use,
            Failure::Gone => failures.gone,
            Failure::Animated => failures.animated,
            Failure::NotAccepted => failures.not_accepted,
            Failure::Hdr => failures.hdr,
            Failure::NoEncoder => failures.no_encoder,
            Failure::NoRoom => failures.no_room,
            Failure::TooLarge => failures.too_large,
            Failure::Changed => failures.changed,
            Failure::ReadOnly => failures.read_only,
        }
    }
}

static ENGLISH: Text = Text {
    release_to_add: "Release to add",
    looking: "Looking for videos and images…",
    looking_for_more: "looking for more",
    drop_files_here: "Drop photos, videos or folders",
    copies_beside_originals: "Copies go next to the originals.",
    replace_on_intake: "Smaller files replace the originals.",
    ask_on_intake: "You decide how to save each result.",
    no_files_found: "No photos or videos found.",
    add_to_batch: "Add files",
    add_folders_to_batch: "Add folders",
    new_batch: "New batch",
    section_attention: "Needs attention",
    section_saved: "Saved",
    section_other: "Unchanged",
    review_files: "Review files",
    retry_files: |n| format!("Retry {n}"),
    view_files: "Show files",
    show_in_folder: "Show in folder",
    cannot_show_in_folder: "Couldn't find this file in its folder.",
    hide_files: "Hide files",
    pending: "Ready to save",
    to_save: "To save",
    drag_ring: |count, n| match count {
        1 => "Drag the ring to share the file".into(),
        _ => format!("Drag the ring to share {n} files"),
    },
    output_format: "Output format",
    automatic_replace: "Automatic replacement on",
    explorer_integration: "File Explorer integration",
    close_default: "Close",
    carry_on: "Resume",
    list_cleared: "List cleared",
    new_batch_started: "Ready for a new batch",
    undo: "Undo",
    replace: "Replace original",
    save_copy: "Save copy",
    replace_one: "Replace 1 original",
    replace_all: |n| format!("Replace {n} originals"),
    save_all_copies: |n| format!("Save {n} copies"),
    clear: "Clear list",
    remove_from_list: "Remove from list",
    getting_ready: "Getting ready",
    waiting: "Waiting",
    ffmpeg_missing: "Gracil is missing part of itself. Download Gracil again from where you got it",
    inside_zip: "Extract Gracil from its zip, then open it from the extracted folder",
    compressing: "Compressing",
    paused: "Paused",
    low_battery: "Low battery · waiting",
    stop_all: "Stop all",
    saving: "Saving",
    not_compressed: "Not compressed",
    already_compressed: "Size unchanged",
    cancelled: "Cancelled",
    replaced: "Replaced",
    copy_saved: "Copy saved",
    replaced_the_original: "Replaced the original",
    choose_files: "Choose files",
    choose_folders: "Choose folders",
    media_filter: "Videos and images",
    all_files_filter: "All files",
    smaller: |percent| format!("{percent}% smaller"),
    in_all: |change, percent| format!("In all: {change}, {percent}% smaller"),
    copies_size: |amount| format!("{amount} in copies"),
    space_freed: |amount| format!("{amount} freed"),
    compressing_files: |count, written| match count {
        1 => "Compressing 1 file".to_owned(),
        _ => format!("Compressing {written} files"),
    },
    files_left: |count, written| match count {
        0 => "No files left".to_owned(),
        1 => "1 to compress".to_owned(),
        _ => format!("{written} to compress"),
    },
    unfinished: |count, written| match count {
        1 => "1 unfinished file".to_owned(),
        _ => format!("{written} unfinished files"),
    },
    ready: |_, written| format!("{written} to save"),
    saved_as: |name| format!("Saved as {name}"),
    replaced_by: |name| format!("Replaced by {name}"),
    open_gracil: "Open Gracil",
    exit: "Exit",
    exit_question: "Exit Gracil?",
    keep_working: "Keep working",
    explorer_menu: "Show Gracil in Send to",
    explorer_main_menu: "Show Gracil in File Explorer's menu…",
    explorer_commands: [
        "Compress with Gracil",
        "Compress videos and images",
        "Compress videos only",
        "Compress images only",
    ],
    explorer_mini_window: "Show mini-window when compressing from File Explorer",
    start_with_windows: "Start with Windows",
    always: "New files",
    always_choices: ["Replace", "Ask", "Save copy"],
    nothing_to_shrink: "Sizes stayed the same",
    nothing_compressed: "Nothing was compressed",
    interrupted: "Batch stopped",
    review_needed: "Some files need review",
    done: "Done",
    always_tip: "Choose how to save the next files you add",
    forget_unfinished: "Don't continue with these files. They stay as they are",
    cannot_start: "Can't start",
    tray_getting_ready: "Gracil · getting ready",
    downloading: "Downloading",
    tray_downloading: "Gracil · downloading",
    tray_low_battery: "Gracil · low battery, waiting",
    tray_done: "Gracil · done",
    tray_review: "Gracil · files to review",
    tray_waiting: |count, written| match count {
        1 => "Gracil · 1 file to save".to_owned(),
        _ => format!("Gracil · {written} files to save"),
    },
    compressed: |count, written| match count {
        1 => "1 file saved".to_owned(),
        _ => format!("{written} files saved"),
    },
    already: |_, written| format!("{written} unchanged"),
    failed: |count, written| match count {
        1 => "1 needs attention".to_owned(),
        _ => format!("{written} need attention"),
    },
    tray_tip: |state| match state {
        TrayState::Idle => "Gracil".to_owned(),
        TrayState::Processing(done) => format!("Gracil · compressing {}", progress(done.into())),
        TrayState::Paused => "Gracil · paused".to_owned(),
        TrayState::Error => "Gracil · click to see what happened".to_owned(),
    },
    time_left: |time, written| match time {
        TimeLeft::Minutes(_) => format!("about {written} min left"),
        TimeLeft::Hours(_) => format!("about {written} h left"),
    },
    about: |time, written| match time {
        TimeLeft::Minutes(_) => format!("about {written} min"),
        TimeLeft::Hours(_) => format!("about {written} h"),
    },
    exit_explanation: |[stopping, waiting, unchosen],
                       [stopping_written, written, unchosen_written],
                       looking| {
        let mut parts = Vec::new();
        match unchosen {
            0 => {}
            1 => parts.push(
                "1 unsaved result will be discarded. Resume to compress it again."
                    .to_owned(),
            ),
            _ => parts.push(format!(
                "{unchosen_written} unsaved results will be discarded. Resume to compress them again."
            )),
        }
        match stopping {
            0 => {}
            1 => parts.push(
                "The file being compressed stops, and its original stays exactly as it was."
                    .to_owned(),
            ),
            _ => parts.push(format!(
                "The {stopping_written} files being compressed stop, and their originals stay \
                 exactly as they were."
            )),
        }
        match waiting {
            0 => {}
            1 => parts.push("1 file waiting is kept for next time.".to_owned()),
            _ => parts.push(format!("{written} files waiting are kept for next time.")),
        }
        if looking {
            parts.push("Folders still being looked through are kept for next time.".to_owned());
        }
        parts.join("\n")
    },
    failures: Failures {
        no_video: "Add a file that contains video.",
        unreadable: "Check that the file opens in another app, then retry.",
        could_not_compress: "The original is intact. Try again.",
        not_smaller: "This file couldn't be made smaller than the original, so it was left as it is",
        as_small_as_it_gets: "This file is already compressed about as much as it can be, so it was left as it is",
        could_not_save: "Check that you can save files in this folder, then retry.",
        could_not_place: "The compressed file couldn't be saved in this folder. Make sure files can be saved there, then choose again",
        name_taken: "A file with the new name is already here, so nothing was replaced. Save a copy instead",
        in_use: "Another program is using this file. Close it, then choose again",
        gone: "Find the file and add it from its current folder.",
        animated: "Export the animation as a video and add that video.",
        not_accepted: "Export this image as a PNG or JPEG and add it again.",
        hdr: "Export a version of this photo without HDR and add it again.",
        no_encoder: "Gracil is missing its photo tool. Download Gracil again from where you got it",
        no_room: "Free up space on this drive, then retry.",
        too_large: "Close other apps to free up memory, then retry.",
        changed: "This file changed while it was being compressed, so it was left as it is. Add it again to compress the new version",
        read_only: "This file is read-only, so it can't be replaced. Save a copy instead",
    },
};

static SPANISH: Text = Text {
    release_to_add: "Suelta para agregar",
    looking: "Buscando videos e imágenes…",
    looking_for_more: "buscando más",
    drop_files_here: "Suelta fotos, videos o carpetas",
    copies_beside_originals: "Las copias quedan junto a los originales.",
    replace_on_intake: "Los archivos más ligeros reemplazan a los originales.",
    ask_on_intake: "Tú eliges cómo guardar cada resultado.",
    no_files_found: "No encontré fotos ni videos.",
    add_to_batch: "Añadir archivos",
    add_folders_to_batch: "Añadir carpetas",
    new_batch: "Nuevo lote",
    section_attention: "Por revisar",
    section_saved: "Guardados",
    section_other: "Sin cambios",
    review_files: "Revisar archivos",
    retry_files: |n| format!("Reintentar {n}"),
    view_files: "Mostrar archivos",
    show_in_folder: "Mostrar en carpeta",
    cannot_show_in_folder: "No se pudo mostrar el archivo. Puede que se haya movido.",
    hide_files: "Ocultar archivos",
    pending: "Listo para guardar",
    to_save: "Por guardar",
    drag_ring: |count, n| match count {
        1 => "Arrastra el aro para compartir el archivo".into(),
        _ => format!("Arrastra el aro para compartir {n} archivos"),
    },
    output_format: "Formato de salida",
    automatic_replace: "Reemplazo automático activado",
    explorer_integration: "Integración con el Explorador",
    close_default: "Cerrar",
    carry_on: "Retomar",
    list_cleared: "Lista vaciada",
    new_batch_started: "Listo para otro lote",
    undo: "Deshacer",
    replace: "Reemplazar original",
    save_copy: "Guardar copia",
    replace_one: "Reemplazar 1 original",
    replace_all: |n| format!("Reemplazar {n} originales"),
    save_all_copies: |n| format!("Guardar {n} copias"),
    clear: "Vaciar lista",
    remove_from_list: "Quitar de la lista",
    getting_ready: "Preparando",
    waiting: "En espera",
    ffmpeg_missing: "A Gracil le falta una parte. Vuelve a descargarlo de donde lo obtuviste",
    inside_zip: "Extrae Gracil del ZIP y ábrelo desde la carpeta extraída",
    compressing: "Comprimiendo",
    paused: "En pausa",
    low_battery: "Batería baja · en espera",
    stop_all: "Detener todo",
    saving: "Guardando",
    not_compressed: "Sin comprimir",
    already_compressed: "Tamaño sin cambios",
    cancelled: "Cancelado",
    replaced: "Reemplazado",
    copy_saved: "Copia guardada",
    replaced_the_original: "Se reemplazó el original",
    choose_files: "Elegir archivos",
    choose_folders: "Elegir carpetas",
    media_filter: "Videos e imágenes",
    all_files_filter: "Todos los archivos",
    smaller: |percent| format!("{percent}% más pequeño"),
    in_all: |change, percent| format!("En total: {change}, {percent}% más pequeño"),
    copies_size: |amount| format!("{amount} en copias"),
    space_freed: |amount| format!("{amount} liberados"),
    files_left: |count, written| match count {
        0 => "No queda ningún archivo".to_owned(),
        1 => "1 por comprimir".to_owned(),
        _ => format!("{written} por comprimir"),
    },
    unfinished: |count, written| match count {
        1 => "1 archivo sin terminar".to_owned(),
        _ => format!("{written} archivos sin terminar"),
    },
    ready: |count, written| match count {
        1 => "1 por guardar".to_owned(),
        _ => format!("{written} por guardar"),
    },
    saved_as: |name| format!("Guardado como {name}"),
    replaced_by: |name| format!("Reemplazado por {name}"),
    open_gracil: "Abrir Gracil",
    exit: "Salir",
    exit_question: "¿Salir de Gracil?",
    keep_working: "Seguir trabajando",
    explorer_menu: "Mostrar Gracil en «Enviar a»",
    explorer_main_menu: "Mostrar Gracil en el menú del Explorador de archivos…",
    explorer_commands: [
        "Comprimir con Gracil",
        "Comprimir videos e imágenes",
        "Comprimir solo los videos",
        "Comprimir solo las imágenes",
    ],
    explorer_mini_window: "Mostrar miniventana al comprimir desde el Explorador de archivos",
    start_with_windows: "Iniciar con Windows",
    always: "Nuevos archivos",
    always_choices: ["Reemplazar", "Preguntar", "Guardar copia"],
    nothing_to_shrink: "Los archivos quedaron igual",
    nothing_compressed: "No se comprimió nada",
    interrupted: "Lote detenido",
    review_needed: "Hay archivos por revisar",
    done: "Listo",
    always_tip: "Elige cómo guardar los próximos archivos que añadas",
    forget_unfinished: "No continuar con estos archivos. Quedan como están",
    cannot_start: "No se puede iniciar",
    tray_getting_ready: "Gracil · preparando",
    downloading: "Descargando",
    tray_downloading: "Gracil · descargando",
    tray_low_battery: "Gracil · batería baja, en espera",
    tray_done: "Gracil · listo",
    tray_review: "Gracil · archivos por revisar",
    tray_waiting: |count, written| match count {
        1 => "Gracil · 1 archivo por guardar".to_owned(),
        _ => format!("Gracil · {written} archivos por guardar"),
    },
    compressed: |count, written| match count {
        1 => "1 archivo guardado".to_owned(),
        _ => format!("{written} archivos guardados"),
    },
    already: |_, written| format!("{written} sin cambios"),
    failed: |count, written| match count {
        1 => "1 requiere atención".to_owned(),
        _ => format!("{written} requieren atención"),
    },
    compressing_files: |count, written| match count {
        1 => "Comprimiendo 1 archivo".to_owned(),
        _ => format!("Comprimiendo {written} archivos"),
    },
    tray_tip: |state| match state {
        TrayState::Idle => "Gracil".to_owned(),
        TrayState::Processing(done) => format!("Gracil · comprimiendo {}", progress(done.into())),
        TrayState::Paused => "Gracil · en pausa".to_owned(),
        TrayState::Error => "Gracil · haz clic para ver qué pasó".to_owned(),
    },
    time_left: |time, written| match time {
        TimeLeft::Minutes(_) => format!("quedan unos {written} min"),
        TimeLeft::Hours(1) => "queda cerca de 1 h".to_owned(),
        TimeLeft::Hours(_) => format!("quedan unas {written} h"),
    },
    about: |time, written| match time {
        TimeLeft::Minutes(_) => format!("unos {written} min"),
        TimeLeft::Hours(1) => "cerca de 1 h".to_owned(),
        TimeLeft::Hours(_) => format!("unas {written} h"),
    },
    exit_explanation: |[stopping, waiting, unchosen],
                       [stopping_written, written, unchosen_written],
                       looking| {
        let mut parts = Vec::new();
        match unchosen {
            0 => {}
            1 => parts.push(
                "Se descartará 1 resultado sin guardar. Puedes volver a comprimirlo al retomar."
                    .to_owned(),
            ),
            _ => parts.push(format!(
                "Se descartarán {unchosen_written} resultados sin guardar. Puedes volver a comprimirlos al retomar."
            )),
        }
        match stopping {
            0 => {}
            1 => parts.push(
                "El archivo que se está comprimiendo se detiene, y su original queda exactamente \
                 como estaba."
                    .to_owned(),
            ),
            _ => parts.push(format!(
                "Los {stopping_written} archivos que se están comprimiendo se detienen, y sus \
                 originales quedan exactamente como estaban."
            )),
        }
        match waiting {
            0 => {}
            1 => parts.push("1 archivo en espera se guarda para la próxima vez.".to_owned()),
            _ => parts.push(format!(
                "{written} archivos en espera se guardan para la próxima vez."
            )),
        }
        if looking {
            parts.push(
                "Las carpetas que aún se están revisando se guardan para la próxima vez."
                    .to_owned(),
            );
        }
        parts.join("\n")
    },
    failures: Failures {
        no_video: "Agrega un archivo que contenga video.",
        unreadable: "Comprueba que el archivo abre en otra app y vuelve a intentarlo.",
        could_not_compress: "El original sigue intacto. Vuelve a intentarlo.",
        not_smaller: "Este archivo no se pudo hacer más pequeño que el original, así que se dejó como está",
        as_small_as_it_gets: "Este archivo ya está comprimido casi al máximo, así que se dejó como está",
        could_not_save: "Comprueba que puedes guardar archivos en esta carpeta y vuelve a intentarlo.",
        could_not_place: "El archivo comprimido no se pudo guardar en esta carpeta. Comprueba que se pueden guardar archivos ahí y vuelve a elegir",
        name_taken: "Ya hay aquí un archivo con el nombre nuevo, así que no se reemplazó nada. Guarda una copia en su lugar",
        in_use: "Otro programa está usando este archivo. Ciérralo y vuelve a elegir",
        gone: "Busca el archivo y agrégalo desde su carpeta actual.",
        animated: "Exporta la animación como video y agrega ese video.",
        not_accepted: "Exporta esta imagen como PNG o JPEG y vuelve a agregarla.",
        hdr: "Exporta una versión de esta foto sin HDR y vuelve a agregarla.",
        no_encoder: "A Gracil le falta su herramienta de fotos. Vuelve a descargarlo de donde lo obtuviste",
        no_room: "Libera espacio en este disco y vuelve a intentarlo.",
        too_large: "Cierra otras apps para liberar memoria y vuelve a intentarlo.",
        changed: "Este archivo cambió mientras se comprimía, así que se dejó como está. Vuelve a agregarlo para comprimir la versión nueva",
        read_only: "Este archivo es de solo lectura, así que no se puede reemplazar. Guarda una copia en su lugar",
    },
};

/// A count in the user's number format: `15,031`.
pub(crate) fn number(count: usize) -> String {
    Numbers::system().whole(count as u64)
}

/// The minutes or hours of a time left, in the user's number format.
fn time_number(time: TimeLeft) -> String {
    match time {
        TimeLeft::Minutes(count) | TimeLeft::Hours(count) => {
            Numbers::system().whole(u64::from(count))
        }
    }
}

/// A share from 0 to 1 rounded to a whole percentage, for how much smaller a file became.
fn rounded_percent(share: f64) -> u32 {
    (share * 100.0).round() as u32
}

/// How far the work has gone, from 0 to 1, as a whole percentage: `42%`. It rounds down, so
/// 100% only shows once the work is done.
pub fn progress(share: f64) -> String {
    format!("{}%", (share.clamp(0.0, 1.0) * 100.0).floor())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_says_exactly_what_stops() {
        let en = Text::get(Language::English);
        assert!(
            en.exit_explanation(1, 0, 0, false)
                .starts_with("The file being compressed stops")
        );
        assert!(!en.exit_explanation(1, 0, 0, false).contains("waiting"));
        assert_eq!(
            en.exit_explanation(0, 2, 0, false),
            "2 files waiting are kept for next time."
        );
        let es = Text::get(Language::Spanish);
        assert!(
            es.exit_explanation(1, 1, 0, false)
                .ends_with("1 archivo en espera se guarda para la próxima vez.")
        );
        assert!(
            es.exit_explanation(4, 0, 0, false)
                .starts_with("Los 4 archivos que se están comprimiendo se detienen")
        );
        assert_eq!(
            en.exit_explanation(0, 0, 1, false),
            "1 unsaved result will be discarded. Resume to compress it again."
        );
        assert_eq!(
            en.exit_explanation(0, 0, 2, false),
            "2 unsaved results will be discarded. Resume to compress them again."
        );
        assert_eq!(
            es.exit_explanation(0, 0, 1, false),
            "Se descartará 1 resultado sin guardar. Puedes volver a comprimirlo al retomar."
        );
        assert_eq!(
            es.exit_explanation(0, 0, 3, false),
            "Se descartarán 3 resultados sin guardar. Puedes volver a comprimirlos al retomar."
        );
        // Folders still being looked through are kept, with nothing else under way too.
        assert_eq!(
            en.exit_explanation(0, 0, 0, true),
            "Folders still being looked through are kept for next time."
        );
        assert!(
            es.exit_explanation(0, 1, 0, true).ends_with(
                "Las carpetas que aún se están revisando se guardan para la próxima vez."
            )
        );
    }

    #[test]
    fn quiet_states_have_words_for_the_tray_and_the_title() {
        let (en, es) = (Text::get(Language::English), Text::get(Language::Spanish));
        assert_eq!(en.tray_waiting(1), "Gracil · 1 file to save");
        assert_eq!(en.tray_waiting(3), "Gracil · 3 files to save");
        assert_eq!(es.tray_waiting(1), "Gracil · 1 archivo por guardar");
        assert_eq!(es.tray_waiting(2), "Gracil · 2 archivos por guardar");
        let finished = Finished {
            copies: Sizes {
                original: 100 * 1024 * 1024,
                compressed: 65 * 1024 * 1024,
            },
            replacements: Sizes {
                original: 300 * 1024 * 1024,
                compressed: 170 * 1024 * 1024,
            },
            compressed: 2,
            ..Finished::default()
        };
        assert_eq!(
            en.tray_done(&finished, false),
            "Gracil · done · 65 MB in copies · 130 MB freed"
        );
        assert_eq!(
            es.tray_done(&finished, false),
            "Gracil · listo · 65 MB en copias · 130 MB liberados"
        );
        let mixed = Finished {
            failed: 1,
            ..finished
        };
        assert_eq!(es.headline(&mixed, false), "Hay archivos por revisar");
        assert_eq!(
            es.tray_done(&mixed, false),
            "Gracil · archivos por revisar · 65 MB en copias · 130 MB liberados"
        );
        assert_eq!(en.tray_done(&Finished::default(), false), "Gracil · done");
        assert!(
            es.tray_done(&finished, true)
                .starts_with("Gracil · Lote detenido · ")
        );
    }

    #[test]
    fn the_tray_tip_says_how_far_along() {
        let en = Text::get(Language::English);
        assert_eq!(en.tray_tip(TrayState::Idle), "Gracil");
        assert_eq!(
            en.tray_tip(TrayState::Processing(0.429)),
            "Gracil · compressing 42%"
        );
    }

    #[test]
    fn the_time_left_reads_naturally() {
        let (en, es) = (Text::get(Language::English), Text::get(Language::Spanish));
        let twenty = Some(TimeLeft::Minutes(20));
        assert_eq!(
            en.tray_compressing(0.429, twenty),
            "Gracil · compressing 42% · about 20 min left"
        );
        assert_eq!(
            en.tray_compressing(0.429, Some(TimeLeft::Hours(1))),
            "Gracil · compressing 42% · about 1 h left"
        );
        assert_eq!(
            en.tray_compressing(0.429, Some(TimeLeft::Hours(2))),
            "Gracil · compressing 42% · about 2 h left"
        );
        assert_eq!(en.tray_compressing(0.429, None), "Gracil · compressing 42%");
        assert_eq!(
            es.tray_compressing(0.5, twenty),
            "Gracil · comprimiendo 50% · quedan unos 20 min"
        );
        assert_eq!(
            es.tray_compressing(0.5, Some(TimeLeft::Hours(1))),
            "Gracil · comprimiendo 50% · queda cerca de 1 h"
        );
        assert_eq!(
            es.tray_compressing(0.5, Some(TimeLeft::Hours(2))),
            "Gracil · comprimiendo 50% · quedan unas 2 h"
        );
        assert_eq!(
            en.files_left_about(12, TimeLeft::Minutes(20)),
            "12 to compress, about 20 min"
        );
        assert_eq!(
            en.files_left_about(1, TimeLeft::Hours(1)),
            "1 to compress, about 1 h"
        );
        assert_eq!(
            es.files_left_about(12, TimeLeft::Minutes(5)),
            "12 por comprimir, unos 5 min"
        );
        assert_eq!(
            es.files_left_about(1, TimeLeft::Hours(1)),
            "1 por comprimir, cerca de 1 h"
        );
        assert_eq!(
            es.files_left_about(1_500, TimeLeft::Hours(3)),
            "1,500 por comprimir, unas 3 h"
        );
    }

    #[test]
    fn counts_agree_with_their_number() {
        let (en, es) = (Text::get(Language::English), Text::get(Language::Spanish));
        assert_eq!(en.files_left(0), "No files left");
        assert_eq!(en.files_left(1), "1 to compress");
        assert_eq!(en.files_left(3), "3 to compress");
        assert_eq!(en.compressing_files(24), "Compressing 24 files");
        assert_eq!(es.compressing_files(1), "Comprimiendo 1 archivo");
        assert_eq!(es.unfinished(1), "1 archivo sin terminar");
        assert_eq!(en.unfinished(2), "2 unfinished files");
        assert_eq!(es.ready(1), "1 por guardar");
        assert_eq!(es.ready(2), "2 por guardar");
        assert_eq!(es.files_left(0), "No queda ningún archivo");
        assert_eq!(
            es.files_left(15_031),
            "15,031 por comprimir",
            "in the number format of Windows"
        );
    }

    #[test]
    fn a_finished_list_says_how_it_went() {
        let (en, es) = (Text::get(Language::English), Text::get(Language::Spanish));
        let finished = Finished {
            copies: Sizes {
                original: 100 * 1024 * 1024,
                compressed: 65 * 1024 * 1024,
            },
            replacements: Sizes {
                original: 300 * 1024 * 1024,
                compressed: 170 * 1024 * 1024,
            },
            compressed: 22,
            already: 4,
            failed: 0,
        };
        assert_eq!(es.headline(&finished, false), "Listo");
        assert_eq!(es.headline(&finished, true), "Lote detenido");
        assert_eq!(
            es.summary(&finished),
            "22 archivos guardados  ·  4 sin cambios"
        );
        let nothing_smaller = Finished {
            already: 1,
            failed: 1_204,
            ..Finished::default()
        };
        assert_eq!(
            en.headline(&nothing_smaller, false),
            "Nothing was compressed"
        );
        assert_eq!(
            en.summary(&nothing_smaller),
            "1 unchanged  ·  1,204 need attention"
        );
        let already = Finished {
            already: 3,
            ..Finished::default()
        };
        assert_eq!(es.headline(&already, false), "Los archivos quedaron igual");
        assert_eq!(es.tray_done(&already, false), "Gracil · Sin cambios");
    }

    #[test]
    fn percentages_are_whole_numbers() {
        let es = Text::get(Language::Spanish);
        assert_eq!(es.smaller(0.756), "76% más pequeño");
        assert_eq!(Text::get(Language::English).smaller(0.004), "0% smaller");
    }

    #[test]
    fn sizes_read_like_file_explorer() {
        let (en, es) = (Text::get(Language::English), Text::get(Language::Spanish));
        assert_eq!(en.size(300), "1 KB");
        assert_eq!(en.size(78 * 1024 * 1024), "78 MB");
        assert_eq!(en.size(1_288_490_189), "1.2 GB");
        assert_eq!(en.size(5_000 * 1024 * 1024 * 1024), "4.9 TB");
        assert_eq!(en.size(1023 * 1024), "1.0 MB", "never 1023 KB");
        let sizes = Sizes {
            original: 100 * 1024 * 1024,
            compressed: 65 * 1024 * 1024,
        };
        assert_eq!(en.change(sizes), "100 MB → 65 MB");
        assert_eq!(en.in_all(sizes), "In all: 100 MB → 65 MB, 35% smaller");
        assert_eq!(es.shrunk(sizes.smaller_by()), "−35%");
    }
}
