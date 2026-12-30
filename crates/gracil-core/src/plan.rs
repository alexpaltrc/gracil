//! Turning a probed source into FFmpeg arguments.
//!
//! Everything here is pure, so the exact command Gracil runs is covered by unit tests. Encoder
//! settings and the size, frame-rate and audio rules come from Gracil's quality standard
//! ([`crate::standard`], ADR 0028); each video's level comes from the quality search. The rest of
//! the decisions keep as much of the source as the output can hold, and drop the rest instead of
//! rejecting the video (spec §41, §44).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::capabilities::{Capabilities, VideoEncoder};
use crate::media;
use crate::probe::{MediaInfo, Rate, Stream, StreamKind, file_url};
use crate::share;
use crate::standard;

/// Every compressed video is an MP4, whatever it was before (ADR 0012).
///
/// Extension for the compressed file: `mp4`, keeping the source's spelling when it already is
/// one (so `Clip.MP4` stays `Clip.MP4` and is replaced in place rather than renamed).
pub fn output_extension(source: &Path) -> OsString {
    media::keep_spelling(source, &["mp4"], "mp4")
}

/// Audio MP4 holds as is; anything else is converted to AAC.
fn mp4_can_copy_audio(codec: &str) -> bool {
    matches!(
        codec,
        "aac" | "mp3" | "ac3" | "eac3" | "alac" | "opus" | "flac"
    )
}

/// How much of the source an attempt tries to carry over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preservation {
    /// Every stream and all metadata the output container can hold.
    Full,
    /// Video and audio (re-encoded to AAC) plus metadata. Used only after `Full` failed.
    Essential,
}

/// One way of compressing a file. A job tries [`attempts`] in order until one succeeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attempt {
    pub encoder: VideoEncoder,
    pub hw_decode: bool,
    pub preservation: Preservation,
}

/// Attempts in order of preference. Each step gives up a little (GPU decoding, secondary streams,
/// the GPU encoder) so that any video FFmpeg can read ends up compressed.
pub fn attempts(capabilities: Capabilities) -> Vec<Attempt> {
    use Preservation::{Essential, Full};
    use VideoEncoder::{Nvenc, X265};
    let attempt = |encoder, hw_decode, preservation| Attempt {
        encoder,
        hw_decode,
        preservation,
    };
    match capabilities.encoder {
        Nvenc => {
            let mut list = Vec::with_capacity(4);
            if capabilities.card_decode {
                list.push(attempt(Nvenc, true, Full));
            }
            list.extend([
                attempt(Nvenc, false, Full),
                attempt(Nvenc, false, Essential),
                attempt(X265, false, Essential),
            ]);
            list
        }
        // Quick Sync and AMF read frames decoded by the processor (ADR 0052), after their own
        // card's decoding where its test passed (ADR 0065).
        card @ (VideoEncoder::Qsv | VideoEncoder::Amf) => {
            let mut list = Vec::with_capacity(4);
            if capabilities.card_decode {
                list.push(attempt(card, true, Full));
            }
            list.extend([
                attempt(card, false, Full),
                attempt(card, false, Essential),
                attempt(X265, false, Essential),
            ]);
            list
        }
        X265 => vec![attempt(X265, false, Full), attempt(X265, false, Essential)],
    }
}

/// [`attempts`] for the video `info` describes. Frames decoded on the card go to its encoder as
/// they are, and a picture with more color detail than 4:2:0 would come out as a kind of HEVC many
/// phones, televisions and browsers can't play: those are decoded on the processor, where they are
/// converted first.
pub fn attempts_for(capabilities: Capabilities, info: &MediaInfo) -> Vec<Attempt> {
    let fuller_color = info
        .streams
        .iter()
        .filter(|stream| stream.kind == StreamKind::Video && !stream.attached_pic)
        .filter_map(|stream| stream.pixel_format.as_deref())
        .any(|format| !standard::is_420(format));
    let mut list = attempts(capabilities);
    list.retain(|attempt| !(attempt.hw_decode && fuller_color));
    list
}

/// How an attempt failed, which says whether another one is worth its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Before anything was encoded, or the tool stopped answering.
    Nowhere,
    /// With part of the video already encoded.
    Partway,
    /// The tool said it ended well, but the result isn't the whole video.
    Incomplete,
}

/// Which of `attempts` comes after the one at `at` failed, if any is worth trying.
pub fn after_failure(attempts: &[Attempt], at: usize, failure: Failure) -> Option<usize> {
    let failed = attempts.get(at)?;
    let next = match failure {
        _ if failed.hw_decode => at + 1,
        Failure::Nowhere => at + 1,
        // The card gave up in the middle (its driver was reset, another program took its
        // memory): the processor does it instead. Another try on the card would likely end the
        // same way after just as long.
        Failure::Partway if failed.encoder != VideoEncoder::X265 => attempts
            .iter()
            .position(|attempt| attempt.encoder == VideoEncoder::X265)?,
        // The source itself is damaged there: any other attempt would stop at the same place.
        Failure::Partway | Failure::Incomplete => return None,
    };
    (next < attempts.len()).then_some(next)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamAction {
    /// With the frame rate it leaves with; `None` keeps the source's.
    EncodeVideo(Option<Rate>),
    Copy,
    ToMovText,
    ToAac {
        kbps: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappedStream {
    pub source_index: u32,
    pub action: StreamAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodePlan {
    pub input: PathBuf,
    pub output: PathBuf,
    pub attempt: Attempt,
    pub streams: Vec<MappedStream>,
    /// Source streams left out because the output cannot hold them. Logged, never shown.
    pub dropped: Vec<u32>,
    /// iPhone-style `com.apple.*` keys only survive when written as `mdta` metadata.
    pub keep_apple_metadata: bool,
    /// What the encoders support on this computer.
    pub capabilities: Capabilities,
    /// CQ for NVENC, ICQ for Quick Sync, QP for AMF, CRF for x265.
    pub level: u8,
    /// The encoded video's width and height as stored, when the source says.
    pub picture: Option<(u32, u32)>,
}

impl EncodePlan {
    pub fn new(
        input: &Path,
        output: &Path,
        info: &MediaInfo,
        attempt: Attempt,
        capabilities: Capabilities,
        level: u8,
    ) -> Self {
        let mut streams = Vec::with_capacity(info.streams.len());
        let mut dropped = Vec::new();
        let mut picture = None;
        // Audio FFmpeg can't decode can't be converted, and MP4 can't hold it as it is: the
        // spatial audio iPhones record next to an ordinary track. It is left out while another
        // track keeps the sound; a video whose only sound it is fails rather than go silent.
        let other_audio = info
            .streams
            .iter()
            .any(|s| s.kind == StreamKind::Audio && !s.undecodable);
        for stream in &info.streams {
            let action = if stream.undecodable && other_audio {
                None
            } else {
                stream_action(stream, attempt.preservation)
            };
            if let Some(StreamAction::EncodeVideo(_)) = action
                && picture.is_none()
            {
                picture = stream.size;
            }
            match action {
                Some(action) => streams.push(MappedStream {
                    source_index: stream.index,
                    action,
                }),
                None => dropped.push(stream.index),
            }
        }
        Self {
            input: input.to_owned(),
            output: output.to_owned(),
            attempt,
            streams,
            dropped,
            keep_apple_metadata: info.tag_keys.iter().any(|k| k.starts_with("com.apple.")),
            capabilities,
            level,
            picture,
        }
    }

    /// The first video that is encoded, with what happens to its frame rate.
    pub fn main_video(&self) -> Option<(u32, Option<Rate>)> {
        self.streams.iter().find_map(|s| match s.action {
            StreamAction::EncodeVideo(rate) => Some((s.source_index, rate)),
            _ => None,
        })
    }

    /// The complete FFmpeg argument list. The output file must already exist (Gracil reserves it),
    /// which is why `-y` is safe here.
    pub fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = Vec::with_capacity(32 + self.streams.len() * 12);
        let mut push = |values: &[&str]| args.extend(values.iter().map(OsString::from));

        push(&["-hide_banner", "-nostdin", "-v", "error", "-nostats"]);
        push(&["-progress", "pipe:1", "-y"]);
        push(&["-max_error_rate", MAX_ERROR_RATE]);
        // Keep the pixels as recorded and carry the rotation over as metadata (spec §41). It also
        // keeps a rotation filter from running on GPU frames, which it cannot do.
        push(&["-noautorotate"]);
        if let Some(decoding) =
            card_decoding(self.attempt.encoder).filter(|_| self.attempt.hw_decode)
        {
            push(&["-hwaccel", decoding.hwaccel]);
            push(&["-hwaccel_output_format", decoding.frames]);
        }
        push(&["-i"]);
        args.push(file_url(&self.input));

        for stream in &self.streams {
            args.push("-map".into());
            args.push(format!("0:{}", stream.source_index).into());
        }
        // Explicit global mapping: FFmpeg's default mapping leaves out `creation_time`.
        args.extend(["-map_metadata", "0", "-map_chapters", "0"].map(OsString::from));
        for (out, stream) in self.streams.iter().enumerate() {
            args.push(format!("-map_metadata:s:{out}").into());
            args.push(format!("0:s:{}", stream.source_index).into());
        }

        for (out, stream) in self.streams.iter().enumerate() {
            self.push_codec_args(&mut args, out, stream.action);
        }

        if self.keep_apple_metadata {
            args.extend(["-movflags", "+use_metadata_tags"].map(OsString::from));
        }
        args.extend(["-f", "mp4"].map(OsString::from));
        args.push(file_url(&self.output));
        args
    }

    fn push_codec_args(&self, args: &mut Vec<OsString>, out: usize, action: StreamAction) {
        let option = |args: &mut Vec<OsString>, name: &str, value: &str| {
            args.push(format!("-{name}:{out}").into());
            args.push(value.into());
        };
        match action {
            StreamAction::EncodeVideo(rate) => {
                let (encoder, capabilities) = (self.attempt.encoder, &self.capabilities);
                let filters = video_filters(rate, self.attempt.hw_decode, encoder, capabilities);
                let filters: Vec<String> = filters.rate.into_iter().chain(filters.format).collect();
                if !filters.is_empty() {
                    option(args, "filter", &filters.join(","));
                }
                args.extend(video_codec_args(
                    encoder,
                    capabilities,
                    self.level,
                    out,
                    self.picture,
                ));
            }
            StreamAction::Copy => option(args, "c", "copy"),
            StreamAction::ToMovText => option(args, "c", "mov_text"),
            StreamAction::ToAac { kbps } => {
                option(args, "c", "aac");
                option(args, "b", &format!("{kbps}k"));
            }
        }
    }
}

/// The filters for one encoded video, in order: its frame rate, then its pixel format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VideoFilters {
    pub rate: Option<String>,
    pub format: Option<String>,
}

/// Frame rate and pixel format for one encoded video. `gpu_frames` means the frames are still on
/// the card that decoded them: NVENC reads them as they are, Quick Sync and AMF have them changed
/// to the pixel format they encode there (ADR 0065).
pub(crate) fn video_filters(
    rate: Option<Rate>,
    gpu_frames: bool,
    encoder: VideoEncoder,
    capabilities: &Capabilities,
) -> VideoFilters {
    let ten_bit = capabilities.ten_bit(encoder);
    VideoFilters {
        rate: rate.map(|rate| format!("fps={}/{}", rate.num, rate.den)),
        format: if gpu_frames {
            card_conversion(encoder, ten_bit)
        } else {
            Some(format!(
                "format={}",
                standard::pixel_format(ten_bit, encoder)
            ))
        },
    }
}

/// How a graphics card decodes video for its own encoder (ADR 0065).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CardDecoding {
    /// FFmpeg's `-hwaccel`.
    pub hwaccel: &'static str,
    /// FFmpeg's `-hwaccel_output_format`, which keeps the frames on the card.
    pub frames: &'static str,
    /// The filter that changes the frames' pixel format on the card, when its encoder needs that.
    pub converter: Option<&'static str>,
}

/// How the card that encodes with `encoder` decodes for it: CUDA for NVENC, Quick Sync's own,
/// and Direct3D 11 for AMF. `None` for x265.
pub(crate) fn card_decoding(encoder: VideoEncoder) -> Option<CardDecoding> {
    let (hwaccel, frames, converter) = match encoder {
        VideoEncoder::Nvenc => ("cuda", "cuda", None),
        VideoEncoder::Qsv => ("qsv", "qsv", Some("scale_qsv")),
        // AMF takes Direct3D 11 frames as they are: `scale_d3d11` couldn't create its picture with
        // the bundled FFmpeg on the NVIDIA computer it could be tried on, even for 8-bit; the test
        // decode tells whether AMF takes them (ADR 0065).
        VideoEncoder::Amf => ("d3d11va", "d3d11", None),
        VideoEncoder::X265 => return None,
    };
    Some(CardDecoding {
        hwaccel,
        frames,
        converter,
    })
}

/// The filter that brings frames decoded on the card to the pixel format `encoder` encodes there,
/// 10-bit or not; `None` when they need none, as for NVENC (`-highbitdepth` takes care of it).
pub(crate) fn card_conversion(encoder: VideoEncoder, ten_bit: bool) -> Option<String> {
    let converter = card_decoding(encoder)?.converter?;
    let format = if ten_bit { "p010" } else { "nv12" };
    Some(format!("{converter}=format={format}"))
}

/// The video encoder and its options for output stream `out`, at `level`, for a picture of
/// `picture` pixels.
pub(crate) fn video_codec_args(
    encoder: VideoEncoder,
    capabilities: &Capabilities,
    level: u8,
    out: usize,
    picture: Option<(u32, u32)>,
) -> Vec<OsString> {
    let options: Vec<(&str, String)> = match encoder {
        VideoEncoder::X265 => {
            let lean = standard::x265_lean(picture, share::free_memory());
            standard::x265_options(share::threads_for_one(), lean).into()
        }
        _ => capabilities
            .hardware
            .options(encoder)
            .iter()
            .map(|&(n, v)| (n, v.to_owned()))
            .collect(),
    };
    // `hvc1` is the HEVC tag Apple devices and Windows players expect.
    [("c", encoder.name().to_owned())]
        .into_iter()
        .chain(options)
        .chain(standard::level_options(encoder, level))
        .chain([("tag", "hvc1".to_owned())])
        .flat_map(|(name, value)| [format!("-{name}:{out}").into(), value.into()])
        .collect()
}

/// How much of a stream may be unreadable before FFmpeg gives up on the file. With its own limit,
/// two thirds, a file with half its picture missing (a download cut short, a failing drive) still
/// ends as a success that lasts as long as the original. A few damaged seconds do pass: they look
/// the same in the original.
const MAX_ERROR_RATE: &str = "0.1";

const TEXT_SUBTITLES: [&str; 6] = ["mov_text", "subrip", "srt", "ass", "ssa", "webvtt"];

/// Whether a result can hold `stream`, as it is or converted.
pub(crate) fn can_keep(stream: &Stream) -> bool {
    stream_action(stream, Preservation::Full).is_some()
}

/// What to do with one source stream, or `None` to leave it out.
fn stream_action(stream: &Stream, preservation: Preservation) -> Option<StreamAction> {
    let codec = stream.codec.as_str();
    let essential = preservation == Preservation::Essential;
    let to_aac = || StreamAction::ToAac {
        kbps: standard::aac_kbps(stream.channels),
    };
    match stream.kind {
        StreamKind::Video if !stream.attached_pic => {
            Some(StreamAction::EncodeVideo(standard::output_rate(stream)))
        }
        StreamKind::Audio if essential || standard::audio_is_heavy(stream) => Some(to_aac()),
        StreamKind::Audio if mp4_can_copy_audio(codec) => Some(StreamAction::Copy),
        StreamKind::Audio => Some(to_aac()),
        _ if essential => None,
        StreamKind::Video => matches!(codec, "mjpeg" | "png").then_some(StreamAction::Copy),
        StreamKind::Subtitle if codec == "mov_text" => Some(StreamAction::Copy),
        StreamKind::Subtitle => TEXT_SUBTITLES
            .contains(&codec)
            .then_some(StreamAction::ToMovText),
        // Bitmap subtitles, fonts and data tracks have no place in MP4.
        StreamKind::Attachment | StreamKind::Data | StreamKind::Other => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standard::HardwareLevel;
    use StreamAction::*;

    const SAME: StreamAction = EncodeVideo(None);

    fn stream(index: u32, kind: StreamKind, codec: &str) -> Stream {
        Stream {
            index,
            kind,
            codec: codec.into(),
            ..Stream::default()
        }
    }

    fn cover(index: u32, codec: &str) -> Stream {
        Stream {
            attached_pic: true,
            ..stream(index, StreamKind::Video, codec)
        }
    }

    fn info(streams: Vec<Stream>) -> MediaInfo {
        MediaInfo {
            duration: None,
            streams,
            tag_keys: Vec::new(),
            still_picture: false,
        }
    }

    fn nvenc_full() -> Attempt {
        Attempt {
            encoder: VideoEncoder::Nvenc,
            hw_decode: true,
            preservation: Preservation::Full,
        }
    }

    fn capabilities(nvenc: HardwareLevel) -> Capabilities {
        Capabilities {
            encoder: VideoEncoder::Nvenc,
            card_decode: true,
            hardware: nvenc,
            x265_10bit: true,
            vmaf: true,
            vmaf_cuda: false,
        }
    }

    fn plan(info: &MediaInfo, attempt: Attempt) -> EncodePlan {
        EncodePlan::new(
            Path::new(r"C:\in\a.mov"),
            Path::new(r"C:\in\a.part"),
            info,
            attempt,
            capabilities(HardwareLevel::Full),
            standard::fallback_level(attempt.encoder),
        )
    }

    #[test]
    fn a_card_that_gives_up_midway_leaves_the_video_to_the_processor() {
        use Failure::*;
        for encoder in [
            VideoEncoder::Nvenc,
            VideoEncoder::Qsv,
            VideoEncoder::Amf,
            VideoEncoder::X265,
        ] {
            let attempts = attempts(Capabilities {
                encoder,
                ..capabilities(HardwareLevel::Full)
            });
            let last = attempts.len() - 1;
            for (at, attempt) in attempts.iter().enumerate() {
                let next = |failure| after_failure(&attempts, at, failure);
                let one_more = (at < last).then_some(at + 1);
                assert_eq!(next(Nowhere), one_more, "{attempt:?}");
                let on_card = attempt.encoder != VideoEncoder::X265;
                let (partway, incomplete) = match (attempt.hw_decode, on_card) {
                    (true, _) => (one_more, one_more),
                    (false, true) => (Some(last), None),
                    (false, false) => (None, None),
                };
                assert_eq!(next(Partway), partway, "{attempt:?}");
                assert_eq!(next(Incomplete), incomplete, "{attempt:?}");
            }
        }
    }

    fn actions(plan: &EncodePlan) -> Vec<(u32, StreamAction)> {
        plan.streams
            .iter()
            .map(|s| (s.source_index, s.action))
            .collect()
    }

    fn joined(plan: &EncodePlan) -> String {
        plan.args()
            .iter()
            .map(|a| a.to_str().unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn every_output_is_mp4() {
        let cases = [
            ("a.mp4", "mp4"),
            ("a.MP4", "MP4"),
            ("a.m4v", "mp4"),
            ("a.MOV", "mp4"),
            ("a.mkv", "mp4"),
            ("a.avi", "mp4"),
            ("noext", "mp4"),
        ];
        for (name, expected) in cases {
            assert_eq!(output_extension(Path::new(name)), expected, "{name}");
        }
    }

    #[test]
    fn standard_nvenc_settings() {
        let info = info(vec![
            stream(0, StreamKind::Video, "h264"),
            stream(1, StreamKind::Audio, "aac"),
        ]);
        let args = joined(&plan(&info, nvenc_full()));
        assert!(args.contains(
            "-c:0 hevc_nvenc -preset:0 p7 -tune:0 hq -rc:0 vbr -b:0 0 -profile:0 main10 \
             -highbitdepth:0 1 -rc-lookahead:0 32 -bf:0 4 -b_ref_mode:0 middle \
             -multipass:0 fullres -cq:0 27 -tag:0 hvc1"
        ));
        assert!(args.contains("-c:1 copy"));
        assert!(args.contains("-noautorotate -hwaccel cuda -hwaccel_output_format cuda -i file:"));
        assert!(
            !args.contains("-filter"),
            "frames on the GPU need no conversion"
        );
        assert!(args.ends_with(r"-f mp4 file:C:\in\a.part"));
    }

    #[test]
    fn older_gpus_get_the_reference_settings() {
        let info = info(vec![stream(0, StreamKind::Video, "h264")]);
        let mut plan = plan(&info, nvenc_full());
        plan.capabilities = capabilities(HardwareLevel::Legacy);
        plan.level = 31;
        let args = joined(&plan);
        assert!(args.contains(
            "-c:0 hevc_nvenc -preset:0 p6 -tune:0 hq -rc:0 vbr -b:0 0 -cq:0 31 -tag:0 hvc1"
        ));
    }

    #[test]
    fn large_fast_videos_keep_their_size_and_slow_down() {
        let mut source = stream(0, StreamKind::Video, "h264");
        source.frame_rate = Some(Rate { num: 60, den: 1 });
        let info = info(vec![source]);

        let on_gpu = joined(&plan(&info, nvenc_full()));
        assert!(on_gpu.contains("-filter:0 fps=30/1 -c:0"));

        let software = Attempt {
            hw_decode: false,
            ..nvenc_full()
        };
        let on_cpu = joined(&plan(&info, software));
        assert!(on_cpu.contains("-filter:0 fps=30/1,format=p010le"));
    }

    #[test]
    fn metadata_and_chapters_are_mapped_explicitly() {
        let info = info(vec![
            stream(0, StreamKind::Data, "bin_data"),
            stream(1, StreamKind::Video, "h264"),
            stream(2, StreamKind::Audio, "aac"),
        ]);
        let args = joined(&plan(&info, nvenc_full()));
        assert!(args.contains("-map 0:1 -map 0:2 -map_metadata 0 -map_chapters 0"));
        assert!(args.contains("-map_metadata:s:0 0:s:1 -map_metadata:s:1 0:s:2"));
        assert!(!args.contains("0:0"));
    }

    #[test]
    fn intel_and_amd_cards_get_their_own_settings() {
        let info = info(vec![stream(0, StreamKind::Video, "h264")]);
        let on = |encoder| Attempt {
            encoder,
            hw_decode: false,
            preservation: Preservation::Full,
        };

        let intel = joined(&plan(&info, on(VideoEncoder::Qsv)));
        assert!(intel.contains(
            "-filter:0 format=p010le -c:0 hevc_qsv -preset:0 veryslow -profile:0 main10 \
             -extbrc:0 1 -look_ahead_depth:0 40 -b_strategy:0 1 -adaptive_i:0 1 \
             -adaptive_b:0 1 -global_quality:0 24 -tag:0 hvc1"
        ));

        let amd = joined(&plan(&info, on(VideoEncoder::Amf)));
        assert!(amd.contains(
            "-filter:0 format=p010le -c:0 hevc_amf -usage:0 transcoding -quality:0 quality \
             -rc:0 cqp -profile:0 main10 -bitdepth:0 10 -qp_i:0 27 -qp_p:0 27 -tag:0 hvc1"
        ));
        for args in [intel, amd] {
            assert!(!args.contains("hwaccel"));
        }
    }

    #[test]
    fn x265_without_gpu_decoding() {
        let attempt = Attempt {
            encoder: VideoEncoder::X265,
            hw_decode: false,
            preservation: Preservation::Full,
        };
        let info = info(vec![stream(0, StreamKind::Video, "h264")]);
        let args = joined(&plan(&info, attempt));
        assert!(args.contains("-filter:0 format=yuv420p10le -c:0 libx265 -preset:0 medium"));
        assert!(args.contains("-crf:0 26 -tag:0 hvc1"));
        assert!(!args.contains("hwaccel"));
    }

    #[test]
    fn mp4_keeps_what_it_can_and_drops_the_rest() {
        let mut flac = stream(3, StreamKind::Audio, "flac");
        flac.channels = Some(6);
        let info = info(vec![
            stream(0, StreamKind::Video, "h264"),
            stream(1, StreamKind::Audio, "aac"),
            stream(2, StreamKind::Audio, "pcm_s16le"),
            flac,
            stream(4, StreamKind::Subtitle, "subrip"),
            stream(5, StreamKind::Subtitle, "hdmv_pgs_subtitle"),
            stream(6, StreamKind::Data, ""),
            cover(7, "mjpeg"),
            cover(8, "bmp"),
            stream(9, StreamKind::Attachment, "ttf"),
        ]);
        let plan = plan(&info, nvenc_full());
        assert_eq!(
            actions(&plan),
            [
                (0, SAME),
                (1, Copy),
                (2, ToAac { kbps: 128 }),
                (3, ToAac { kbps: 384 }),
                (4, ToMovText),
                (7, Copy),
            ]
        );
        assert_eq!(plan.dropped, [5, 6, 8, 9]);
    }

    #[test]
    fn mkv_sources_keep_what_mp4_can_hold() {
        let info = info(vec![
            stream(0, StreamKind::Video, "hevc"),
            stream(1, StreamKind::Audio, "dts"),
            stream(2, StreamKind::Subtitle, "hdmv_pgs_subtitle"),
            stream(3, StreamKind::Subtitle, "ass"),
            stream(4, StreamKind::Subtitle, "mov_text"),
            stream(5, StreamKind::Attachment, "ttf"),
        ]);
        let plan = plan(&info, nvenc_full());
        assert_eq!(
            actions(&plan),
            [
                (0, SAME),
                (1, ToAac { kbps: 128 }),
                (3, ToMovText),
                (4, Copy)
            ]
        );
        assert_eq!(plan.dropped, [2, 5]);
    }

    #[test]
    fn essential_keeps_only_video_and_aac_audio() {
        let mut surround = stream(1, StreamKind::Audio, "ac3");
        surround.channels = Some(6);
        let info = info(vec![
            stream(0, StreamKind::Video, "h264"),
            surround,
            stream(2, StreamKind::Subtitle, "mov_text"),
            cover(3, "mjpeg"),
        ]);
        let attempt = Attempt {
            preservation: Preservation::Essential,
            ..nvenc_full()
        };
        let plan = plan(&info, attempt);
        assert_eq!(actions(&plan), [(0, SAME), (1, ToAac { kbps: 384 })]);
        assert_eq!(plan.dropped, [2, 3]);
        assert!(joined(&plan).contains("-c:1 aac -b:1 384k"));
    }

    #[test]
    fn audio_ffmpeg_cant_read_is_left_out_while_other_sound_remains() {
        let spatial = Stream {
            undecodable: true,
            ..stream(1, StreamKind::Audio, "apple_apac")
        };
        let iphone = info(vec![
            stream(0, StreamKind::Video, "hevc"),
            spatial.clone(),
            stream(2, StreamKind::Audio, "aac"),
        ]);
        for attempt in [
            nvenc_full(),
            Attempt {
                preservation: Preservation::Essential,
                ..nvenc_full()
            },
        ] {
            let plan = plan(&iphone, attempt);
            assert_eq!(plan.dropped, [1]);
            assert_eq!(plan.streams.len(), 2);
        }

        // As the only sound it is kept, and the video fails rather than go silent.
        let only = info(vec![stream(0, StreamKind::Video, "hevc"), spatial]);
        assert!(plan(&only, nvenc_full()).dropped.is_empty());
    }

    #[test]
    fn apple_metadata_kept_only_when_present() {
        let mut iphone = info(vec![stream(0, StreamKind::Video, "hevc")]);
        iphone.tag_keys = vec!["com.apple.quicktime.make".into()];
        assert!(plan(&iphone, nvenc_full()).keep_apple_metadata);
        assert!(joined(&plan(&iphone, nvenc_full())).contains("+use_metadata_tags"));

        let plain = info(vec![stream(0, StreamKind::Video, "hevc")]);
        assert!(!plan(&plain, nvenc_full()).keep_apple_metadata);
    }

    #[test]
    fn unicode_paths_are_passed_untouched() {
        let info = info(vec![stream(0, StreamKind::Video, "h264")]);
        let plan = EncodePlan::new(
            Path::new(r"C:\日本語\Mi cumpleaños 🎂 (it's).mp4"),
            Path::new(r"C:\日本語\out.part"),
            &info,
            nvenc_full(),
            capabilities(HardwareLevel::Full),
            27,
        );
        let args = plan.args();
        assert!(args.contains(&OsString::from(
            r"file:C:\日本語\Mi cumpleaños 🎂 (it's).mp4"
        )));
    }

    #[test]
    fn attempt_order_with_full_nvidia_support() {
        let caps = capabilities(HardwareLevel::Full);
        let list = attempts(caps);
        assert_eq!(list.len(), 4);
        assert_eq!(list[0], nvenc_full());
        assert!(!list[1].hw_decode);
        assert_eq!(list[3].encoder, VideoEncoder::X265);
        assert_eq!(list[3].preservation, Preservation::Essential);
    }

    #[test]
    fn fuller_color_is_never_decoded_on_the_card() {
        let caps = capabilities(HardwareLevel::Full);
        let with = |format: Option<&str>| {
            let mut video = stream(0, StreamKind::Video, "h264");
            video.pixel_format = format.map(str::to_owned);
            attempts_for(caps, &info(vec![video]))
        };
        for format in ["yuv444p", "yuv422p10le", "yuvj422p", "gbrp"] {
            let list = with(Some(format));
            assert_eq!(list.len(), 3, "{format}");
            assert!(list.iter().all(|a| !a.hw_decode), "{format}");
        }
        for format in ["yuv420p", "yuvj420p", "yuv420p10le", "yuv420p12le", "nv12"] {
            assert_eq!(with(Some(format)), attempts(caps), "{format}");
        }
        assert_eq!(with(None), attempts(caps));
        // A cover never goes through the card's encoder.
        let mut art = cover(1, "mjpeg");
        art.pixel_format = Some("yuvj444p".to_owned());
        let list = attempts_for(caps, &info(vec![stream(0, StreamKind::Video, "h264"), art]));
        assert_eq!(list, attempts(caps));
    }

    #[test]
    fn attempt_order_without_nvidia() {
        let caps = Capabilities {
            encoder: VideoEncoder::X265,
            card_decode: false,
            ..capabilities(HardwareLevel::Legacy)
        };
        let list = attempts(caps);
        assert!(
            list.iter()
                .all(|a| a.encoder == VideoEncoder::X265 && !a.hw_decode)
        );
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn intel_and_amd_cards_decode_first_where_their_test_passed() {
        let info = info(vec![stream(0, StreamKind::Video, "h264")]);
        for (encoder, decoding, conversion) in [
            (
                VideoEncoder::Qsv,
                "-hwaccel qsv -hwaccel_output_format qsv",
                Some("scale_qsv=format=p010"),
            ),
            (
                VideoEncoder::Amf,
                "-hwaccel d3d11va -hwaccel_output_format d3d11",
                None,
            ),
        ] {
            let caps = Capabilities {
                encoder,
                ..capabilities(HardwareLevel::Full)
            };
            let list = attempts(caps);
            assert_eq!(list.len(), 4);
            assert!(list[0].hw_decode && list[0].encoder == encoder);
            assert!(!list[1].hw_decode && list[1].encoder == encoder);
            assert_eq!(list[3].encoder, VideoEncoder::X265);

            let mut plan = plan(&info, list[0]);
            plan.capabilities = caps;
            let args = joined(&plan);
            assert!(args.contains(&format!("-noautorotate {decoding} -i file:")));
            match conversion {
                Some(conversion) => assert!(args.contains(&format!("-filter:0 {conversion} -c:0"))),
                None => assert!(!args.contains("-filter"), "{args}"),
            }

            // 8-bit settings get 8-bit frames from Quick Sync.
            if conversion.is_none() {
                continue;
            }
            plan.capabilities.hardware = HardwareLevel::Legacy;
            assert!(joined(&plan).contains("=format=nv12 -c:0"));
        }
    }

    #[test]
    fn intel_and_amd_cards_fall_back_to_the_processor() {
        for encoder in [VideoEncoder::Qsv, VideoEncoder::Amf] {
            let caps = Capabilities {
                encoder,
                card_decode: false,
                ..capabilities(HardwareLevel::Full)
            };
            let list = attempts(caps);
            assert!(list.iter().all(|a| !a.hw_decode));
            assert_eq!(list.len(), 3);
            assert_eq!(list[0].encoder, encoder);
            assert_eq!(list[2].encoder, VideoEncoder::X265);
        }
    }
}
