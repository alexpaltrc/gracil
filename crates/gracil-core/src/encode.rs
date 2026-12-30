//! Running one FFmpeg encode and reporting its progress.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tracing::{debug, warn};

use crate::plan::EncodePlan;
use crate::progress::{Progress, ProgressParser};
use crate::share;
use crate::standard;
use crate::toolchain::Toolchain;

/// Suspends (`true`) or resumes (`false`) a process by id. Provided by the Windows layer; a
/// parameter here so the core stays free of Windows code.
pub type Suspend = fn(process_id: u32, suspended: bool) -> io::Result<()>;

/// Lets another thread pause, resume or cancel a running compression. Cheap to clone. One job can
/// run several tools at once, such as the samples of one quality level (ADR 0065); each of them
/// is paused, resumed, cancelled and watched over like a single one.
#[derive(Debug, Clone, Default)]
pub struct JobControl(Arc<Mutex<Slot>>);

#[derive(Debug, Default)]
struct Slot {
    cancelled: bool,
    /// Set while paused, with the way to resume. A process started meanwhile starts paused.
    paused: Option<Suspend>,
    /// The tools running now, each with the number it was given when it started.
    children: Vec<(u64, Child)>,
    /// The number the next tool started gets.
    next: u64,
}

impl Slot {
    fn child(&mut self, token: u64) -> Option<&mut Child> {
        self.children
            .iter_mut()
            .find(|(t, _)| *t == token)
            .map(|(_, child)| child)
    }

    fn take(&mut self, token: u64) -> Option<Child> {
        let at = self.children.iter().position(|(t, _)| *t == token)?;
        Some(self.children.swap_remove(at).1)
    }
}

impl JobControl {
    /// Stops the FFmpeg processes running now, if any, and every attempt after them. Works while
    /// paused.
    pub fn cancel(&self) {
        let mut slot = self.lock();
        slot.cancelled = true;
        for (_, child) in &mut slot.children {
            if let Err(error) = child.kill() {
                debug!(%error, "FFmpeg already exited when cancelled");
            }
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.lock().cancelled
    }

    /// Freezes the running FFmpeg where it is (spec §47). Nothing is lost;
    /// [`Self::resume`] carries on from the same frame.
    pub fn pause(&self, suspend: Suspend) -> io::Result<()> {
        let mut slot = self.lock();
        if slot.cancelled || slot.paused.is_some() {
            return Ok(());
        }
        // With one tool, one that can't be paused leaves the job running, as before. With
        // several, those already paused stay so until resumed; the first failure is reported.
        // One that couldn't be paused because it has just ended has nothing left to run, and
        // counts as paused: the attempt after it then starts paused too.
        let mut result = Ok(());
        let mut paused_any = false;
        for (_, child) in &mut slot.children {
            match suspend(child.id(), true) {
                Ok(()) => paused_any = true,
                Err(_) if matches!(child.try_wait(), Ok(Some(_))) => paused_any = true,
                Err(error) if result.is_ok() => result = Err(error),
                Err(_) => {}
            }
        }
        if result.is_ok() || paused_any {
            slot.paused = Some(suspend);
        }
        result
    }

    pub fn resume(&self) -> io::Result<()> {
        let mut slot = self.lock();
        let Some(suspend) = slot.paused else {
            return Ok(());
        };
        // Every tool is resumed, even if one can't be: the first failure is reported. One that
        // has ended meanwhile needs nothing.
        let mut result = Ok(());
        for (_, child) in &mut slot.children {
            if let Err(error) = suspend(child.id(), false)
                && result.is_ok()
                && !matches!(child.try_wait(), Ok(Some(_)))
            {
                result = Err(error);
            }
        }
        slot.paused = None;
        result
    }

    pub fn is_paused(&self) -> bool {
        self.lock().paused.is_some()
    }

    fn lock(&self) -> MutexGuard<'_, Slot> {
        // The slot holds no invariant a panic could break, so a poisoned lock is still usable.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeOutcome {
    Finished,
    Cancelled,
    Failed {
        /// The end of FFmpeg's error output, for the log.
        error: String,
        /// Whether any part of the video had been encoded before it failed.
        made_progress: bool,
    },
    /// The tool went silent for longer than its patience while it was meant to be working, and
    /// was stopped (ADR 0064). Treated like a failure of that attempt.
    Stalled,
}

/// Bytes of FFmpeg's error output kept for the log.
const ERROR_TAIL: usize = 4096;

/// How long a tool may go without a word, while it is meant to be working, before it is taken as
/// stuck and stopped (ADR 0064). FFmpeg reports its progress about twice a second, which counts
/// only while something in it moves.
const PATIENCE: Duration = Duration::from_secs(5 * 60);

/// The patience for a video above 4K, whose samples, or first compressed frame, can take far
/// longer on a slow computer.
const PATIENCE_ABOVE_4K: Duration = Duration::from_secs(10 * 60);

/// How long a tool working on a video of `picture` may stay silent.
pub(crate) fn patience_for(picture: Option<(u32, u32)>) -> Duration {
    if standard::measured_size(picture).is_some() {
        PATIENCE_ABOVE_4K
    } else {
        PATIENCE
    }
}

/// How long after the computer wakes a tool's silence still doesn't count: its drives, network
/// and graphics card may take that long to come back (ADR 0063).
const AFTER_WAKING: Duration = Duration::from_secs(30);

/// Runs `plan` to completion, calling `on_progress` after every progress block.
pub fn run(
    toolchain: &Toolchain,
    plan: &EncodePlan,
    control: &JobControl,
    on_progress: &mut dyn FnMut(Progress),
) -> EncodeOutcome {
    let mut parser = ProgressParser::default();
    let mut made_progress = false;
    let patience = patience_for(plan.picture);
    let (outcome, _) = run_ffmpeg_patient(toolchain, plan.args(), control, patience, &mut |line| {
        if let Some(progress) = parser.feed(line) {
            made_progress |= !progress.position.is_zero();
            on_progress(progress);
        }
    });
    match outcome {
        EncodeOutcome::Failed { error, .. } => EncodeOutcome::Failed {
            error,
            made_progress,
        },
        other => other,
    }
}

/// Runs FFmpeg with `args` under `control`, handing each line of its standard output to
/// `on_line`. Also returns the end of its error output, where FFmpeg writes measurements as well
/// as errors. A failure here never counts as having made progress; [`run`] knows better.
pub(crate) fn run_ffmpeg(
    toolchain: &Toolchain,
    args: Vec<OsString>,
    control: &JobControl,
    on_line: &mut dyn FnMut(&str),
) -> (EncodeOutcome, String) {
    run_program(toolchain.ffmpeg(), args, control, on_line)
}

/// [`run_ffmpeg`] with its own patience instead of [`PATIENCE`].
pub(crate) fn run_ffmpeg_patient(
    toolchain: &Toolchain,
    args: Vec<OsString>,
    control: &JobControl,
    patience: Duration,
    on_line: &mut dyn FnMut(&str),
) -> (EncodeOutcome, String) {
    run_program_patient(toolchain.ffmpeg(), args, control, patience, on_line)
}

/// Runs `command` with `args` under `control`, so another program (jpegli) can be paused, resumed
/// and cancelled exactly like FFmpeg. Same reporting as [`run_ffmpeg`].
pub(crate) fn run_program(
    command: Command,
    args: Vec<OsString>,
    control: &JobControl,
    on_line: &mut dyn FnMut(&str),
) -> (EncodeOutcome, String) {
    run_program_patient(command, args, control, PATIENCE, on_line)
}

/// [`run_program`], stopping the program if it says nothing new for `patience` while it is meant to
/// be working. Time paused, resting or asleep doesn't count.
pub(crate) fn run_program_patient(
    mut command: Command,
    args: Vec<OsString>,
    control: &JobControl,
    patience: Duration,
    on_line: &mut dyn FnMut(&str),
) -> (EncodeOutcome, String) {
    let failed = |error: String| {
        let outcome = EncodeOutcome::Failed {
            error,
            made_progress: false,
        };
        (outcome, String::new())
    };

    let mut child = match command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            return failed(format!(
                "could not start {:?}: {error}",
                command.get_program()
            ));
        }
    };
    crate::share::tool_started(child.id());
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return failed("FFmpeg pipes unavailable".into());
    };

    let token = {
        let mut slot = control.lock();
        if slot.cancelled {
            drop(slot);
            let _ = child.kill();
            let _ = child.wait();
            return (EncodeOutcome::Cancelled, String::new());
        }
        // Paused between attempts: the next one starts paused too.
        if let Some(suspend) = slot.paused
            && let Err(error) = suspend(child.id(), true)
        {
            warn!(%error, "could not pause the next attempt");
        }
        let token = slot.next;
        slot.next += 1;
        slot.children.push((token, child));
        token
    };

    // Anything the tool says, on either output, counts as a sign of life, except a report of
    // progress that hasn't moved.
    let watch = Arc::new(Watch::new());
    let (finished, done) = mpsc::channel::<()>();
    let watchdog = {
        let (watch, control) = (Arc::clone(&watch), control.clone());
        thread::Builder::new()
            .name("gracil-watch".into())
            .spawn(move || watch_over(&watch, &control, token, patience, &done))
            .inspect_err(|error| warn!(%error, "could not watch over a tool"))
            .ok()
    };

    // Drained on its own thread so a chatty FFmpeg never blocks on a full pipe.
    let stderr_reader = {
        let watch = Arc::clone(&watch);
        thread::spawn(move || tail(stderr, ERROR_TAIL, &mut || watch.heard()))
    };

    // Read as bytes: a line that isn't valid text (a file name in another code page) must not
    // stop the reading, or the tool would block on a full pipe.
    let mut stdout = BufReader::new(stdout);
    let mut bytes = Vec::new();
    let mut reported = Reported::default();
    while matches!(stdout.read_until(b'\n', &mut bytes), Ok(read) if read > 0) {
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim_end_matches(['\r', '\n']);
        if reported.moved(line) {
            watch.heard();
        }
        on_line(line);
        bytes.clear();
    }

    // Stdout closes when FFmpeg exits or is killed; collect its status.
    let (status, cancelled) = wait_for(control, token);
    let log = stderr_reader.join().unwrap_or_default();
    drop(finished);
    if let Some(watchdog) = watchdog {
        let _ = watchdog.join();
    }

    let outcome = match status {
        _ if cancelled => EncodeOutcome::Cancelled,
        // A tool that ended well just as it was taken for stuck still finished.
        Some(Ok(status)) if status.success() => EncodeOutcome::Finished,
        _ if watch.stalled.load(Ordering::Relaxed) => {
            warn!(?patience, error = %log, "a tool stopped answering and was stopped");
            EncodeOutcome::Stalled
        }
        Some(Ok(status)) => {
            warn!(%status, error = %log, "FFmpeg failed");
            EncodeOutcome::Failed {
                error: if log.is_empty() {
                    format!("FFmpeg exited with {status}")
                } else {
                    log.clone()
                },
                made_progress: false,
            }
        }
        Some(Err(error)) => return failed(format!("waiting for FFmpeg failed: {error}")),
        None => return failed("FFmpeg process lost".into()),
    };
    (outcome, log)
}

/// Waits for the tool numbered `token` under `control` to end, and takes it out: its exit status,
/// and whether the job was cancelled. The lock is never held while waiting, so pausing, cancelling
/// and the watch over the other tools of the job go on meanwhile, and this tool can still be
/// stopped while it takes its time to end.
fn wait_for(control: &JobControl, token: u64) -> (Option<io::Result<ExitStatus>>, bool) {
    loop {
        {
            let mut slot = control.lock();
            let cancelled = slot.cancelled;
            let Some(child) = slot.child(token) else {
                return (None, cancelled);
            };
            match child.try_wait() {
                Ok(None) => {}
                Ok(Some(status)) => {
                    slot.take(token);
                    return (Some(Ok(status)), cancelled);
                }
                Err(error) => {
                    if let Some(mut child) = slot.take(token) {
                        let _ = child.kill();
                    }
                    return (Some(Err(error)), cancelled);
                }
            }
        }
        thread::sleep(ENDING_EVERY);
    }
}

/// How often [`wait_for`] looks whether a tool has ended.
const ENDING_EVERY: Duration = Duration::from_millis(10);

/// What FFmpeg last reported of its progress. It goes on reporting twice a second while its source
/// or the graphics card has stopped answering, so a report alone is no sign of life.
#[derive(Default)]
struct Reported([Option<String>; Self::MOVING.len()]);

impl Reported {
    /// What only changes while the work goes on.
    const MOVING: [&str; 5] = [
        "frame",
        "out_time_us",
        "total_size",
        "dup_frames",
        "drop_frames",
    ];
    /// What goes with them, and changes, or is said again, with the time alone.
    const REST: [&str; 5] = ["fps", "bitrate", "out_time_ms", "out_time", "speed"];

    /// Whether `line` says something moved. Any line that isn't part of a report does.
    fn moved(&mut self, line: &str) -> bool {
        let Some((key, value)) = line.split_once('=') else {
            return true;
        };
        let (key, value) = (key.trim(), value.trim());
        if let Some(at) = Self::MOVING.iter().position(|name| *name == key) {
            let last = &mut self.0[at];
            let moved = last.as_deref() != Some(value);
            if moved {
                *last = Some(value.to_owned());
            }
            return moved;
        }
        // `stream_0_0_q=…`, the quality of the last frame, is said again as it was.
        !(Self::REST.contains(&key) || key.starts_with("stream_") || line == "progress=continue")
    }
}

/// When a running tool was last heard from, and whether it was stopped for going silent.
struct Watch {
    last: Mutex<Instant>,
    stalled: AtomicBool,
}

impl Watch {
    fn new() -> Self {
        Self {
            last: Mutex::new(Instant::now()),
            stalled: AtomicBool::new(false),
        }
    }

    fn heard(&self) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    fn quiet_for(&self) -> Duration {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .elapsed()
    }
}

/// Stops the tool numbered `token` under `control` once it has been silent for `patience` while
/// meant to be working, until `done` says it has ended. Paused or resting, and after a sleep, the
/// wait starts again: nothing is expected of a tool that isn't running. For a while after the
/// computer wakes, and after any long gap between two looks (the computer slept before Gracil
/// heard of it), it starts again too, so time asleep never counts as silence.
fn watch_over(
    watch: &Watch,
    control: &JobControl,
    token: u64,
    patience: Duration,
    done: &Receiver<()>,
) {
    let tick = (patience / 10).clamp(Duration::from_millis(10), Duration::from_secs(5));
    let mut sleeps = share::sleeps();
    let mut looked = Instant::now();
    loop {
        match done.recv_timeout(tick) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
        let gap = looked.elapsed();
        looked = Instant::now();
        if control.is_paused()
            || share::sleeps() != sleeps
            || share::woke_within(AFTER_WAKING)
            || gap > tick + AFTER_WAKING
        {
            sleeps = share::sleeps();
            watch.heard();
            continue;
        }
        if watch.quiet_for() < patience {
            continue;
        }
        let mut slot = control.lock();
        if slot.cancelled {
            return;
        }
        // Only a tool still running is stopped; one that just ended is left to report itself.
        if let Some(child) = slot.child(token)
            && matches!(child.try_wait(), Ok(None))
            && child.kill().is_ok()
        {
            watch.stalled.store(true, Ordering::Relaxed);
        }
        return;
    }
}

/// Reads `reader` to the end and returns its last `limit` bytes as text, calling `on_read` each
/// time something arrives.
fn tail(mut reader: impl Read, limit: usize, on_read: &mut dyn FnMut()) -> String {
    let mut kept = Vec::with_capacity(limit);
    let mut buffer = [0; 4096];
    while let Ok(read) = reader.read(&mut buffer) {
        if read == 0 {
            break;
        }
        on_read();
        kept.extend_from_slice(&buffer[..read]);
        if kept.len() > limit {
            kept.drain(..kept.len() - limit);
        }
    }
    String::from_utf8_lossy(&kept).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_the_end() {
        let input = "a".repeat(10_000) + "the end";
        let kept = tail(input.as_bytes(), 16, &mut || {});
        assert_eq!(kept.len(), 16);
        assert!(kept.ends_with("the end"));
    }

    #[test]
    fn cancel_before_start_is_remembered() {
        let control = JobControl::default();
        assert!(!control.is_cancelled());
        control.cancel();
        assert!(control.is_cancelled());
    }

    fn never_called(_: u32, _: bool) -> io::Result<()> {
        unreachable!("there is no process to suspend")
    }

    #[test]
    fn pausing_between_processes_is_remembered() {
        let control = JobControl::default();
        control.pause(never_called).unwrap();
        assert!(control.is_paused());
        control.resume().unwrap();
        assert!(!control.is_paused());
    }

    #[test]
    fn a_cancelled_job_does_not_pause() {
        let control = JobControl::default();
        control.cancel();
        control.pause(never_called).unwrap();
        assert!(!control.is_paused());
    }

    /// A tool that says nothing at all, for far longer than the patience.
    fn silent_tool() -> Command {
        let mut command = Command::new("powershell");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Sleep -Seconds 60",
        ]);
        command
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "uses PowerShell")]
    fn a_silent_tool_is_stopped_as_stalled() {
        let control = JobControl::default();
        let started = Instant::now();
        let (outcome, _) = run_program_patient(
            silent_tool(),
            Vec::new(),
            &control,
            Duration::from_secs(2),
            &mut |_| {},
        );
        assert_eq!(outcome, EncodeOutcome::Stalled);
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "uses PowerShell")]
    fn a_tool_that_reports_without_moving_is_stopped_as_stalled() {
        // As FFmpeg does while its source or the graphics card has stopped answering.
        let mut command = Command::new("powershell");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "1..40 | ForEach-Object { 'frame=342'; \"fps=$_\"; 'out_time_us=11400000'; \
             \"speed=0.$($_)x\"; 'progress=continue'; Start-Sleep -Milliseconds 500 }",
        ]);
        let (outcome, _) = run_program_patient(
            command,
            Vec::new(),
            &JobControl::default(),
            Duration::from_secs(4),
            &mut |_| {},
        );
        assert_eq!(outcome, EncodeOutcome::Stalled);
    }

    #[test]
    fn a_report_is_a_sign_of_life_only_when_something_moved() {
        let mut reported = Reported::default();
        let mut moved = |block: &str| block.lines().filter(|line| reported.moved(line)).count();
        assert_eq!(
            moved("frame=0\nfps=0.0\nout_time_us=N/A\nprogress=continue"),
            2
        );
        assert_eq!(
            moved("frame=0\nfps=1.0\nout_time_us=N/A\nprogress=continue"),
            0
        );
        assert_eq!(
            moved("frame=9\nfps=1.5\nout_time_us=N/A\nprogress=continue"),
            1
        );
        assert_eq!(
            moved("frame=9\nspeed=2x\nout_time_us=300000\nprogress=continue"),
            1
        );
        // Nothing but frames left out, or sound being written.
        assert_eq!(moved("frame=9\ndrop_frames=4\ntotal_size=100"), 2);
        assert_eq!(moved("frame=9\ndrop_frames=5\ntotal_size=200"), 2);
        assert_eq!(moved("frame=9\ndrop_frames=5\ntotal_size=200"), 0);
        // The end, and anything that isn't a report, as the samples' frame sizes.
        assert_eq!(moved("progress=end\n12 3456\n12 3456"), 3);
    }

    fn pretend_suspend(_: u32, _: bool) -> io::Result<()> {
        Ok(())
    }

    static SUSPENDED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn counting_suspend(_: u32, _: bool) -> io::Result<()> {
        SUSPENDED.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "uses PowerShell")]
    fn several_tools_at_once_are_paused_resumed_and_stopped_together() {
        let control = JobControl::default();
        let started = Instant::now();
        let outcomes = thread::scope(|scope| {
            let tools: Vec<_> = (0..3)
                .map(|_| {
                    scope.spawn(|| {
                        run_program_patient(
                            silent_tool(),
                            Vec::new(),
                            &control,
                            Duration::from_secs(60),
                            &mut |_| {},
                        )
                        .0
                    })
                })
                .collect();
            while control.lock().children.len() < 3 {
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "tools never started"
                );
                thread::sleep(Duration::from_millis(20));
            }
            control.pause(counting_suspend).unwrap();
            assert_eq!(SUSPENDED.load(Ordering::SeqCst), 3);
            control.resume().unwrap();
            assert_eq!(SUSPENDED.load(Ordering::SeqCst), 6);
            control.cancel();
            tools
                .into_iter()
                .map(|tool| tool.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert!(
            outcomes
                .iter()
                .all(|outcome| *outcome == EncodeOutcome::Cancelled)
        );
        assert_eq!(outcomes.len(), 3);
        assert!(control.lock().children.is_empty());
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "uses PowerShell")]
    fn a_silent_tool_is_stopped_without_stopping_the_others() {
        let control = JobControl::default();
        let (silent, talking) = thread::scope(|scope| {
            let silent = scope.spawn(|| {
                run_program_patient(
                    silent_tool(),
                    Vec::new(),
                    &control,
                    Duration::from_secs(2),
                    &mut |_| {},
                )
                .0
            });
            // Says something every half second for about five seconds, then ends well. Its own
            // patience is long enough that a slow start, with every test running, is never taken
            // for silence.
            let talking = scope.spawn(|| {
                let mut command = Command::new("powershell");
                command.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "1..10 | ForEach-Object { $_; Start-Sleep -Milliseconds 500 }",
                ]);
                run_program_patient(
                    command,
                    Vec::new(),
                    &control,
                    Duration::from_secs(20),
                    &mut |_| {},
                )
                .0
            });
            (silent.join().unwrap(), talking.join().unwrap())
        });
        assert_eq!(silent, EncodeOutcome::Stalled);
        assert_eq!(talking, EncodeOutcome::Finished);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "uses PowerShell")]
    fn output_that_isnt_text_doesnt_stop_the_reading() {
        let control = JobControl::default();
        let mut command = Command::new("powershell");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$out = [Console]::OpenStandardOutput(); $out.Write([byte[]](0xff, 0xfe, 0x0a), 0, 3); \
             $out.Flush(); 1..2000 | ForEach-Object { [Console]::Out.WriteLine('line ' + $_) }",
        ]);
        let mut lines = Vec::new();
        let (outcome, _) = run_program_patient(
            command,
            Vec::new(),
            &control,
            Duration::from_secs(60),
            &mut |line| lines.push(line.to_owned()),
        );
        assert_eq!(outcome, EncodeOutcome::Finished);
        assert_eq!(lines.first().map(String::as_str), Some("\u{fffd}\u{fffd}"));
        assert_eq!(lines.last().map(String::as_str), Some("line 2000"));
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "uses PowerShell")]
    fn a_paused_tool_is_never_stalled() {
        let control = JobControl::default();
        control.pause(pretend_suspend).unwrap();
        let stopper = {
            let control = control.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(3));
                control.cancel();
            })
        };
        let (outcome, _) = run_program_patient(
            silent_tool(),
            Vec::new(),
            &control,
            Duration::from_millis(500),
            &mut |_| {},
        );
        stopper.join().unwrap();
        assert_eq!(outcome, EncodeOutcome::Cancelled);
    }
}
