//! Finding videos with a transparent background, which HEVC in an MP4 would lose (ADR 0098).

use std::ffi::OsString;
use std::path::Path;

use tracing::warn;

use crate::encode::{self, EncodeOutcome, JobControl};
use crate::probe::{self, MediaInfo, Stream, StreamKind};
use crate::toolchain::Toolchain;

/// Whether some of `source`'s picture lets what is behind it show. Many videos can hold
/// transparency and have none, as some screen recordings do, so those that can are looked at whole,
/// up to the first moment that isn't solid; the rest cost nothing. `None` when cancelled. One that
/// can't be looked at is taken as transparent, so nothing is lost unnoticed.
pub(crate) fn is_transparent(
    toolchain: &Toolchain,
    source: &Path,
    info: &MediaInfo,
    control: &JobControl,
) -> Option<bool> {
    let can_be = |s: &&Stream| s.kind == StreamKind::Video && !s.attached_pic && s.has_alpha;
    for stream in info.streams.iter().filter(can_be) {
        let mut found = false;
        let args = look_at(source, stream);
        let (outcome, _) = encode::run_ffmpeg(toolchain, args, control, &mut |line| {
            found |= matches!(line.trim().split_once('='), Some(("frame", n)) if n.trim() != "0");
        });
        match outcome {
            EncodeOutcome::Cancelled => return None,
            EncodeOutcome::Finished if !found => {}
            EncodeOutcome::Finished => return Some(true),
            EncodeOutcome::Failed { .. } | EncodeOutcome::Stalled => {
                warn!("could not look for transparency");
                return Some(true);
            }
        }
    }
    Some(false)
}

/// Lets through, and stops at, the first frame with a pixel that is clearly not solid. The
/// encoders that lose detail leave a solid one a hair below 255.
const FIRST_NOT_SOLID: &str = "alphaextract,setrange=full,format=gray,signalstats,\
    metadata=select:key=lavfi.signalstats.YMIN:value=250:function=less";

fn look_at(source: &Path, stream: &Stream) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-hide_banner", "-v", "error"].map(OsString::from).into();
    // FFmpeg's own readers of these two leave the transparency out.
    let reader = match stream.codec.as_str() {
        "vp8" => Some("libvpx"),
        "vp9" => Some("libvpx-vp9"),
        _ => None,
    };
    if let Some(reader) = reader {
        args.extend(["-c:v", reader].map(OsString::from));
    }
    args.extend(["-i".into(), probe::file_url(source)]);
    args.extend(["-map".into(), format!("0:{}", stream.index).into()]);
    args.extend(["-vf", FIRST_NOT_SOLID, "-frames:v", "1"].map(OsString::from));
    args.extend(["-progress", "pipe:1", "-f", "null", "-"].map(OsString::from));
    args
}
