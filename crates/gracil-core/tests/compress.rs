//! End-to-end compression with a real FFmpeg on synthetic videos.
//!
//! Skipped (with a note) when no FFmpeg is installed; these tests never download one.

// Test-only crate: a failed setup step should panic, helpers included.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use gracil_core::compress::{CompressError, Engine, compress};
use gracil_core::encode::JobControl;
use gracil_core::images::{self, ImageError};
use gracil_core::probe::{self, StreamKind};
use gracil_core::toolchain;

/// A fresh temporary folder, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "gracil-it-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn engine() -> Option<Engine> {
    let found = toolchain::find();
    if found.is_none() {
        eprintln!("skipped: no FFmpeg installed");
    }
    found.map(Engine::with)
}

/// Makes a three-second test video with sound. `args` are the output options.
fn make(engine: &Engine, output: &Path, args: &[&str]) {
    let status = Command::new(engine.toolchain.ffmpeg_path())
        .args(["-hide_banner", "-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", "testsrc2=s=320x240:r=30:d=3"])
        .args(["-f", "lavfi", "-i", "sine=f=440:d=3"])
        .args(args)
        .arg(output)
        .status()
        .unwrap();
    assert!(status.success(), "could not create {}", output.display());
}

fn leftovers(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".part"))
        .collect()
}

#[test]
fn compresses_and_keeps_metadata() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let plain = dir.0.join("plain.mp4");
    make(
        &engine,
        &plain,
        &[
            "-c:v",
            "libx264",
            "-c:a",
            "aac",
            "-metadata",
            "title=Cumpleaños",
            "-metadata",
            "creation_time=2024-05-01T10:00:00Z",
            "-metadata:s:a:0",
            "language=spa",
        ],
    );
    // Rotation, as phones record it, can only be added to an existing file.
    let source = dir.0.join("Mi cumpleaños 🎂.mp4");
    let status = Command::new(engine.toolchain.ffmpeg_path())
        .args([
            "-hide_banner",
            "-v",
            "error",
            "-display_rotation",
            "90",
            "-i",
        ])
        .arg(&plain)
        .args(["-map", "0", "-map_metadata", "0", "-c", "copy"])
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    let original = fs::read(&source).unwrap();

    let mut updates = Vec::new();
    let result = compress(&engine, &source, &JobControl::default(), &mut |u| {
        updates.push(u)
    })
    .unwrap();

    assert_eq!(
        fs::read(&source).unwrap(),
        original,
        "source must not change"
    );
    assert!(updates.iter().any(|u| u.fraction.is_some_and(|f| f > 0.5)));

    let output = probe::probe(&engine.toolchain, &result.temp).unwrap();
    let video = output
        .streams
        .iter()
        .find(|s| s.kind == StreamKind::Video)
        .unwrap();
    assert_eq!(video.codec, "hevc");
    assert!(
        output
            .streams
            .iter()
            .any(|s| s.kind == StreamKind::Audio && s.codec == "aac")
    );
    let duration = output.duration.unwrap();
    assert!(duration > Duration::from_millis(2_500), "{duration:?}");

    let tags = ffprobe_entries(&engine, &result.temp);
    assert!(tags.contains("title=Cumpleaños"), "{tags}");
    assert!(tags.contains("creation_time=2024-05-01T10:00:00"), "{tags}");
    assert!(tags.contains("language=spa"), "{tags}");
    assert!(
        tags.contains("rotation=-90") || tags.contains("rotation=90"),
        "{tags}"
    );
}

#[test]
fn other_containers_become_mp4_with_compatible_audio() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let source = dir.0.join("old.avi");
    make(&engine, &source, &["-c:v", "mpeg4", "-c:a", "pcm_s16le"]);

    let result = compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
    let output = probe::probe(&engine.toolchain, &result.temp).unwrap();
    assert!(output.streams.iter().any(|s| s.codec == "hevc"));
    assert!(output.streams.iter().any(|s| s.codec == "aac"));
}

#[test]
fn matroska_becomes_mp4_keeping_subtitles() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let subtitles = dir.0.join("subs.srt");
    fs::write(&subtitles, "1\n00:00:00,000 --> 00:00:02,000\nHola\n").unwrap();
    let source = dir.0.join("movie.mkv");
    make(
        &engine,
        &source,
        &[
            "-i",
            subtitles.to_str().unwrap(),
            "-map",
            "0",
            "-map",
            "1",
            "-map",
            "2",
            "-c:v",
            "libx264",
            "-c:a",
            "libopus",
        ],
    );

    let result = compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
    let output = probe::probe(&engine.toolchain, &result.temp).unwrap();
    let codecs: Vec<_> = output
        .streams
        .iter()
        .map(|s| (s.kind, s.codec.as_str()))
        .collect();
    assert_eq!(
        codecs,
        [
            (StreamKind::Video, "hevc"),
            (StreamKind::Audio, "opus"),
            (StreamKind::Subtitle, "mov_text")
        ]
    );
    assert!(ffprobe_entries(&engine, &result.temp).contains("format_name=mov,mp4"));
}

/// Picture subtitles (PGS) that say nothing, at each of these seconds.
fn picture_subtitles(seconds: &[u32]) -> Vec<u8> {
    let mut file = Vec::new();
    for second in seconds {
        let parts: [(u8, &[u8]); 3] = [
            (0x16, &[1, 0x40, 0, 0xf0, 0x10, 0, 1, 0x80, 0, 0, 0]),
            (0x17, &[1, 0, 0, 0, 0, 1, 0x40, 0, 0xf0]),
            (0x80, &[]),
        ];
        for (kind, contents) in parts {
            file.extend(b"PG");
            file.extend((second * 90_000).to_be_bytes());
            file.extend([0; 4]);
            file.push(kind);
            file.extend((contents.len() as u16).to_be_bytes());
            file.extend(contents);
        }
    }
    file
}

#[test]
fn subtitles_left_out_that_last_longer_than_the_video_dont_stop_it() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let subtitles = dir.0.join("subs.sup");
    fs::write(&subtitles, picture_subtitles(&[0, 60])).unwrap();
    let source = dir.0.join("movie.mkv");
    let options = "-map 0 -map 1 -map 2 -c:v libx264 -c:a aac -c:s copy";
    let mut args = vec!["-i", subtitles.to_str().unwrap()];
    args.extend(options.split(' '));
    make(&engine, &source, &args);

    let result = compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
    let output = probe::probe(&engine.toolchain, &result.temp).unwrap();
    assert!(output.streams.iter().any(|s| s.codec == "hevc"));
    assert!(output.duration.unwrap().as_secs() < 5);
}

#[test]
fn cancelling_leaves_nothing_behind() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let source = dir.0.join("cancel.mp4");
    make(&engine, &source, &["-c:v", "libx264", "-c:a", "aac"]);

    let control = JobControl::default();
    let canceller = control.clone();
    let result = compress(&engine, &source, &control, &mut |_| canceller.cancel());

    assert!(
        matches!(result, Err(CompressError::Cancelled)),
        "{result:?}"
    );
    assert!(leftovers(&dir.0).is_empty(), "{:?}", leftovers(&dir.0));
    assert!(source.is_file());
}

#[test]
fn files_without_video_are_reported() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let source = dir.0.join("song.m4a");
    let status = Command::new(engine.toolchain.ffmpeg_path())
        .args([
            "-hide_banner",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=d=1",
        ])
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());

    let result = compress(&engine, &source, &JobControl::default(), &mut |_| {});
    assert!(matches!(result, Err(CompressError::NoVideo)), "{result:?}");
    assert!(leftovers(&dir.0).is_empty());
}

/// Makes a video of a few drawings, solid or half transparent.
fn make_drawing(engine: &Engine, output: &Path, alpha: u8, args: &[&str]) {
    let picture = format!("testsrc2=s=320x240:r=10:d=2:alpha={alpha},format=rgba");
    let status = Command::new(engine.toolchain.ffmpeg_path())
        .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i", &picture])
        .args(args)
        .arg(output)
        .status()
        .unwrap();
    assert!(status.success(), "could not create {}", output.display());
}

#[test]
fn a_transparent_video_is_left_alone() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let kinds: [(&str, &[&str]); 5] = [
        ("animation.mov", &["-c:v", "qtrle", "-pix_fmt", "argb"]),
        (
            "prores.mov",
            &["-c:v", "prores_ks", "-pix_fmt", "yuva444p10le"],
        ),
        ("vp9.webm", &["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p"]),
        (
            "vp8.webm",
            &[
                "-c:v",
                "libvpx",
                "-auto-alt-ref",
                "0",
                "-pix_fmt",
                "yuva420p",
            ],
        ),
        ("hevc.mov", &["-c:v", "libx265", "-pix_fmt", "yuva420p"]),
    ];
    for (name, args) in kinds {
        let source = dir.0.join(name);
        make_drawing(&engine, &source, 100, args);
        let result = compress(&engine, &source, &JobControl::default(), &mut |_| {});
        assert!(
            matches!(result, Err(CompressError::Transparent)),
            "{name}: {result:?}"
        );
        assert!(leftovers(&dir.0).is_empty());
    }
}

#[test]
fn a_solid_video_that_could_be_transparent_is_compressed() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    for (name, args) in [
        ("recording.mov", ["-c:v", "qtrle", "-pix_fmt", "argb"]),
        ("web.webm", ["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p"]),
    ] {
        let source = dir.0.join(name);
        make_drawing(&engine, &source, 255, &args);
        let result = compress(&engine, &source, &JobControl::default(), &mut |_| {});
        assert!(
            matches!(result, Ok(_) | Err(CompressError::AsSmallAsItGets)),
            "{name}: {result:?}"
        );
    }
}

/// Every tag and side-data field FFprobe reports, as `key=value` lines.
fn ffprobe_entries(engine: &Engine, path: &Path) -> String {
    let ffprobe = engine.toolchain.ffmpeg_path().with_file_name("ffprobe.exe");
    let output = Command::new(ffprobe)
        .args(["-v", "error", "-show_format", "-show_streams"])
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).replace("TAG:", "")
}

#[test]
fn a_video_with_much_of_its_picture_damaged_is_left_alone() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let source = dir.0.join("damaged.mp4");
    make(&engine, &source, &["-c:v", "libx264", "-c:a", "aac"]);
    // A stretch of the file that never arrived, as in a download or copy cut short.
    let mut bytes = std::fs::read(&source).unwrap();
    let (from, to) = (bytes.len() / 4, bytes.len() * 3 / 4);
    bytes[from..to].fill(0);
    std::fs::write(&source, &bytes).unwrap();

    let result = compress(&engine, &source, &JobControl::default(), &mut |_| {});
    assert!(
        matches!(result, Err(CompressError::Failed(_))),
        "{result:?}"
    );
    assert!(leftovers(&dir.0).is_empty(), "{:?}", leftovers(&dir.0));
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
}

#[test]
fn a_still_picture_is_never_made_into_a_video() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    for name in ["drawing.tga", "scan.jp2"] {
        let source = dir.0.join(name);
        let status = Command::new(engine.toolchain.ffmpeg_path())
            .args(["-hide_banner", "-v", "error", "-f", "lavfi"])
            .args(["-i", "testsrc2=s=320x240", "-frames:v", "1"])
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success(), "{name}");

        let result = compress(&engine, &source, &JobControl::default(), &mut |_| {});
        assert!(
            matches!(result, Err(CompressError::NoVideo)),
            "{name}: {result:?}"
        );
        assert!(leftovers(&dir.0).is_empty());
    }
}

#[test]
fn a_moving_avif_or_a_tiff_of_several_pages_never_loses_the_rest() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let moving = dir.0.join("moving.avif");
    let status = Command::new(engine.toolchain.ffmpeg_path())
        .args(["-hide_banner", "-v", "error", "-f", "lavfi"])
        .args(["-i", "testsrc2=s=320x240:r=5", "-frames:v", "5"])
        .args(["-c:v", "libsvtav1", "-preset", "12"])
        .arg(&moving)
        .status()
        .unwrap();
    assert!(status.success());
    let result = images::compress(&engine, &moving, &JobControl::default(), &mut |_| {});
    assert!(matches!(result, Err(ImageError::Animated)), "{result:?}");

    // Two directories of one entry each, the width: enough to tell there are two pages.
    let pages = dir.0.join("scan.tif");
    let mut bytes = b"II*\0\x08\0\0\0".to_vec();
    for next in [26u32, 0] {
        bytes.extend(b"\x01\0\0\x01\x04\0\x01\0\0\0\x64\0\0\0");
        bytes.extend(next.to_le_bytes());
    }
    std::fs::write(&pages, bytes).unwrap();
    let result = images::compress(&engine, &pages, &JobControl::default(), &mut |_| {});
    assert!(matches!(result, Err(ImageError::NotAccepted)), "{result:?}");
    assert!(leftovers(&dir.0).is_empty());
}

/// A TIFF of 64 × 64 with transparency, holding when it was taken (EXIF), its camera, and a
/// description with a sideways orientation in it (XMP).
fn described_tiff() -> Vec<u8> {
    const SIDE: u32 = 64;
    let pixels: Vec<u8> = (0..SIDE * SIDE)
        .flat_map(|n| {
            [
                (n % SIDE * 4) as u8,
                (n / SIDE * 4) as u8,
                90,
                (n % 251) as u8,
            ]
        })
        .collect();
    let xmp = br#"<x:xmpmeta tiff:Orientation="6">Grandma's birthday</x:xmpmeta>"#;
    // The picture, then each long value, then the EXIF directory, then the main one.
    let mut file = b"II*\0\0\0\0\0".to_vec();
    let mut put = |bytes: &[u8]| {
        let at = file.len() as u32;
        file.extend_from_slice(bytes);
        file.resize(file.len().next_multiple_of(2), 0);
        at
    };
    let strip = put(&pixels);
    let bits = put(&[8, 0, 8, 0, 8, 0, 8, 0]);
    let make = put(b"A camera\0");
    let taken = put(b"2024:05:06 07:08:09\0");
    let described = put(xmp);
    let directory = |entries: &[(u16, u16, u32, u32)]| {
        let mut bytes = (entries.len() as u16).to_le_bytes().to_vec();
        for (tag, kind, count, value) in entries {
            bytes.extend(tag.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(count.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([0; 4]);
        bytes
    };
    let exif = put(&directory(&[(0x9003, 2, 20, taken)]));
    let main = put(&directory(&[
        (256, 4, 1, SIDE),
        (257, 4, 1, SIDE),
        (258, 3, 4, bits),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (271, 2, 9, make),
        (273, 4, 1, strip),
        (277, 3, 1, 4),
        (278, 4, 1, SIDE),
        (279, 4, 1, pixels.len() as u32),
        (338, 3, 1, 2),
        (700, 1, xmp.len() as u32, described),
        (34665, 4, 1, exif),
    ]));
    file[4..8].copy_from_slice(&main.to_le_bytes());
    file
}

#[test]
fn a_photo_that_only_names_its_wide_colors_keeps_them() {
    let Some(engine) = engine() else { return };
    if engine.jpegli.is_none() {
        eprintln!("skipped: jpegli isn't built (scripts/build-jpegli.ps1)");
        return;
    }
    let dir = TempDir::new();
    let holds_p3 = |primaries: &str| {
        let source = dir.0.join(format!("{primaries}.avif"));
        let colors = format!(
            "noise=alls=40:allf=t,format=yuv420p,setparams=color_primaries={primaries}:color_trc=iec61966-2-1:colorspace=smpte170m:range=pc"
        );
        let options = "-frames:v 1 -an -c:v libaom-av1 -still-picture 1 -cpu-used 8 -crf 1";
        let mut args = vec!["-vf", &colors];
        args.extend(options.split(' '));
        make(&engine, &source, &args);
        let result =
            images::compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
        let made = fs::read(&result.temp).unwrap();
        let name: Vec<u8> = "Display P3".bytes().flat_map(|b| [0, b]).collect();
        made.windows(name.len()).any(|bytes| bytes == name)
    };
    assert!(holds_p3("smpte432"), "Display P3");
    assert!(!holds_p3("bt709"), "ordinary colors");
}

/// A picture for a printing press (CMYK), plain and easy to make smaller.
fn printing_tiff() -> Vec<u8> {
    const SIDE: u32 = 64;
    let pixels = [200, 40, 0, 30].repeat((SIDE * SIDE) as usize);
    let mut file = b"II*\0".to_vec();
    let bits = 8 + pixels.len() as u32;
    file.extend((bits + 8).to_le_bytes());
    file.extend(&pixels);
    file.extend([8, 0, 8, 0, 8, 0, 8, 0]);
    let entries: [(u16, u16, u32, u32); 9] = [
        (256, 4, 1, SIDE),
        (257, 4, 1, SIDE),
        (258, 3, 4, bits),
        (259, 3, 1, 1),
        (262, 3, 1, 5),
        (273, 4, 1, 8),
        (277, 3, 1, 4),
        (278, 4, 1, SIDE),
        (279, 4, 1, pixels.len() as u32),
    ];
    file.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        file.extend(tag.to_le_bytes());
        file.extend(kind.to_le_bytes());
        file.extend(count.to_le_bytes());
        file.extend(value.to_le_bytes());
    }
    file.extend([0; 4]);
    file
}

#[test]
fn a_picture_with_printing_colors_is_left_as_it_is() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let source = dir.0.join("poster.tif");
    fs::write(&source, printing_tiff()).unwrap();
    let result = images::compress(&engine, &source, &JobControl::default(), &mut |_| {});
    assert!(matches!(result, Err(ImageError::NotAccepted)), "{result:?}");
    assert!(leftovers(&dir.0).is_empty());
}

#[test]
fn a_picture_of_another_format_keeps_its_description_and_when_it_was_taken() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    let source = dir.0.join("birthday.tif");
    fs::write(&source, described_tiff()).unwrap();
    let result = images::compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
    let made = fs::read(&result.temp).unwrap();
    fs::remove_file(&result.temp).unwrap();

    let holds = |text: &[u8]| made.windows(text.len()).any(|bytes| bytes == text);
    assert_eq!(result.extension, "png");
    assert!(holds(b"Grandma's birthday"));
    assert!(holds(b"2024:05:06 07:08:09"));
    assert!(holds(b"A camera"));
    // The picture is already upright: nothing may turn it a second time.
    assert!(holds(br#"tiff:Orientation="1""#));
}

#[test]
fn a_photo_with_movement_keeps_its_video() {
    let Some(engine) = engine() else { return };
    if engine.jpegli.is_none() {
        eprintln!("skipped: jpegli isn't built (scripts/build-jpegli.ps1)");
        return;
    }
    let dir = TempDir::new();
    let clip = dir.0.join("clip.mp4");
    make(&engine, &clip, &["-c:v", "libx264", "-c:a", "aac"]);
    let clip = fs::read(&clip).unwrap();
    let plain = dir.0.join("plain.jpg");
    let status = Command::new(engine.toolchain.ffmpeg_path())
        .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc2=s=1600x1200:d=1,noise=alls=20")
        .args(["-frames:v", "1", "-q:v", "1", "-update", "1"])
        .arg(&plain)
        .status()
        .unwrap();
    assert!(status.success());
    let picture = fs::read(&plain).unwrap();
    // As a phone writes it: the description says how long the video at the end is.
    let xmp = format!(
        "http://ns.adobe.com/xap/1.0/\0<a GCamera:MotionPhoto='1' Item:Length='{}'/>",
        clip.len()
    );
    let mut photo = vec![0xff, 0xd8, 0xff, 0xe1];
    photo.extend_from_slice(&(xmp.len() as u16 + 2).to_be_bytes());
    photo.extend_from_slice(xmp.as_bytes());
    photo.extend_from_slice(&picture[2..]);
    photo.extend_from_slice(&clip);
    let source = dir.0.join("birthday.MP.jpg");
    fs::write(&source, &photo).unwrap();

    let result = images::compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
    let made = fs::read(&result.temp).unwrap();
    fs::remove_file(&result.temp).unwrap();
    assert_eq!(result.size, made.len() as u64);
    assert!(made.ends_with(&clip), "the video is there, at the end");
    assert!(
        made.windows(xmp.len()).any(|bytes| bytes == xmp.as_bytes()),
        "and the photo still says so"
    );
    assert!(made.len() < photo.len() * 8 / 10);
}

#[test]
fn a_photo_keeps_the_map_of_its_extra_brightness() {
    let Some(engine) = engine() else { return };
    if engine.jpegli.is_none() {
        eprintln!("skipped: jpegli isn't built (scripts/build-jpegli.ps1)");
        return;
    }
    let dir = TempDir::new();
    let picture = |name: &str, size: &str| {
        let path = dir.0.join(name);
        let status = Command::new(engine.toolchain.ffmpeg_path())
            .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=s={size}:d=1,noise=alls=20"))
            .args(["-frames:v", "1", "-q:v", "1", "-update", "1"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        fs::read(&path).unwrap()
    };
    // Both pictures say what they are, as Ultra HDR writes them.
    let saying = |picture: &[u8], xmp: &str| {
        let xmp = format!("http://ns.adobe.com/xap/1.0/\0{xmp}");
        let length = (xmp.len() as u16 + 2).to_be_bytes();
        let segment = [&[0xff, 0xe1], &length[..], xmp.as_bytes()].concat();
        [&picture[..2], &segment, &picture[2..]].concat()
    };
    let map = saying(&picture("map.jpg", "400x300"), "<a hdrgm:GainMapMax='2'/>");
    let says = format!("<a hdrgm:Version='1.0' Item:Length='{}'/>", map.len());
    let photo = [
        saying(&picture("plain.jpg", "1600x1200"), &says),
        map.clone(),
    ]
    .concat();
    let source = dir.0.join("sunset.jpg");
    fs::write(&source, &photo).unwrap();

    let result = images::compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
    let made = fs::read(&result.temp).unwrap();
    fs::remove_file(&result.temp).unwrap();
    assert!(made.ends_with(&map), "the map is there, at the end");
    assert!(
        made.windows(says.len())
            .any(|bytes| bytes == says.as_bytes()),
        "and the photo still says so"
    );
    assert!(made.len() < photo.len() * 8 / 10);
}

#[test]
fn a_video_with_fuller_color_comes_out_as_every_device_plays_it() {
    let Some(engine) = engine() else { return };
    let dir = TempDir::new();
    for (name, format) in [("screen.mp4", "yuv444p"), ("camera.mp4", "yuv422p10le")] {
        let source = dir.0.join(name);
        make(&engine, &source, &["-c:v", "libx264", "-pix_fmt", format]);
        let result = compress(&engine, &source, &JobControl::default(), &mut |_| {}).unwrap();
        let info = probe::probe(&engine.toolchain, &result.temp).unwrap();
        let picture = info
            .streams
            .iter()
            .find(|s| s.kind == StreamKind::Video)
            .and_then(|s| s.pixel_format.clone())
            .unwrap();
        assert!(picture.starts_with("yuv420p"), "{name}: {picture}");
    }
}
