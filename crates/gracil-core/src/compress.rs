//! Compressing one video into a temporary file next to it.
//!
//! The source is never touched. The result is a validated temporary file; deciding whether it
//! replaces the original or is saved alongside it belongs to the caller (spec §28).

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tracing::{info, warn};

use crate::capabilities::{Capabilities, Decoders};
use crate::encode::{self, EncodeOutcome, JobControl};
use crate::leftovers;
use crate::naming;
use crate::plan::{self, Attempt, EncodePlan, Failure};
use crate::probe::{self, MediaInfo, ProbeError, StreamKind};
use crate::progress::fraction;
use crate::search::{self, Found};
use crate::share;
use crate::toolchain::{self, Resolved, Toolchain};
use crate::transparency;

/// A ready FFmpeg and what it can do on this computer, and jpegli for photos. Built once per
/// process.
#[derive(Debug, Clone)]
pub struct Engine {
    pub toolchain: Toolchain,
    pub capabilities: Capabilities,
    /// What FFmpeg can decode, to leave out what it can't instead of failing.
    pub decoders: Decoders,
    /// `cjpegli.exe`, shipped with Gracil (ADR 0034). Without it, photos cannot be compressed.
    pub jpegli: Option<PathBuf>,
    /// The levels the last videos needed, tried first for the next ones like them (ADR 0065).
    pub hints: search::Hints,
}

impl Engine {
    /// Finds FFmpeg and detects the hardware. Takes a few seconds; call off the UI thread.
    pub fn start() -> Option<Self> {
        toolchain::find().map(Self::with)
    }

    /// An engine for an FFmpeg that has already been found.
    pub fn with(resolved: Resolved) -> Self {
        share::start_shared_threads();
        // What FFmpeg decodes is listed while the hardware is detected (ADR 0065).
        let (capabilities, decoders) = std::thread::scope(|scope| {
            let decoders = scope.spawn(|| Decoders::list(&resolved.toolchain));
            let capabilities = Capabilities::detect(&resolved.toolchain, &resolved.encoders);
            let decoders = decoders
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("the listing thread failed")));
            (capabilities, decoders)
        });
        let decoders = decoders.unwrap_or_else(|error| {
            warn!(%error, "could not list what FFmpeg decodes");
            Decoders::default()
        });
        Self {
            toolchain: resolved.toolchain,
            capabilities,
            decoders,
            jpegli: toolchain::find_jpegli(),
            hints: search::Hints::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Update {
    /// `0.0..=1.0`, or `None` when the source length is unknown.
    pub fraction: Option<f64>,
}

#[derive(Debug)]
pub struct Compressed {
    /// The finished, validated file. The caller moves it into place or deletes it.
    pub temp: PathBuf,
    pub size: u64,
    pub attempt: Attempt,
}

#[derive(Debug, thiserror::Error)]
pub enum CompressError {
    #[error(transparent)]
    Probe(#[from] ProbeError),
    #[error("the file has no video")]
    NoVideo,
    /// What is behind shows through it, and the result couldn't keep that (ADR 0098).
    #[error("the video has a transparent background")]
    Transparent,
    #[error("could not create the temporary file")]
    Io(#[from] io::Error),
    #[error("cancelled")]
    Cancelled,
    #[error("FFmpeg could not compress the file: {0}")]
    Failed(String),
    /// Already compressed, and not even compressing it again would make it clearly smaller (ADR
    /// 0029, ADR 0033). Nothing was encoded.
    #[error("the video is already about as small as it gets")]
    AsSmallAsItGets,
}

/// What getting a video ready found out (ADR 0040): what it holds, and the level it will be
/// compressed at, from the short test samples.
#[derive(Debug, Clone)]
pub struct PreparedVideo {
    info: MediaInfo,
    found: Found,
}

/// Compresses `source`: gets it ready, then compresses it.
pub fn compress(
    engine: &Engine,
    source: &Path,
    control: &JobControl,
    on_update: &mut dyn FnMut(Update),
) -> Result<Compressed, CompressError> {
    let prepared = prepare(engine, source, control, on_update)?;
    compress_prepared(engine, source, prepared, control, on_update)
}

/// The first stage of compressing `source`: reads what it holds and tries a few short moments to
/// choose its level. Mostly on the processor; writes nothing.
pub fn prepare(
    engine: &Engine,
    source: &Path,
    control: &JobControl,
    on_update: &mut dyn FnMut(Update),
) -> Result<PreparedVideo, CompressError> {
    let mut info = match probe::probe_under(&engine.toolchain, source, control) {
        Err(ProbeError::Cancelled) => return Err(CompressError::Cancelled),
        result => result?,
    };
    engine.decoders.mark(&mut info);
    if !info.has_video() {
        return Err(CompressError::NoVideo);
    }
    // Shown as "getting ready" until the compressing reports progress; Stop works throughout.
    on_update(Update {
        fraction: fraction(Duration::ZERO, info.duration),
    });
    match transparency::is_transparent(&engine.toolchain, source, &info, control) {
        None => return Err(CompressError::Cancelled),
        Some(true) => return Err(CompressError::Transparent),
        Some(false) => {}
    }
    let capabilities = engine.capabilities;
    let found = match plan::attempts_for(capabilities, &info).first() {
        None => Found::Fallback,
        Some(&first) => {
            let level = Found::Fallback.level_for(first.encoder);
            // The samples are measured and thrown away; nothing is written where the result goes.
            let plan = EncodePlan::new(source, Path::new(""), &info, first, capabilities, level);
            search::find_level(&engine.toolchain, &plan, &info, control, &engine.hints)
        }
    };
    match found {
        Found::Cancelled => Err(CompressError::Cancelled),
        Found::AsSmallAsItGets => Err(CompressError::AsSmallAsItGets),
        Found::Level { .. } | Found::Fallback => Ok(PreparedVideo { info, found }),
    }
}

/// The second stage: compresses a video [`prepare`] got ready, trying each [`plan::attempts_for`]
/// step until one produces a valid file.
pub fn compress_prepared(
    engine: &Engine,
    source: &Path,
    prepared: PreparedVideo,
    control: &JobControl,
    on_update: &mut dyn FnMut(Update),
) -> Result<Compressed, CompressError> {
    let temp = reserve_temp(source)?;
    let result = run_attempts(engine, source, &temp, &prepared, control, on_update);
    if result.is_err()
        && let Err(error) = fs::remove_file(&temp)
    {
        warn!(%error, path = %temp.display(), "could not remove temporary file");
    }
    result
}

/// How FFmpeg says there is no room left on the drive.
const DRIVE_FULL: &str = "No space left on device";

fn run_attempts(
    engine: &Engine,
    source: &Path,
    temp: &Path,
    prepared: &PreparedVideo,
    control: &JobControl,
    on_update: &mut dyn FnMut(Update),
) -> Result<Compressed, CompressError> {
    let PreparedVideo { info, found } = prepared;
    let capabilities = engine.capabilities;

    let mut last_error = String::new();
    let attempts = plan::attempts_for(capabilities, info);
    let mut next = 0;
    // A tool can fail because the computer slept under it (a graphics card that was reset, a
    // drive that went away for a moment): that attempt is given its try again, once (ADR 0063).
    let mut tried_again = false;
    while let Some(&attempt) = attempts.get(next) {
        if control.is_cancelled() {
            return Err(CompressError::Cancelled);
        }
        let level = found.level_for(attempt.encoder);
        let plan = EncodePlan::new(source, temp, info, attempt, capabilities, level);
        info!(?attempt, level = plan.level, dropped = ?plan.dropped, "encoding");
        on_update(Update {
            fraction: fraction(Duration::ZERO, info.duration),
        });

        let sleeps = share::sleeps();
        let outcome = encode::run(&engine.toolchain, &plan, control, &mut |progress| {
            on_update(Update {
                fraction: fraction(progress.position, info.duration),
            });
        });

        let (error, failure) = match outcome {
            EncodeOutcome::Cancelled => return Err(CompressError::Cancelled),
            EncodeOutcome::Finished => match validate(&engine.toolchain, temp, info, control) {
                Ok(size) => {
                    return Ok(Compressed {
                        temp: temp.to_owned(),
                        size,
                        attempt,
                    });
                }
                // Stopped while the result was being checked: that isn't a failure.
                Err(_) if control.is_cancelled() => return Err(CompressError::Cancelled),
                Err(error) => (error, Failure::Incomplete),
            },
            EncodeOutcome::Failed {
                error,
                made_progress,
            } if made_progress => (error, Failure::Partway),
            EncodeOutcome::Failed { error, .. } => (error, Failure::Nowhere),
            // A tool that went silent is taken as a stuck encoder or card, never as a damaged
            // source: the next attempt is tried, as after a graphics card's failure (ADR 0064).
            EncodeOutcome::Stalled => {
                ("the encoder stopped answering".to_owned(), Failure::Nowhere)
            }
        };
        warn!(?attempt, %error, ?failure, "attempt failed");
        last_error = error;
        if share::sleeps() != sleeps && !tried_again {
            info!("the computer slept during the attempt; trying it again");
            tried_again = true;
            continue;
        }
        // Any other attempt would fill the drive again.
        if last_error.contains(DRIVE_FULL) {
            break;
        }
        match plan::after_failure(&attempts, next, failure) {
            Some(after) => next = after,
            None => break,
        }
    }
    Err(CompressError::Failed(last_error))
}

/// Checks the output really is the whole video, re-encoded to HEVC.
fn validate(
    toolchain: &Toolchain,
    output: &Path,
    source: &MediaInfo,
    control: &JobControl,
) -> Result<u64, String> {
    let size = fs::metadata(output).map_err(|e| e.to_string())?.len();
    if size == 0 {
        return Err("output is empty".into());
    }
    let result = probe::probe_under(toolchain, output, control)
        .map_err(|e| format!("output unreadable: {e}"))?;
    let has_hevc = result
        .streams
        .iter()
        .any(|s| s.kind == StreamKind::Video && !s.attached_pic && s.codec == "hevc");
    if !has_hevc {
        return Err("output has no HEVC video".into());
    }
    if let (Some(expected), Some(actual)) = (source.duration, result.duration)
        && !durations_match(expected, actual)
    {
        return Err(format!(
            "output lasts {actual:?}, source lasts {expected:?}"
        ));
    }
    Ok(size)
}

/// Lengths agree within 1% or one second, whichever is larger.
fn durations_match(expected: Duration, actual: Duration) -> bool {
    let tolerance = (expected / 100).max(Duration::from_secs(1));
    expected.abs_diff(actual) <= tolerance
}

/// Creates an empty, uniquely named file next to `source` (same volume, so the final move is a
/// rename) and returns its path. Named `<file name>.gracil-<run>-<id>.part`; a file name too long
/// for that loses its end, so the whole still fits in a name Windows allows (ADR 0064).
pub(crate) fn reserve_temp(source: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let file_name = source
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "source has no file name"))?;
    loop {
        let ending = format!(
            ".gracil-{}-{:x}.part",
            leftovers::run_tag(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let mut name = naming::shortened(file_name, ending.len());
        name.push(ending);
        let path = source.with_file_name(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => {
                leftovers::record_temp(&path);
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Whether files can be written beside `source`, found out by making an empty temporary file there
/// and removing it at once, before any time is spent compressing (ADR 0064).
pub fn can_write_beside(source: &Path) -> io::Result<()> {
    let probe = reserve_temp(source)?;
    if let Err(error) = fs::remove_file(&probe) {
        // Writing worked; the empty file is removed at the next start.
        warn!(%error, "could not remove a test file");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fresh_dir;

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows name limits")]
    fn a_temporary_file_beside_a_long_name_still_fits() {
        let dir = fresh_dir("long-name");
        let source = dir.join(format!("{}.mp4", "a".repeat(246)));
        fs::write(&source, b"original").unwrap();
        let temp = reserve_temp(&source);
        let backed_up = temp
            .as_ref()
            .is_ok_and(|temp| fs::write(temp.with_extension("bak"), b"parked").is_ok());
        let can_write = can_write_beside(&source);
        let entries = fs::read_dir(&dir).unwrap().count();
        fs::remove_dir_all(&dir).unwrap();

        let temp = temp.unwrap();
        let name = temp.file_name().unwrap();
        assert!(naming::units(name) <= naming::LONGEST_NAME);
        let name = name.to_str().unwrap();
        assert!(name.starts_with("aaaa"), "{name}");
        assert!(name.contains(".gracil-"), "{name}");
        assert!(name.ends_with(".part"), "{name}");
        assert!(backed_up);
        assert!(can_write.is_ok());
        assert_eq!(
            entries, 3,
            "the source, its temporary file and its backup; no test file"
        );
    }

    #[test]
    fn duration_tolerance() {
        let secs = Duration::from_secs;
        assert!(durations_match(secs(10), Duration::from_millis(10_900)));
        assert!(!durations_match(secs(10), Duration::from_millis(11_100)));
        assert!(durations_match(secs(1000), secs(1009)));
        assert!(!durations_match(secs(1000), secs(1011)));
    }

    #[test]
    fn temp_files_are_unique_siblings() {
        let dir = std::env::temp_dir().join(format!("gracil-temp-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("Mi vídeo 🎂.mp4");
        let first = reserve_temp(&source).unwrap();
        let second = reserve_temp(&source).unwrap();
        let names = [&first, &second].map(|p| p.file_name().unwrap().to_str().unwrap().to_owned());
        fs::remove_dir_all(&dir).unwrap();

        assert_ne!(first, second);
        assert_eq!(first.parent(), Some(dir.as_path()));
        for name in names {
            assert!(name.starts_with("Mi vídeo 🎂.mp4.gracil-"), "{name}");
            assert!(name.ends_with(".part"), "{name}");
        }
    }
}
