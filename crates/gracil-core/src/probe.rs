//! Inspecting a video with FFprobe. Only the few facts Gracil decides on are kept.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::encode::{self, EncodeOutcome, JobControl};
use crate::plan;
use crate::toolchain::Toolchain;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    Data,
    Attachment,
    #[default]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stream {
    /// Index of the stream in the source file.
    pub index: u32,
    pub kind: StreamKind,
    /// FFmpeg codec name; empty when FFmpeg does not know the codec.
    pub codec: String,
    /// Cover art stored as a one-frame video stream.
    pub attached_pic: bool,
    pub channels: Option<u32>,
    /// Average frames per second.
    pub frame_rate: Option<Rate>,
    /// Bits per second, when the file records it.
    pub bit_rate: Option<u64>,
    /// A picture's width and height in pixels, as stored, when the file says.
    pub size: Option<(u32, u32)>,
    /// How a picture's pixels are stored, by FFmpeg's name (`yuv420p`, `yuv420p10le`), when
    /// the file says.
    pub pixel_format: Option<String>,
    /// The picture can hold transparency, whether or not it has any (ADR 0098).
    pub has_alpha: bool,
    /// FFmpeg knows the codec but can't decode it, such as the spatial audio iPhones record
    /// (`apple_apac`). Set by [`crate::capabilities::Decoders::mark`].
    pub undecodable: bool,
}

/// A frame rate as FFmpeg writes it, such as `30000/1001`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}

impl Rate {
    pub fn per_second(self) -> f64 {
        f64::from(self.num) / f64::from(self.den)
    }

    /// Parses `num/den`; `0/0` and other unusable values are `None`.
    fn parse(text: &str) -> Option<Self> {
        let (num, den) = text.split_once('/')?;
        let rate = Self {
            num: num.parse().ok()?,
            den: den.parse().ok()?,
        };
        (rate.num > 0 && rate.den > 0).then_some(rate)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    /// How long the file lasts, without what a result never keeps (see [`kept_duration`]).
    pub duration: Option<Duration>,
    pub streams: Vec<Stream>,
    /// Container-level metadata keys (values are not needed and not kept).
    pub tag_keys: Vec<String>,
    /// The file is one still picture, such as a TGA or a JPEG 2000, that FFmpeg presents as a
    /// one-frame video.
    pub still_picture: bool,
}

impl MediaInfo {
    /// Real video streams, excluding cover art and still pictures.
    pub fn has_video(&self) -> bool {
        let mut streams = self.streams.iter();
        !self.still_picture && streams.any(|s| s.kind == StreamKind::Video && !s.attached_pic)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error("FFprobe could not read the file: {0}")]
    Unreadable(String),
    #[error("FFprobe returned unexpected output")]
    Parse(#[from] serde_json::Error),
    #[error("cancelled")]
    Cancelled,
}

pub fn probe(toolchain: &Toolchain, path: &Path) -> Result<MediaInfo, ProbeError> {
    probe_under(toolchain, path, &JobControl::default())
}

/// [`probe`] under `control`, like any other tool: it can be paused and cancelled, and it is
/// stopped if it goes silent (ADR 0064).
pub fn probe_under(
    toolchain: &Toolchain,
    path: &Path,
    control: &JobControl,
) -> Result<MediaInfo, ProbeError> {
    let args = [
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
    ];
    let mut args: Vec<OsString> = args.map(OsString::from).to_vec();
    // `file:` stops FFprobe from treating a name like `http:...` or `pipe:` as a protocol.
    args.push(file_url(path));
    let mut json = String::new();
    let (outcome, _) = encode::run_program(toolchain.ffprobe(), args, control, &mut |line| {
        json.push_str(line);
        json.push('\n');
    });
    match outcome {
        EncodeOutcome::Finished => parse(json.as_bytes()),
        EncodeOutcome::Cancelled => Err(ProbeError::Cancelled),
        EncodeOutcome::Failed { error, .. } => Err(ProbeError::Unreadable(error)),
        EncodeOutcome::Stalled => Err(ProbeError::Unreadable(
            "FFprobe stopped answering".to_owned(),
        )),
    }
}

/// Prefixes `file:` so FFmpeg tools never interpret a path as a protocol or device.
pub(crate) fn file_url(path: &Path) -> std::ffi::OsString {
    let mut url = std::ffi::OsString::from("file:");
    url.push(path.as_os_str());
    url
}

#[derive(Deserialize)]
struct RawOutput {
    #[serde(default)]
    streams: Vec<RawStream>,
    #[serde(default)]
    format: RawFormat,
}

#[derive(Deserialize, Default)]
struct RawFormat {
    #[serde(default)]
    format_name: String,
    start_time: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RawStream {
    index: u32,
    #[serde(default)]
    codec_type: String,
    #[serde(default)]
    codec_name: String,
    channels: Option<u32>,
    #[serde(default)]
    avg_frame_rate: String,
    #[serde(default)]
    r_frame_rate: String,
    bit_rate: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    pix_fmt: Option<String>,
    #[serde(default)]
    view_ids_available: String,
    start_time: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    disposition: BTreeMap<String, u8>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

impl RawStream {
    /// Whether the picture can hold transparency. WebM and HEVC keep it apart from the picture, so
    /// its format doesn't tell: WebM says so in a tag, and HEVC has a second layer for the same
    /// view, unlike the second eye of a video in 3D.
    fn has_alpha(&self) -> bool {
        let format = self.pix_fmt.as_deref().unwrap_or_default();
        let tagged = self
            .tags
            .iter()
            .any(|(key, value)| key.eq_ignore_ascii_case("alpha_mode") && value == "1");
        let mut views: Vec<_> = self.view_ids_available.split(',').collect();
        let layers = views.len();
        views.sort_unstable();
        views.dedup();
        format_has_alpha(format) || tagged || views.len() < layers
    }

    /// The second it ends at, when the file tells. Never earlier than it really does: Matroska
    /// files count its length from its own start or from the file's, depending on what wrote them.
    fn end(&self) -> Option<f64> {
        let lasts = seconds(self.duration.as_deref()).or_else(|| {
            let (_, tag) = self
                .tags
                .iter()
                .find(|(key, _)| *key == "DURATION" || key.starts_with("DURATION-"))?;
            clock_seconds(tag)
        })?;
        Some(seconds(self.start_time.as_deref()).unwrap_or(0.0) + lasts)
    }
}

/// Whether FFmpeg's pixel format `name` has room for transparency.
fn format_has_alpha(name: &str) -> bool {
    const STARTS: [&str; 12] = [
        "yuva", "ya8", "ya16", "yaf", "gbrap", "rgba", "bgra", "argb", "abgr", "ayuv", "vuya",
        "uyva",
    ];
    name == "pal8" || STARTS.iter().any(|start| name.starts_with(start))
}

fn seconds(text: Option<&str>) -> Option<f64> {
    text?.parse::<f64>().ok().filter(|s| s.is_finite())
}

/// Reads `00:01:30.500000000`, as Matroska files write lengths.
fn clock_seconds(text: &str) -> Option<f64> {
    let mut parts = text.trim().splitn(3, ':').map(|part| seconds(Some(part)));
    Some(parts.next()?? * 3600.0 + parts.next()?? * 60.0 + parts.next()??)
}

/// How long the file lasts in seconds, up to the end of the last stream a result can keep: picture
/// subtitles or data that go on after the picture and the sound would make every whole result
/// look cut short. The file's own length when any of those streams doesn't tell its own.
fn kept_duration(format: &RawFormat, streams: &[Stream], ends: &[Option<f64>]) -> Option<f64> {
    let whole = seconds(format.duration.as_deref()).filter(|&d| d > 0.0)?;
    let start = seconds(format.start_time.as_deref()).unwrap_or(0.0);
    let last = streams
        .iter()
        .zip(ends)
        .filter(|(stream, _)| !stream.attached_pic && plan::can_keep(stream))
        .map(|(_, end)| *end)
        .try_fold(0.0, |last: f64, end| end.map(|end| last.max(end - start)));
    Some(
        last.filter(|&last| last > 0.0)
            .map_or(whole, |last| last.min(whole)),
    )
}

fn parse(json: &[u8]) -> Result<MediaInfo, ProbeError> {
    let raw: RawOutput = serde_json::from_slice(json)?;
    let ends: Vec<_> = raw.streams.iter().map(RawStream::end).collect();
    let streams: Vec<_> = raw
        .streams
        .into_iter()
        .map(|s| Stream {
            has_alpha: s.has_alpha(),
            index: s.index,
            kind: match s.codec_type.as_str() {
                "video" => StreamKind::Video,
                "audio" => StreamKind::Audio,
                "subtitle" => StreamKind::Subtitle,
                "data" => StreamKind::Data,
                "attachment" => StreamKind::Attachment,
                _ => StreamKind::Other,
            },
            attached_pic: s.disposition.get("attached_pic") == Some(&1),
            codec: s.codec_name,
            channels: s.channels,
            frame_rate: Rate::parse(&s.avg_frame_rate).or_else(|| Rate::parse(&s.r_frame_rate)),
            bit_rate: s.bit_rate.and_then(|b| b.parse().ok()).filter(|&b| b > 0),
            size: s.width.zip(s.height).filter(|&(w, h)| w > 0 && h > 0),
            pixel_format: s.pix_fmt.filter(|format| !format.is_empty()),
            undecodable: false,
        })
        .collect();
    let duration = kept_duration(&raw.format, &streams, &ends)
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());
    Ok(MediaInfo {
        duration,
        streams,
        still_picture: is_still_picture(&raw.format.format_name),
        tag_keys: raw.format.tags.into_keys().collect(),
    })
}

/// Whether FFmpeg read the file with one of its readers of still pictures: `image2`, or one named
/// after the kind of picture (`j2k_pipe`, `psd_pipe`). `tty` draws a text file.
fn is_still_picture(format_name: &str) -> bool {
    matches!(format_name, "image2" | "tty") || format_name.ends_with("_pipe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_which_pictures_can_be_transparent() {
        let has_alpha = |stream: &str| {
            let json = format!(r#"{{"streams": [{{"index": 0, {stream}}}]}}"#);
            parse(json.as_bytes()).unwrap().streams[0].has_alpha
        };
        for yes in [
            r#""pix_fmt": "yuva444p12le""#,
            r#""pix_fmt": "argb""#,
            r#""pix_fmt": "gbrap10le""#,
            r#""pix_fmt": "yuv420p", "tags": {"alpha_mode": "1"}"#,
            r#""pix_fmt": "yuv420p", "view_ids_available": "0,0""#,
        ] {
            assert!(has_alpha(yes), "{yes}");
        }
        for no in [
            r#""pix_fmt": "yuv420p""#,
            r#""pix_fmt": "yuv420p", "view_ids_available": """#,
            // A video in 3D: one view for each eye.
            r#""pix_fmt": "yuv420p", "view_ids_available": "0,1""#,
            r#""pix_fmt": "yuv420p", "tags": {"alpha_mode": "0"}"#,
            r#""pix_fmt": "bgr0""#,
            r#""pix_fmt": "gbrp""#,
            r#""codec_name": "aac""#,
        ] {
            assert!(!has_alpha(no), "{no}");
        }
    }

    #[test]
    fn parses_streams_duration_and_tags() {
        let json = br#"{
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "h264", "width": 3840, "height": 2160, "pix_fmt": "yuv420p10le",
                 "avg_frame_rate": "60000/1001", "r_frame_rate": "60/1", "disposition": {"attached_pic": 0}},
                {"index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2,
                 "avg_frame_rate": "0/0", "bit_rate": "128000"},
                {"index": 2, "codec_type": "data"},
                {"index": 3, "codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}}
            ],
            "format": {"duration": "12.500000", "tags": {"com.apple.quicktime.make": "Apple", "title": "x"}}
        }"#;
        let info = parse(json).unwrap();
        assert_eq!(info.duration, Some(Duration::from_millis(12_500)));
        assert_eq!(info.streams.len(), 4);
        assert_eq!(info.streams[1].channels, Some(2));
        let video = &info.streams[0];
        assert_eq!(
            video.frame_rate,
            Some(Rate {
                num: 60000,
                den: 1001
            })
        );
        assert_eq!(video.size, Some((3840, 2160)));
        assert_eq!(video.pixel_format.as_deref(), Some("yuv420p10le"));
        assert_eq!(info.streams[1].size, None);
        assert_eq!(info.streams[1].frame_rate, None);
        assert_eq!(info.streams[1].bit_rate, Some(128_000));
        assert_eq!(info.streams[2].kind, StreamKind::Data);
        assert_eq!(info.streams[2].codec, "");
        assert!(info.streams[3].attached_pic);
        assert!(info.has_video());
        assert_eq!(info.tag_keys, ["com.apple.quicktime.make", "title"]);
    }

    #[test]
    fn missing_or_invalid_duration_is_none() {
        for json in [
            &br#"{"format": {}}"#[..],
            br#"{"format": {"duration": "N/A"}}"#,
        ] {
            assert_eq!(parse(json).unwrap().duration, None);
        }
    }

    /// The length of a file that says it lasts 60 seconds and starts at `start`, holding `streams`.
    fn lasts(start: &str, streams: &str) -> f64 {
        let json = format!(
            r#"{{"streams": [{streams}], "format": {{"start_time": "{start}", "duration": "60.0"}}}}"#
        );
        parse(json.as_bytes())
            .unwrap()
            .duration
            .unwrap()
            .as_secs_f64()
    }

    #[test]
    fn what_a_result_never_keeps_doesnt_make_the_video_longer() {
        let video = r#"{"index": 0, "codec_type": "video", "codec_name": "h264", "start_time": "1.0", "duration": "5.0"}"#;
        let late_audio = r#"{"index": 1, "codec_type": "audio", "codec_name": "aac", "start_time": "11.0", "duration": "4.0"}"#;
        let silent_audio = r#"{"index": 1, "codec_type": "audio", "codec_name": "aac"}"#;
        let tagged_audio = r#"{"index": 1, "codec_type": "audio", "codec_name": "aac", "tags": {"DURATION-eng": "00:00:30.500000000"}}"#;
        let pictures = r#"{"index": 2, "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle", "duration": "60.0"}"#;
        let text =
            r#"{"index": 2, "codec_type": "subtitle", "codec_name": "subrip", "duration": "60.0"}"#;
        let with = |streams: &[&str]| lasts("1.0", &streams.join(","));
        assert_eq!(with(&[video, pictures]), 5.0);
        assert_eq!(with(&[video, late_audio, pictures]), 14.0);
        assert_eq!(with(&[video, tagged_audio, pictures]), 29.5);
        // What is kept counts, and so does what doesn't tell how long it is.
        assert_eq!(with(&[video, text]), 59.0);
        assert_eq!(with(&[video, silent_audio, pictures]), 60.0);
        assert_eq!(with(&[pictures]), 60.0);
    }

    #[test]
    fn cover_art_alone_is_not_video() {
        let json = br#"{"streams": [{"index": 0, "codec_type": "video", "codec_name": "png", "disposition": {"attached_pic": 1}}]}"#;
        assert!(!parse(json).unwrap().has_video());
    }

    #[test]
    fn file_url_keeps_path_exactly() {
        let url = file_url(Path::new(r"C:\Vídeos\Mi cumpleaños 🎂.mp4"));
        assert_eq!(url, r"file:C:\Vídeos\Mi cumpleaños 🎂.mp4");
    }
}
