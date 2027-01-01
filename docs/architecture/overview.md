# Architecture overview

Gracil is one Rust process (`gracil.exe`) that owns a job scheduler and drives external `ffmpeg.exe`
/ `ffprobe.exe` and `cjpegli.exe` processes. File Explorer reaches it through plain commands that
start `gracil.exe`; no Gracil code runs inside `explorer.exe` (ADR 0058).

```
 File Explorer: Send to, main menu ──(--explorer)──────┐
                                                       │ named pipe (paths + action)
 2nd launch of gracil.exe ─────────────────────────────┤
                                                       ▼
 ┌──────────────────────── gracil.exe ─────────────────────────┐
 │ gracil-ui        GPUI app: windows, tray, scheduler, pace    │
 │ gracil-windows   mutex, pipe server, tray, suspend, replace  │
 │ gracil-core      jobs, probe, search, encode, images, finish │
 └───────────────────────────────┬─────────────────────────────┘
                                 │ std::process::Command (no shell)
          ffmpeg.exe / ffprobe.exe / cjpegli.exe (installed beside gracil.exe)
```

## Crates

| Crate | Kind | Responsibility | Introduced |
|---|---|---|---|
| `gracil-core` | lib | Job state model and the list (`queue`), output naming, FFprobe inspection, capability detection, the quality search, FFmpeg argument construction, progress parsing, image compression, output validation, leftovers. No UI dependency. Its `testing` module, behind the `test-support` feature, gives every crate's tests their temporary folders. | M0 |
| `gracil-windows` | lib | Everything that needs Windows itself (`windows-sys`): single-instance mutex, named-pipe IPC, process suspend/resume, `ReplaceFileW`, the tray, the progress on the taskbar button, taskbar geometry, colors and accessibility settings, temperature, idleness, power and processor limits, the pictures File Explorer shows of files, the window's icon, File Explorer's Send to shortcut and main menu (the `windows` crate for the few COM calls). The only crate allowed `unsafe`. | M4/M5 |
| `gracil-ui` | bin `gracil` | GPUI application (ADR 0095): main window, mini-window, settings, the scheduler and its pace, wiring core ↔ Windows layer. | M2 |

Crates are created when they get real content, not ahead of time.

## Key flows

**Compression.** A job is a lightweight record (path, state, progress) kept in
`gracil_core::queue`. The scheduler, in `gracil-ui` (`app/scheduler.rs`, ADR 0040), compresses one
video at a time while the next one is got ready, and images beside it. A video: probe → measure
its quality level (below) → plan the streams → spawn FFmpeg writing to a reserved temporary
sibling (`<name>.gracil-<id>.part`) → parse `-progress pipe:1` (Pause suspends FFmpeg's threads
through `gracil_windows::set_suspended`, ADR 0013) → validate the output with FFprobe (HEVC, same
duration) → finalize. An image goes through `gracil_core::images`: a PNG stays a PNG, the rest
becomes a JPEG written by jpegli (or a PNG when it has transparency), scored against the original
(ADR 0034, ADR 0078); its intermediate files are short-lived `gracil-image-…` files in Windows'
temporary folder. A result that is not
smaller than the original is discarded (spec §40.1).

**Pace.** `pace.rs` decides how much runs at once (ADR 0040): images at once from the processor's
threads, whether the person is using the computer and the memory free. A thread reads the
computer once a second, a *breath* (ADR 0045, ADR 0046): its warmth, whether it is idle and
whether it saves energy. While warm, fewer images run and each breath starts with a short rest,
longer the warmer it is (ADR 0043). Windows itself holds Gracil to part of the processor, less
while the computer is in use or on battery (ADR 0049). The scheduler tells `pace::working` what
is going on (`Activity`), so the computer is read every second only while files are worked on,
the battery alone while files wait, and nothing otherwise, and only the card of the encoder in use
is watched (ADR 0063). `pace::sleeping`, called from Windows' suspend/resume notification, rests
the work around sleep and lets `gracil_core::share::sleeps` retry the step sleep cut short. The
core reaches Windows only through `share::set_host` (tools started, image threads, free memory),
so it stays free of Windows code.

**Leftovers.** Every `.part` and parked `.bak` a process creates is written down in its own
ledger in the data folder's `temporary\`, held open exclusively while the process runs. At
startup, before the engine starts, `gracil_core::leftovers::sweep` settles the ledgers no running
process holds: temporary files are deleted, a parked original goes back if its place is empty,
and anything on an absent drive or in use waits for the next start (ADR 0017). Gracil puts itself
in a kill-on-close job object at startup, so FFmpeg never outlives it (ADR 0018); each tool also
joins a job nested inside it that holds the tools alone to their memory limit (ADR 0063).

**Finding FFmpeg.** At startup, in the background (`gracil_core::toolchain`): the `ffmpeg` folder
beside `gracil.exe`, else an FFmpeg on `PATH`, which is what a development build uses; either
needs `ffprobe.exe` beside it and the `libx265` encoder. `cjpegli.exe` is found beside
`gracil.exe`, or, in a development build, where `scripts/build-jpegli.ps1` builds it in `target`.
Nothing is ever downloaded (ADR 0050, ADR 0053).

**Choosing how to encode.** Capabilities are detected once per process: `ffmpeg -encoders` must list
a card encoder (`hevc_nvenc`, then `hevc_qsv`, then `hevc_amf`), then a sub-second test encode must
succeed; the first encoder that passes is used, with its richest settings tier that passes (ADR
0052). Before encoding, `gracil_core::search` measures short samples with VMAF to pick the video's
quality level and predict its size (ADR 0028, ADR 0029); a video already compressed too hard to
shrink that way is searched again at a slightly lower quality target (ADR 0033). The search
measures as few levels as it can: it steps by how fast the score falls, jumps where the size
may stop being too big, and tells first, from one encode without the measure, whether anything
can be small enough (ADR 0067).
`gracil_core::standard` decides frame rate (to 30) and audio conversion; the picture size is never
changed. Each job then walks a ladder of attempts, from fastest to most forgiving: NVENC with CUDA
decoding → NVENC with software decoding → NVENC keeping only essential streams → `libx265` keeping
only essential streams (Quick Sync and AMF: the card decoding too where its one-frame test passed,
ADR 0065, then the card with software decoding, full then essential, then `libx265` essential;
without a card: `libx265` full, then essential). See
[`../development/ffmpeg.md`](../development/ffmpeg.md).

**The window.** `gracil-ui` is a GPUI application with one entity, `Gracil` (`app/`), that holds the
state and does everything: the list (`list`), the scheduler (`scheduler`), what is shown about the
list (`summary`), what the person asks for (`commands`), the windows and the tray (`windows`),
leaving (`leaving`). Both windows are views that observe it (`ui/main_window`, `ui/mini_window`).

What is on screen is worked out in three steps, so it can be tested without a window. `ui/scene`
turns the state into a `Scene`: which file is in the middle, which wait and which are done, how far
the line goes and every word. `ui/stage` keeps one object per picture and sends it to its place in
the new scene on springs (`ui/spring`), so a picture always goes from where it is to where it
belongs, also when it changes its mind halfway; `ui/words` lets the old words go before the new
ones come. A window asks for the next frame only while something moves (ADR 0096).

`ui/files` is the list, of which only the rows in sight exist; `ui/picture` asks File Explorer for
the pictures of what is on screen, away from the window; `ui/controls` holds the buttons and the
keys; `ui/theme` the colors and letters, following Windows' theme, accent, contrast themes, text
size and **Animation effects** live (ADR 0031, ADR 0061); `ui/icons` the icons; and `text` every word
shown, in English and Spanish (ADR 0011). `ui/tests` draws both windows off the screen and saves
pictures of every moment ([Development setup](../development/setup.md)).

`work` runs the engine and each compression on their own threads and its news reaches the app
through channels that are awaited. `data` writes Gracil's small text files whole or
not at all. Paths given on the command line or forwarded by a later launch are queued like dropped
files. A finished result follows the saved preference or waits in its temporary file for the user to choose;
`work::place` then calls `gracil_core::output` on its own thread, with
`gracil_windows::replace_file` (`ReplaceFileW`) for the swap (ADR 0009). A result put in place can
be carried out of the window: a press and move on its picture or row becomes
`gracil_windows::carry_out`, where Windows leads the drag with a copy (ADR 0083).

**Closing and exiting.** Closing a window lets it go; the process keeps running in the tray. Only
the tray menu's Exit quits. A process started from Explorer that never showed a window exits by
itself when its work is finished (spec §53, §54.1); one started with Windows stays (ADR 0024).

**Tray.** `gracil_windows::Tray` owns the notification icon on a thread of its own, with a hidden
window for its messages, and draws each state (Idle, Processing, Paused, Error) itself
(`tray/picture.rs`, ADR 0020). Menu choices arrive through `outside` like pipe requests. After
every update the app derives the tray state from the queue and refreshes the icon only when the
picture or tooltip would change. Exit with work running or waiting opens the window on a
confirmation; with nothing running it cancels nothing and leaves at once. If the tray can't be
created, closing the window behaves as Exit.

**Mini-window.** A click on the tray icon opens a second window, undecorated,
always on top and off the taskbar (ADR 0021). It is made each time it opens, which takes about
50 ms, and let go when it closes. `gracil_windows::place_near_tray` puts it
against the taskbar's edge on the icon's screen. Losing focus closes the mini-window without
acknowledging a tray warning (ADR 0087). Automatic opening from Explorer is off for new settings,
stored in `settings.rs` (`settings.txt` in the data folder), and toggled from the tray menu. A
finished result can be decided in it as in the main window.

**Opening without white.** GPUI shows a window once its first frame is ready, in Windows' colors
already, so nothing is hidden or parked meanwhile. Normal main-window moves are saved locally after
dragging settles, or when closing. Windows' monitor work area keeps the restored window reachable
after a monitor change.

**Always.** The main window's foot holds the choice for **New files**, `settings.always`: replace,
ask, or save a copy. It opens in place. When files are added,
Gracil captures an explicit request (`--replace`, `--save-copy`) or the current preference.
Completion uses the job's captured choice. With **Ask**, the user decides when the file is ready
(ADRs 0025 and 0088). An `--explorer` request uses the same preference when it arrives (ADR 0058).

**Single instance.** The first process creates the named mutex `Local\Gracil.SingleInstance`
and serves the pipe `\\.\pipe\Gracil.<session>` (`gracil_windows::claim`, `serve`). Any later
invocation (a new launch, "Open with", Explorer) sends its command line over the pipe
(`gracil_windows::forward`) and exits. `gracil-ui`'s `request` parses the command line and pipe
messages alike, and `outside` turns them, from any thread, into messages for the app. Gracil
starts with no window; a request without a choice opens it, while `--replace` and `--save-copy`
work in the background, and so does `--explorer` when **Always** is set. A Gracil whose window
never opened ends itself when that work is done (ADR 0019). Gracil Dev (the `dev` feature) goes
by `Gracil.Dev` instead of `Gracil` in both names, and a development build (any build with debug
assertions: `cargo run -p gracil-ui`, or the `timing` profile) by `Gracil.Build`, so each runs
beside the others and never hands them a request (ADR 0075, ADR 0082). Both are Gracil Dev to
Windows: `gracil_windows::DEV` gives them that name, their own keys and shortcut in File Explorer
and at sign-in, and icons with an amber "Dev" band.

**File Explorer** (ADR 0058). Both of Gracil's places in File Explorer start
`gracil.exe --explorer` with what was picked, which forwards it over the pipe like any later
launch. **Send to** is a shortcut, `Gracil.lnk`, in the user's own Send to folder
(`gracil_windows::add_to_send_to`). The **main menu** is plain commands for the whole computer
under `HKEY_LOCAL_MACHINE\SOFTWARE\Classes` (`gracil_windows::add_main_menu`, words from
`explorer.rs`): `SystemFileAssociations\.<ext>\shell\Gracil` for every video and image type, with
`MultiSelectModel` `Player`, and `Directory\shell\Gracil` with three numbered subcommands (all,
`--videos`, `--images`, ADR 0035). Per-user (`HKCU`) verbs are not used: File Explorer on
Windows 11 ignored them, though in-process verb listings showed them. The running Gracil applies
**Always** to an `--explorer` request (ADR 0025); in the middle, the window opens and asks.

**Starting with Windows.** The current user's `RunOnce` key starts `gracil.exe --startup` at the
next sign-in; Windows deletes the value as it runs it, and every start writes it again while
`start_with_windows` is on, so a deleted folder leaves nothing behind (ADR 0054).
That request opens nothing, and marks the app `resident`: it stays in the tray for the session
instead of leaving when background work is done (ADR 0024).

**Its place in Windows** (`place.rs`, ADR 0050). The installer sets up Gracil for the current Windows user. On
every start, off the UI thread, a whole Gracil folder (FFmpeg beside `gracil.exe`) writes the
`RunOnce` value and the Send to shortcut again, each as its tray setting says, and removes what
the per-user menu of ADR 0050 left (its `HKCU` keys, both COM classes, the DLL copies in
`data\shell\`). The main menu is never written at start-up: it needs an administrator. Its tray
item starts `gracil.exe --add-main-menu` (or `--remove-main-menu`) as an administrator, which
writes or removes it with no window and exits; a `GracilProgram` value beside the folder command
tells which `gracil.exe` wrote it, so the tray ticks it only for that one. Gracil runs in a job
object (ADR 0018), so it asks File Explorer, through the desktop's Shell automation, to start the
administrator's Gracil (`gracil_windows::run_as_administrator`), then watches the menu for up to
two minutes. The uninstaller checks that the installed executable owns the menu before calling
its removal command and waits for the result (ADR 0086). A development build in `target` leaves
Windows alone.

## Data on disk

All in `data\` beside `gracil.exe`, and nowhere else; when that can't be written there is none
and nothing is saved (`toolchain::default_private_dir`, ADR 0054):

- Settings: `settings.txt`, one `name=value` per line.
- Logs: `logs\`, one plain-text file per day, the last seven kept.
- Unfinished files: `unfinished.txt`; leftovers' ledgers: `temporary\`. A `shell\` folder left
  by the former menu DLL is removed on start (ADR 0058).
- Quality-search hints: `hints.txt` (`hints.rs`), the level last chosen for each encoder, size
  step, source codec and search, under a first line naming Gracil's version, `ffmpeg.exe`'s size
  and time of change, the encoder and its settings; read once at engine start, written when
  changed, once a video has got ready and on leaving, never on a timer (ADR 0070).
- No job history is persisted.

See [`../decisions/`](../decisions/) for the reasoning behind the main choices.
