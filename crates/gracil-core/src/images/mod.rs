//! Compressing one image into a temporary file next to it (ADR 0034).
//!
//! A PNG stays a PNG; every other image becomes a JPEG written by jpegli, or a PNG when it has
//! transparency. The first compression looks the same as the original (jpegli's distance 1.0, or
//! a lossless PNG, or a palette scoring at least 90); when that would not be clearly smaller, the
//! image was already compressed, and Gracil goes a little further without asking (scores of at
//! least 80). Nothing is kept unless it is at most 80% of the original's size.
//!
//! Nothing here opens a window: images are read by the `image` crate inside Gracil, or by FFmpeg
//! (HEIC, HEIF, AVIF), and jpegli runs hidden like FFmpeg. jpegli always does the compressing.

mod exif;
mod gain_map;
mod heif;
mod jpeg;
mod png;
mod score;
mod ssimulacra2;
mod tiff;
mod xmp;

use std::ffi::OsString;
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageReader};
use tracing::{info, warn};

use crate::compress::{Engine, Update, reserve_temp};
use crate::encode::{EncodeOutcome, JobControl, run_ffmpeg, run_program};
use crate::leftovers;
use crate::media::{self, JPEG_EXTENSIONS};
use crate::share;
use crate::standard::WORTH_IT;
use crate::toolchain::hidden_command;
use jpeg::Carried;
use png::Extras;
use score::Reference;

/// jpegli's own "visually lossless" distance: every first compression of a photo (item 3).
pub const FIRST_DISTANCE: f32 = 1.0;
/// The looser distances tried when compressing again, tightest first (item 4).
pub const AGAIN_DISTANCES: [f32; 4] = [1.5, 2.0, 2.5, 3.0];
/// SSIMULACRA2 a palette needs on a first compression: no difference even flipping (item 5).
pub const FIRST_SCORE: f64 = 90.0;
/// SSIMULACRA2 anything needs when compressing again: no difference at normal viewing (item 4).
pub const AGAIN_SCORE: f64 = 80.0;
/// How much dithering can add to a palette's score, at the very most, where it matters: a plain
/// palette that falls short by more than this is not tried dithered (ADR 0078). Measured, it adds
/// a point or takes some away once the plain one scores 80 or more.
const DITHER_HELPS: f64 = 5.0;
/// About how much memory, in bytes, the palettes being made at the same time may use.
const PALETTE_MEMORY: usize = 1 << 30;
/// About how much memory one SSIMULACRA2 measurement uses for each pixel of the picture.
const SCORE_BYTES_PER_PIXEL: usize = 128;

/// What a compressed image is saved as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Jpeg,
    Png,
}

/// The extension the result gets: the source's own spelling when the format does not change
/// (`Photo.JPEG` stays `Photo.JPEG`), otherwise `jpg` or `png`.
pub fn output_extension(source: &Path, target: Target) -> OsString {
    match target {
        Target::Jpeg => media::keep_spelling(source, JPEG_EXTENSIONS, "jpg"),
        Target::Png => media::keep_spelling(source, &["png"], "png"),
    }
}

#[derive(Debug)]
pub struct CompressedImage {
    /// The finished, checked file. The caller moves it into place or deletes it.
    pub temp: PathBuf,
    pub size: u64,
    /// The extension it is to be saved with (see [`output_extension`]).
    pub extension: OsString,
}

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("the image could not be read: {0}")]
    Unreadable(String),
    /// Animated PNG or WebP (item 1).
    #[error("animated images are not compressed yet")]
    Animated,
    /// GIF, camera RAW, JPEG XL, TIFF with several pages or printing colors (item 1).
    #[error("this kind of image is not compressed")]
    NotAccepted,
    /// Stored as true HDR, PQ or HLG (item 11).
    #[error("the image is stored as HDR")]
    Hdr,
    #[error("jpegli is missing")]
    NoEncoder,
    #[error("could not write a temporary file")]
    Io(#[from] io::Error),
    #[error("cancelled")]
    Cancelled,
    #[error("the image could not be compressed: {0}")]
    Failed(String),
    /// Already compressed, and not even compressing it again would make it clearly smaller.
    #[error("the image is already about as small as it gets")]
    AsSmallAsItGets,
    /// The memory its pixels need could not be had right now (ADR 0063).
    #[error("not enough memory for the image")]
    TooLarge,
}

/// Makes sure about `bytes` of memory can be had right now, without keeping it, so a picture too
/// large for what is free fails quietly instead of ending Gracil (ADR 0063).
fn room_for(bytes: u64) -> Result<(), ImageError> {
    let bytes = usize::try_from(bytes).map_err(|_| ImageError::TooLarge)?;
    Vec::<u8>::new()
        .try_reserve_exact(bytes)
        .map_err(|_| ImageError::TooLarge)
}

/// Room for `more` items in `vec`, or [`ImageError::TooLarge`].
fn reserve<T>(vec: &mut Vec<T>, more: usize) -> Result<(), ImageError> {
    vec.try_reserve_exact(more)
        .map_err(|_| ImageError::TooLarge)
}

/// What a file holds, by its first bytes rather than its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Jpeg,
    Png,
    /// HEIC, HEIF and AVIF: read through FFmpeg.
    Heif,
    /// WebP, TIFF and BMP: read by the `image` crate.
    Other,
    WebP,
    /// A sequence of pictures stored like a HEIC or an AVIF.
    Moving,
    NotAccepted,
    Unknown,
}

/// The kinds a HEIC, HEIF or AVIF with a still picture says it is, itself or among those it is
/// compatible with.
const STILL_KINDS: [&[u8; 4]; 7] = [
    b"mif1", b"mif2", b"heic", b"heix", b"heim", b"heis", b"avif",
];

impl Format {
    fn sniff(data: &[u8]) -> Self {
        let at = |range: std::ops::Range<usize>| data.get(range).unwrap_or_default();
        if data.starts_with(&[0xff, 0xd8, 0xff]) {
            Self::Jpeg
        } else if png::is_png(data) {
            Self::Png
        } else if at(4..8) == b"ftyp" {
            Self::sniff_heif(data)
        } else if at(0..4) == b"RIFF" && at(8..12) == b"WEBP" {
            Self::WebP
        } else if data.starts_with(b"II*\0")
            || data.starts_with(b"MM\0*")
            || data.starts_with(b"BM")
        {
            Self::Other
        } else if data.starts_with(b"GIF8")
            || data.starts_with(&[0xff, 0x0a])
            || data.starts_with(b"\0\0\0\x0cJXL ")
        {
            Self::NotAccepted
        } else {
            Self::Unknown
        }
    }

    /// Tells a picture from a moving one, and from a video with a picture's name, by the kinds the
    /// file says it is: its main one first, then those it is compatible with.
    fn sniff_heif(data: &[u8]) -> Self {
        let kind = |at: usize| data.get(at..at + 4).unwrap_or_default();
        let len = data
            .first_chunk::<4>()
            .map_or(0, |len| u32::from_be_bytes(*len) as usize)
            .min(data.len());
        if matches!(kind(8), b"avis" | b"msf1" | b"hevc" | b"hevx") {
            Self::Moving
        } else if std::iter::once(8)
            .chain((16..len).step_by(4))
            .any(|at| STILL_KINDS.iter().any(|still| kind(at) == *still))
        {
            Self::Heif
        } else {
            Self::Unknown
        }
    }
}

/// An image read and ready to compress (ADR 0040): its bytes, and its size in pixels when its
/// header tells.
#[derive(Debug)]
pub struct PreparedImage {
    data: Vec<u8>,
    pixels: Option<u64>,
}

impl PreparedImage {
    /// How many pixels the picture has, when it could be told without decoding it.
    pub fn pixels(&self) -> Option<u64> {
        self.pixels
    }

    /// How many bytes of the file are held in memory, waiting to be compressed.
    pub fn bytes(&self) -> u64 {
        self.data.len() as u64
    }
}

/// Compresses the image at `source` into a temporary file next to it. The source is never touched.
pub fn compress(
    engine: &Engine,
    source: &Path,
    control: &JobControl,
    on_update: &mut dyn FnMut(Update),
) -> Result<CompressedImage, ImageError> {
    let prepared = prepare(source)?;
    compress_prepared(engine, source, prepared, control, on_update)
}

/// The first stage: reads the file, which on a network or cloud drive is mostly waiting.
pub fn prepare(source: &Path) -> Result<PreparedImage, ImageError> {
    // A camera RAW file can start like a TIFF; its name decides before its bytes are read.
    if crate::media::is_refused_image(source) {
        return Err(ImageError::NotAccepted);
    }
    let data = read_whole(source)?;
    let pixels = ImageReader::new(Cursor::new(&data))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .map(|(width, height)| u64::from(width) * u64::from(height));
    Ok(PreparedImage { data, pixels })
}

/// Reads all of `source`, with the memory for it asked for first, so a file too large for what is
/// free fails quietly with [`ImageError::TooLarge`] instead of ending Gracil (ADR 0064).
fn read_whole(source: &Path) -> Result<Vec<u8>, ImageError> {
    let unreadable = |error: io::Error| ImageError::Unreadable(error.to_string());
    let mut file = fs::File::open(source).map_err(unreadable)?;
    let len = file.metadata().map_err(unreadable)?.len();
    let mut data = Vec::new();
    reserve(
        &mut data,
        usize::try_from(len).map_err(|_| ImageError::TooLarge)?,
    )?;
    file.read_to_end(&mut data).map_err(unreadable)?;
    Ok(data)
}

/// The second stage: compresses an image [`prepare`] read.
pub fn compress_prepared(
    engine: &Engine,
    source: &Path,
    prepared: PreparedImage,
    control: &JobControl,
    on_update: &mut dyn FnMut(Update),
) -> Result<CompressedImage, ImageError> {
    let report = |on_update: &mut dyn FnMut(Update), fraction: f64| {
        on_update(Update {
            fraction: Some(fraction),
        });
    };
    report(on_update, 0.0);
    let data = prepared.data;
    let limit = (data.len() as f64 * WORTH_IT) as u64;
    let mut job = Job {
        engine,
        control,
        scratch: Scratch::default(),
        limit,
    };

    let format = Format::sniff(&data);
    info!(?format, size = data.len(), "compressing image");
    let (bytes, target) = match format {
        Format::Moving => return Err(ImageError::Animated),
        Format::NotAccepted => return Err(ImageError::NotAccepted),
        // Its video would be lost: nothing Gracil writes holds one the way this one does.
        Format::Heif if heif::has_movement(&data) => return Err(ImageError::NotAccepted),
        Format::Unknown => return Err(ImageError::Unreadable("unknown format".into())),
        Format::Jpeg => {
            // The video of a photo with movement and the map of its extra brightness stay as
            // they are; only the picture is compressed, and judged by itself (ADRs 0097 and
            // 0101).
            let kept = jpeg::kept_after(&data);
            let after = kept.map_or(0, <[u8]>::len);
            let carried = Carried::from_jpeg(&data, kept.is_some());
            job.limit = ((data.len() - after) as f64 * WORTH_IT) as u64;
            let expected = ImageReader::new(Cursor::new(&data))
                .with_guessed_format()
                .ok()
                .and_then(|reader| reader.into_dimensions().ok())
                .ok_or_else(|| ImageError::Unreadable("not a whole JPEG".into()))?;
            let reference = || decode_with_image(&data, false).map(|d| d.reference);
            // The tools read a copy on this computer: the original may be on a network or cloud
            // drive, where every read is slow, and each attempt reads it again.
            let input = job.scratch.copy_of(&data, source)?;
            let mut bytes = job.make_jpeg(&input, &carried, expected, reference, &mut |f| {
                report(on_update, f);
            })?;
            if let Some(kept) = kept {
                bytes = jpeg::with_after(&data, bytes, kept);
                if bytes.len() as u64 > limit {
                    return Err(ImageError::AsSmallAsItGets);
                }
            }
            (bytes, Target::Jpeg)
        }
        Format::Png => {
            if png::is_animated(&data) {
                return Err(ImageError::Animated);
            }
            if png::is_hdr(&data) {
                return Err(ImageError::Hdr);
            }
            let decoded = decode_with_image(&data, false)?;
            report(on_update, 0.1);
            let extras = Extras {
                chunks: png::descriptive_chunks(&data),
                icc: None,
            };
            let lossless = || png::lossless(&data);
            let bytes = job.make_png(lossless, &decoded.reference, &extras, &mut |f| {
                report(on_update, f);
            })?;
            (bytes, Target::Png)
        }
        Format::Heif | Format::WebP | Format::Other => {
            let mut decoded = if format == Format::Heif {
                let input = job.scratch.copy_of(&data, source)?;
                job.decode_with_ffmpeg(&input, &data)?
            } else {
                if format == Format::WebP && is_animated_webp(&data) {
                    return Err(ImageError::Animated);
                }
                if tiff::has_pages(&data) {
                    return Err(ImageError::NotAccepted);
                }
                decode_with_image(&data, true)?
            };
            report(on_update, 0.1);
            if decoded.reference.has_alpha {
                let extras = Extras {
                    chunks: decoded
                        .exif
                        .iter()
                        .map(|tiff| (*b"eXIf", tiff.clone()))
                        .chain(decoded.xmp.iter().map(|xmp| png::description(xmp)))
                        .collect(),
                    icc: decoded.icc.clone(),
                };
                let reference = &decoded.reference;
                let lossless = || {
                    png::from_pixels(
                        &reference.pixels,
                        reference.width,
                        reference.height,
                        &extras,
                    )
                };
                let bytes = job.make_png(lossless, reference, &extras, &mut |f| {
                    report(on_update, f);
                })?;
                (bytes, Target::Png)
            } else {
                // The map of its extra brightness goes after the picture, which gets the room
                // the map leaves (ADR 0101).
                let map = decoded.gain_map.take();
                if let Some(map) = &map {
                    job.limit = job.limit.saturating_sub(map.len() as u64);
                    decoded.xmp = Some(gain_map::main_xmp(
                        decoded.xmp.as_deref(),
                        map.len(),
                        jpeg::XMP_ROOM,
                    ));
                }
                let input = job.scratch.file("decoded.ppm")?;
                fs::write(&input, ppm(&decoded.reference)?)?;
                let carried = Carried::from_parts(
                    decoded.exif.as_deref(),
                    decoded.xmp.as_deref(),
                    decoded.icc.as_deref(),
                );
                let carried = if map.is_some() {
                    carried.with_gain_map()
                } else {
                    carried
                };
                let expected = (decoded.reference.width, decoded.reference.height);
                let mut bytes = job.make_jpeg(
                    &input,
                    &carried,
                    expected,
                    || Ok(decoded.reference),
                    &mut |f| {
                        report(on_update, f);
                    },
                )?;
                if let Some(map) = &map {
                    bytes = jpeg::with_gain_map(&bytes, map)
                        .ok_or_else(|| ImageError::Failed("the gain map has no place".into()))?;
                }
                (bytes, Target::Jpeg)
            }
        }
    };

    let temp = reserve_temp(source)?;
    if let Err(error) = fs::write(&temp, &bytes) {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    report(on_update, 1.0);
    Ok(CompressedImage {
        temp,
        size: bytes.len() as u64,
        extension: output_extension(source, target),
    })
}

/// A picture decoded to compare against, with what it carries.
struct Decoded {
    reference: Reference,
    /// EXIF data as a TIFF structure, its orientation already "upright" when the pixels were
    /// turned.
    exif: Option<Vec<u8>>,
    /// The description (XMP), its orientation "upright" too in that case.
    xmp: Option<Vec<u8>>,
    icc: Option<Vec<u8>>,
    /// The map of its extra brightness, as the JPEG that goes after the picture.
    gain_map: Option<Vec<u8>>,
}

/// Decodes with the `image` crate. With `upright`, the picture is turned as its orientation says
/// and the EXIF data then says "upright"; without, pixels stay as stored, as jpegli keeps them.
/// A TIFF in printing colors (CMYK) is refused: the crate reads it without its profile, and the
/// result would show other colors.
fn decode_with_image(data: &[u8], upright: bool) -> Result<Decoded, ImageError> {
    let unreadable = |e: image::ImageError| ImageError::Unreadable(e.to_string());
    let mut decoder = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| ImageError::Unreadable(e.to_string()))?
        .into_decoder()
        .map_err(unreadable)?;
    if matches!(
        decoder.original_color_type(),
        ExtendedColorType::Cmyk8 | ExtendedColorType::Cmyk16
    ) {
        return Err(ImageError::NotAccepted);
    }
    let icc = decoder.icc_profile().ok().flatten();
    let mut exif = decoder
        .exif_metadata()
        .ok()
        .flatten()
        .map(|raw| exif::strip_prefix(&raw).to_vec())
        // A TIFF is itself the structure EXIF data is kept in.
        .or_else(|| exif::rewritten(data, usize::MAX));
    let mut xmp = decoder.xmp_metadata().ok().flatten();
    xmp.take_if(|xmp| xmp::is_gain_map(xmp));
    let orientation = decoder.orientation().ok();
    // The decoded picture and its turned copy, then its RGBA copy and the pixels kept.
    let (width, height) = decoder.dimensions();
    let per_pixel = u64::from(decoder.color_type().bytes_per_pixel()) * 2 + 4 + 4;
    room_for(u64::from(width) * u64::from(height) * per_pixel)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    if upright {
        if let Some(orientation) = orientation {
            picture.apply_orientation(orientation);
        }
        if let Some(tiff) = exif.as_mut() {
            exif::set_upright(tiff);
        }
        if let Some(xmp) = xmp.as_mut() {
            xmp::set_upright(xmp);
        }
    }
    let rgba = picture.into_rgba8();
    let (width, height) = rgba.dimensions();
    let chunks = rgba.as_raw().as_chunks::<4>().0;
    let mut pixels = Vec::new();
    reserve(&mut pixels, chunks.len())?;
    pixels.extend_from_slice(chunks);
    Ok(Decoded {
        reference: Reference::new(pixels, width, height),
        exif,
        xmp,
        icc,
        gain_map: None,
    })
}

/// The Display P3 color profile, for a photo that names those colors without carrying it: a JPEG
/// has no other way to tell them.
fn display_p3() -> Option<Vec<u8>> {
    let mut profile = moxcms::ColorProfile::new_display_p3();
    // What the library adds is about other whites: it names the cinema's P3, and its white and
    // adaptation aren't those a profile holds. The colors and curves say it all.
    profile.cicp = None;
    profile.media_white_point = Some(profile.white_point);
    profile.chromatic_adaptation = None;
    profile
        .encode()
        .inspect_err(|error| warn!(%error, "could not write the Display P3 profile"))
        .ok()
}

fn is_animated_webp(data: &[u8]) -> bool {
    image::codecs::webp::WebPDecoder::new(Cursor::new(data)).is_ok_and(|d| d.has_animation())
}

/// The picture as a binary PPM, the plainest input jpegli reads.
fn ppm(reference: &Reference) -> Result<Vec<u8>, ImageError> {
    let mut out = format!("P6\n{} {}\n255\n", reference.width, reference.height).into_bytes();
    reserve(&mut out, reference.pixels.len() * 3)?;
    for pixel in &reference.pixels {
        out.extend_from_slice(&pixel[..3]);
    }
    Ok(out)
}

/// What makes FFmpeg write one picture as a PNG, quickly: it is only read back.
const PNG_ARGS: [&str; 9] = [
    "-frames:v",
    "1",
    "-c:v",
    "png",
    "-compression_level",
    "0",
    "-update",
    "1",
    "-y",
];

/// The picture of `width` by `height` that `tiles`, all of one size, make in rows of `columns`.
/// `None` when they don't fill it.
fn join_tiles(
    tiles: &[image::RgbImage],
    columns: usize,
    width: u32,
    height: u32,
) -> Option<image::RgbImage> {
    let (across, down) = tiles.first()?.dimensions();
    let fill = u64::from(across) * columns as u64 >= u64::from(width)
        && u64::from(down) * (tiles.len() / columns) as u64 >= u64::from(height)
        && tiles.iter().all(|tile| tile.dimensions() == (across, down));
    if !fill || width == 0 || height == 0 {
        return None;
    }
    let mut whole = image::RgbImage::new(width, height);
    for (n, tile) in tiles.iter().enumerate() {
        let (x, y) = ((n % columns) as u32 * across, (n / columns) as u32 * down);
        image::imageops::replace(&mut whole, tile, i64::from(x), i64::from(y));
    }
    Some(whole)
}

struct Job<'a> {
    engine: &'a Engine,
    control: &'a JobControl,
    scratch: Scratch,
    /// The largest result worth keeping, in bytes.
    limit: u64,
}

impl Job<'_> {
    /// Waits while paused; stops when cancelled. Called between steps that run inside Gracil.
    fn checkpoint(&self) -> Result<(), ImageError> {
        while self.control.is_paused() && !self.control.is_cancelled() {
            thread::sleep(Duration::from_millis(100));
        }
        if self.control.is_cancelled() {
            return Err(ImageError::Cancelled);
        }
        Ok(())
    }

    /// Reads a HEIC, HEIF or AVIF picture through FFmpeg, which turns it upright, and its EXIF
    /// data, description and color profile from the file itself.
    fn decode_with_ffmpeg(&mut self, source: &Path, data: &[u8]) -> Result<Decoded, ImageError> {
        let info = heif::read(data);
        if info.hdr {
            return Err(ImageError::Hdr);
        }
        if info.alpha.is_some_and(|alpha| alpha.grid) {
            // FFmpeg reads a grid of tiles one tile at a time when it is not the main picture, so
            // the transparency can't be put together: such a picture stays as it is.
            return Err(ImageError::AsSmallAsItGets);
        }
        let png = self.ffmpeg_png(source, None, "rgba", "decoded.png")?;
        let mut decoded = decode_with_image(&png, false)?;
        if let Some(alpha) = info.alpha {
            // The transparency is a picture of its own, in gray, the size of the main one.
            let name = format!("0:i:{}", alpha.item);
            let png = self.ffmpeg_png(source, Some(&name), "gray", "alpha.png")?;
            let mask = image::load_from_memory(&png)
                .map_err(|e| ImageError::Unreadable(e.to_string()))?
                .into_luma8();
            let (width, height) = (decoded.reference.width, decoded.reference.height);
            if mask.dimensions() != (width, height) {
                return Err(ImageError::Unreadable(
                    "transparency of another size than the picture".into(),
                ));
            }
            let mut pixels = std::mem::take(&mut decoded.reference.pixels);
            for (pixel, value) in pixels.iter_mut().zip(mask.as_raw()) {
                pixel[3] = *value;
            }
            // Measured again from the pixels: a picture whose transparency covers nothing is
            // opaque, and may become a JPEG.
            decoded.reference = Reference::new(pixels, width, height);
        }
        decoded.icc = info
            .icc
            .or_else(|| info.names_p3.then(display_p3).flatten());
        decoded.exif = info.exif.map(|mut tiff| {
            exif::set_upright(&mut tiff);
            tiff
        });
        if let Some(map) = info.gain_map {
            let size = (decoded.reference.width, decoded.reference.height);
            decoded.gain_map = self.gain_map(source, map, decoded.exif.as_deref(), size)?;
        }
        decoded.xmp = info
            .xmp
            .filter(|xmp| !xmp::is_gain_map(xmp))
            .map(|mut xmp| {
                xmp::set_upright(&mut xmp);
                xmp
            });
        Ok(decoded)
    }

    /// The photo's gain map as the JPEG that goes after the picture, or `None` when Gracil can't
    /// follow it: the photo then becomes its ordinary picture (ADR 0101).
    fn gain_map(
        &mut self,
        source: &Path,
        map: heif::GainMap,
        exif: Option<&[u8]>,
        size: (u32, u32),
    ) -> Result<Option<Vec<u8>>, ImageError> {
        let mut pixels = match self.gain_map_pixels(source, &map) {
            Ok(pixels) => pixels,
            Err(ImageError::Cancelled) => return Err(ImageError::Cancelled),
            Err(error) => {
                warn!(%error, "the gain map could not be read");
                return Ok(None);
            }
        };
        // It covers the whole picture, at its own size.
        let (width, height) = (f64::from(pixels.width()), f64::from(pixels.height()));
        let shape = width * f64::from(size.1) / (height * f64::from(size.0));
        if !(0.98..=1.02).contains(&shape) {
            warn!(shape, "the gain map has another shape than the picture");
            return Ok(None);
        }
        let meaning = match &map.said {
            heif::GainMapSaid::Iso(iso) => gain_map::Meaning::read(iso),
            heif::GainMapSaid::Apple(xmp) => xmp
                .as_deref()
                .and_then(gain_map::apple_headroom)
                .or_else(|| exif.and_then(exif::apple_headroom))
                .and_then(|headroom| gain_map::from_apple(&mut pixels, headroom)),
        };
        let Some(meaning) = meaning else {
            warn!("the gain map doesn't say what it means in a way Gracil knows");
            return Ok(None);
        };
        // Most have one value for every color, which a gray picture tells in less room.
        let gray = pixels.pixels().all(|p| p[0] == p[1] && p[1] == p[2]);
        let kind = if gray { "P5" } else { "P6" };
        let mut plain =
            format!("{kind}\n{} {}\n255\n", pixels.width(), pixels.height()).into_bytes();
        if gray {
            plain.extend(pixels.pixels().map(|p| p[0]));
        } else {
            plain.extend_from_slice(&pixels);
        }
        let input = self.scratch.file("map.ppm")?;
        fs::write(&input, plain)?;
        let carried = Carried::of_gain_map(&meaning);
        let made = self.jpegli(&input, FIRST_DISTANCE, &carried)?;
        check_jpeg(&made, pixels.dimensions())?;
        info!(size = made.len(), gray, "gain map kept");
        Ok(Some(made))
    }

    /// The gain map's own values, upright.
    fn gain_map_pixels(
        &mut self,
        source: &Path,
        map: &heif::GainMap,
    ) -> Result<image::RgbImage, ImageError> {
        let unreadable = |e: image::ImageError| ImageError::Unreadable(e.to_string());
        let mut outputs = Vec::new();
        let mut args: Vec<OsString> = ["-v", "error", "-noautorotate", "-i"]
            .map(OsString::from)
            .into();
        args.push(source.into());
        for (n, tile) in map.tiles.iter().enumerate() {
            let output = self.scratch.file(&format!("map{n}.png"))?;
            args.extend(["-map".into(), format!("0:i:{tile}").into()]);
            args.extend(PNG_ARGS.map(OsString::from));
            args.extend(["-pix_fmt".into(), "rgb24".into(), output.clone().into()]);
            outputs.push(output);
        }
        self.run_ffmpeg(args)?;
        let mut tiles = Vec::new();
        for output in outputs {
            let tile = fs::read(&output)?;
            let _ = fs::remove_file(&output);
            tiles.push(
                image::load_from_memory(&tile)
                    .map_err(unreadable)?
                    .into_rgb8(),
            );
        }
        let whole = match map.grid {
            None => tiles.pop(),
            Some((columns, width, height)) => join_tiles(&tiles, columns, width, height),
        }
        .ok_or_else(|| ImageError::Unreadable("tiles that don't fill their picture".into()))?;
        Ok(match map.turns {
            0 => whole,
            1 => image::imageops::rotate270(&whole),
            2 => image::imageops::rotate180(&whole),
            _ => image::imageops::rotate90(&whole),
        })
    }

    /// One picture of `source` decoded by FFmpeg into a PNG of `pix_fmt`: the main picture, or the
    /// stream `map` names.
    fn ffmpeg_png(
        &mut self,
        source: &Path,
        map: Option<&str>,
        pix_fmt: &str,
        name: &str,
    ) -> Result<Vec<u8>, ImageError> {
        let output = self.scratch.file(name)?;
        let mut args: Vec<OsString> = vec!["-v".into(), "error".into(), "-i".into()];
        args.push(source.into());
        if let Some(map) = map {
            args.push("-map".into());
            args.push(map.into());
        }
        args.extend(PNG_ARGS.map(OsString::from));
        args.extend(["-pix_fmt".into(), pix_fmt.into(), output.clone().into()]);
        self.run_ffmpeg(args)?;
        Ok(fs::read(&output)?)
    }

    fn run_ffmpeg(&self, args: Vec<OsString>) -> Result<(), ImageError> {
        let (outcome, log) = run_ffmpeg(&self.engine.toolchain, args, self.control, &mut |_| {});
        match outcome {
            EncodeOutcome::Finished => Ok(()),
            EncodeOutcome::Cancelled => Err(ImageError::Cancelled),
            EncodeOutcome::Failed { error, .. } => {
                warn!(%error, %log, "FFmpeg could not read the image");
                Err(ImageError::Unreadable(error))
            }
            EncodeOutcome::Stalled => Err(ImageError::Failed("FFmpeg stopped answering".into())),
        }
    }

    /// jpegli at `distance`, from `input` (a JPEG or a PPM), with `carried` inserted.
    fn jpegli(
        &mut self,
        input: &Path,
        distance: f32,
        carried: &Carried,
    ) -> Result<Vec<u8>, ImageError> {
        let output = self.scratch.file(&format!("d{distance}.jpg"))?;
        self.jpegli_into(input, distance, carried, &output)
    }

    /// [`Job::jpegli`] through `output`, a file of the scratch space.
    fn jpegli_into(
        &self,
        input: &Path,
        distance: f32,
        carried: &Carried,
        output: &Path,
    ) -> Result<Vec<u8>, ImageError> {
        self.checkpoint()?;
        let program = self.engine.jpegli.as_ref().ok_or(ImageError::NoEncoder)?;
        let args = vec![
            input.as_os_str().to_owned(),
            output.as_os_str().to_owned(),
            "-d".into(),
            distance.to_string().into(),
            "--quiet".into(),
        ];
        let (outcome, log) = run_program(hidden_command(program), args, self.control, &mut |_| {});
        match outcome {
            EncodeOutcome::Finished => {}
            EncodeOutcome::Cancelled => return Err(ImageError::Cancelled),
            EncodeOutcome::Failed { error, .. } => {
                warn!(%error, %log, "jpegli failed");
                return Err(ImageError::Failed(error));
            }
            EncodeOutcome::Stalled => {
                return Err(ImageError::Failed("jpegli stopped answering".into()));
            }
        }
        let encoded = fs::read(output)?;
        let _ = fs::remove_file(output);
        if carried.is_empty() {
            return Ok(encoded);
        }
        carried
            .insert_into(&encoded)
            .ok_or_else(|| ImageError::Failed("jpegli wrote something other than a JPEG".into()))
    }

    /// A JPEG: distance 1.0 when that is clearly smaller; otherwise the loosest distance from 1.5
    /// to 3.0 that still scores 80 and is clearly smaller, measuring at most three (item 4). A
    /// result is measured only when it, or one it leads to, is small enough to keep (ADR 0068).
    fn make_jpeg(
        &mut self,
        input: &Path,
        carried: &Carried,
        expected: (u32, u32),
        reference: impl FnOnce() -> Result<Reference, ImageError> + Send,
        report: &mut dyn FnMut(f64),
    ) -> Result<Vec<u8>, ImageError> {
        let first = self.jpegli(input, FIRST_DISTANCE, carried)?;
        report(0.3);
        if first.len() as u64 <= self.limit {
            check_jpeg(&first, expected)?;
            return Ok(first);
        }
        info!(size = first.len(), "already compressed; compressing again");
        // The original is got ready for measuring while jpegli encodes, when well over the memory
        // a measurement takes is free (ADR 0068).
        let pixels = u64::from(expected.0) * u64::from(expected.1);
        let alongside = share::free_memory()
            .is_none_or(|free| free / 2 > pixels * SCORE_BYTES_PER_PIXEL as u64);
        let mut again = Again {
            job: self,
            input,
            carried,
            encoded: Default::default(),
            reference: None,
            make_reference: Some(reference),
            alongside,
            report,
            measured: 0,
        };
        let start = AGAIN_DISTANCES.iter().position(|&d| d == 2.0).unwrap_or(0);
        let best = choose_again(&mut again, start, AGAIN_DISTANCES.len())?;
        best.and_then(|n| again.encoded[n].take())
            .ok_or(ImageError::AsSmallAsItGets)
    }

    /// A PNG: the smallest of the lossless version and the palettes scoring at least 90; when
    /// that is not clearly smaller, the smallest palette scoring at least 80 (items 5 and 6).
    ///
    /// The lossless version, the slowest single step, is made by `lossless` while the first
    /// palette is made and measured, since neither needs the other (ADR 0078).
    fn make_png(
        &mut self,
        lossless: impl FnOnce() -> Result<Vec<u8>, String> + Send,
        reference: &Reference,
        extras: &Extras,
        report: &mut dyn FnMut(f64),
    ) -> Result<Vec<u8>, ImageError> {
        report(0.2);
        let picture = Picture { reference, extras };
        // Until the lossless version's size is known, any palette may turn out smaller.
        let mut palettes = Palettes::new(&picture, usize::MAX);
        let (lossless, looked) = thread::scope(|scope| {
            let lossless = scope.spawn(|| {
                share::worker_started();
                lossless()
            });
            let looked = palettes.first_look(&|| self.checkpoint(), report);
            (lossless.join(), looked)
        });
        let lossless = lossless
            .map_err(|_| ImageError::Failed("the lossless version could not be made".into()))?
            .map_err(ImageError::Failed)?;
        looked?;
        palettes.lossless = lossless.len();
        let chosen = palettes.choose(&|| self.checkpoint(), self.limit, report)?;
        Ok(match chosen.and_then(|t| palettes.take(t)) {
            Some(palette) => palette.png,
            None => lossless,
        })
    }
}

/// Where a PNG's palettes come from, and how they are measured.
trait PaletteSource: Sync {
    /// How many pixels the picture has, for the memory making and measuring palettes takes.
    fn pixels(&self) -> usize;
    fn make(&self, colors: usize, dithered: bool) -> Result<png::Palette, String>;
    /// SSIMULACRA2 of `palette` against the original.
    fn score(&self, palette: &png::Palette) -> f64;
}

/// The picture a PNG's palettes are made from.
struct Picture<'r> {
    reference: &'r Reference,
    extras: &'r Extras,
}

impl PaletteSource for Picture<'_> {
    fn pixels(&self) -> usize {
        self.reference.pixels.len()
    }

    fn make(&self, colors: usize, dithered: bool) -> Result<png::Palette, String> {
        let reference = self.reference;
        png::palette(
            &reference.pixels,
            reference.width,
            reference.height,
            colors,
            dithered,
            self.extras,
        )
    }

    fn score(&self, palette: &png::Palette) -> f64 {
        self.reference.score(&palette.pixels).unwrap_or(0.0)
    }
}

/// The palettes a PNG may be reduced to, with and without dithering (ADR 0034, item 5), made only
/// once they are needed and kept for a second pass (ADR 0068), and the dithered ones only when
/// they could make a difference (ADR 0078).
struct Palettes<'s, S> {
    source: &'s S,
    /// The lossless version's size: only a palette smaller than it can be chosen.
    lossless: usize,
    /// Every palette size, plain and dithered.
    tries: Vec<(usize, bool)>,
    /// Each of `tries` once made: `None` when making it failed, or once it was measured and let
    /// go because it isn't smaller than the lossless version.
    made: Vec<Option<Option<png::Palette>>>,
    scores: Vec<Option<f64>>,
    /// How many palettes may be made side by side: each needs a few copies of the picture.
    at_once: usize,
    /// The progress last reported.
    reported: f64,
}

impl<'s, S: PaletteSource> Palettes<'s, S> {
    fn new(source: &'s S, lossless: usize) -> Self {
        let tries: Vec<(usize, bool)> = png::PALETTE_SIZES
            .iter()
            .flat_map(|&colors| [(colors, false), (colors, true)])
            .collect();
        let pixels = source.pixels().max(1);
        let at_once = share::threads_for_one()
            .min(PALETTE_MEMORY / (pixels * 32))
            .clamp(1, tries.len());
        Self {
            source,
            lossless,
            made: tries.iter().map(|_| None).collect(),
            scores: vec![None; tries.len()],
            tries,
            at_once,
            reported: 0.2,
        }
    }

    /// The palette `t`, when it was made and can be chosen.
    fn palette(&self, t: usize) -> Option<&png::Palette> {
        self.made[t].as_ref().and_then(Option::as_ref)
    }

    fn size(&self, t: usize) -> usize {
        self.palette(t).map_or(usize::MAX, |p| p.png.len())
    }

    /// Whether palette `t` may weigh at most `limit` bytes: not when it can't be chosen, yes
    /// when it isn't made yet.
    fn may_fit(&self, t: usize, limit: u64) -> bool {
        match &self.made[t] {
            None => true,
            Some(None) => false,
            Some(Some(palette)) => {
                palette.png.len() < self.lossless && palette.png.len() as u64 <= limit
            }
        }
    }

    /// Makes and measures the plain palette with the most colors, before anything else: what it
    /// scores says whether dithering is worth trying at all (ADR 0078). Gives which one it is.
    fn first_look(
        &mut self,
        checkpoint: &dyn Fn() -> Result<(), ImageError>,
        report: &mut dyn FnMut(f64),
    ) -> Result<Option<usize>, ImageError> {
        let most = (0..self.tries.len())
            .filter(|&t| !self.tries[t].1)
            .max_by_key(|&t| self.tries[t].0);
        if let Some(most) = most {
            self.make(checkpoint, &[most], report)?;
            self.measure(checkpoint, &[most])?;
        }
        Ok(most)
    }

    /// Whether making palette `t` failed.
    fn failed(&self, t: usize) -> bool {
        matches!(self.made[t], Some(None)) && self.scores[t].is_none()
    }

    /// Whether palette `t` can be chosen: only one smaller than the lossless version can.
    fn choosable(&self, t: usize) -> bool {
        self.palette(t)
            .is_some_and(|palette| palette.png.len() < self.lossless)
    }

    fn take(&mut self, t: usize) -> Option<png::Palette> {
        self.made[t].take().flatten()
    }

    /// The palette to keep, or `None` for the lossless version: the smallest of the lossless
    /// version and the palettes scoring at least 90; when that weighs more than `limit` bytes,
    /// the smallest palette scoring at least 80 and weighing at most `limit`, if any (items 5
    /// and 6).
    fn choose(
        &mut self,
        checkpoint: &dyn Fn() -> Result<(), ImageError>,
        limit: u64,
        report: &mut dyn FnMut(f64),
    ) -> Result<Option<usize>, ImageError> {
        let first = self.smallest_passing(checkpoint, FIRST_SCORE, u64::MAX, report)?;
        report(0.8);
        self.reported = 0.8;
        let first_size = first.map_or(self.lossless, |t| self.size(t));
        if first_size as u64 <= limit {
            return Ok(first);
        }
        info!(size = first_size, "already compressed; compressing again");
        // Palettes not made yet are made only as needed: making one takes longer than measuring.
        if !(0..self.tries.len()).any(|t| self.may_fit(t, limit)) {
            info!("no palette is small enough");
            return Err(ImageError::AsSmallAsItGets);
        }
        let again = self.smallest_passing(checkpoint, AGAIN_SCORE, limit, report)?;
        Ok(Some(again.ok_or(ImageError::AsSmallAsItGets)?))
    }

    /// Makes those of `wanted` not made yet, side by side as far as the processor and memory
    /// allow.
    fn make(
        &mut self,
        checkpoint: &dyn Fn() -> Result<(), ImageError>,
        wanted: &[usize],
        report: &mut dyn FnMut(f64),
    ) -> Result<(), ImageError> {
        let wanted: Vec<usize> = wanted
            .iter()
            .copied()
            .filter(|&t| self.made[t].is_none())
            .collect();
        let source = self.source;
        for group in wanted.chunks(self.at_once) {
            checkpoint()?;
            let made: Vec<_> = thread::scope(|scope| {
                let handles: Vec<_> = group
                    .iter()
                    .map(|&t| {
                        let (colors, dithered) = self.tries[t];
                        scope.spawn(move || {
                            share::worker_started();
                            (t, source.make(colors, dithered))
                        })
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            for (t, made) in made {
                let (colors, dithered) = self.tries[t];
                self.made[t] = Some(match made {
                    Ok(palette) => {
                        info!(colors, dithered, size = palette.png.len(), "palette made");
                        Some(palette)
                    }
                    Err(error) => {
                        warn!(%error, colors, dithered, "palette failed");
                        None
                    }
                });
            }
            let done = self.made.iter().filter(|m| m.is_some()).count();
            let fraction = 0.2 + 0.4 * (done as f64 / self.tries.len() as f64);
            // Never back: palettes made for a second pass come after the first's measurements.
            if fraction > self.reported {
                self.reported = fraction;
                report(fraction);
            }
        }
        Ok(())
    }

    /// Measures those of `wanted` that are made and not measured yet, side by side when memory
    /// allows. One that can't be chosen, because it isn't smaller than the lossless version, is
    /// let go once measured: its score still says whether the ones with fewer colors are worth
    /// making (ADR 0078).
    fn measure(
        &mut self,
        checkpoint: &dyn Fn() -> Result<(), ImageError>,
        wanted: &[usize],
    ) -> Result<(), ImageError> {
        let unknown: Vec<usize> = wanted
            .iter()
            .copied()
            .filter(|&t| self.scores[t].is_none() && self.palette(t).is_some())
            .collect();
        if unknown.is_empty() {
            return Ok(());
        }
        checkpoint()?;
        let pixels = self.source.pixels().max(1);
        let side_by_side = PALETTE_MEMORY / (pixels * SCORE_BYTES_PER_PIXEL) >= 2;
        let source = self.source;
        let to_measure: Vec<&png::Palette> =
            unknown.iter().filter_map(|&t| self.palette(t)).collect();
        let measured: Vec<f64> = if side_by_side && to_measure.len() > 1 {
            thread::scope(|scope| {
                let handles: Vec<_> = to_measure
                    .iter()
                    .map(|&palette| {
                        scope.spawn(move || {
                            share::worker_started();
                            source.score(palette)
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or(0.0))
                    .collect()
            })
        } else {
            to_measure
                .iter()
                .map(|&palette| source.score(palette))
                .collect()
        };
        for (&t, score) in unknown.iter().zip(measured) {
            let (colors, dithered) = self.tries[t];
            info!(colors, dithered, size = self.size(t), score, "measured");
            self.scores[t] = Some(score);
            if !self.choosable(t) {
                self.made[t] = Some(None);
            }
        }
        Ok(())
    }

    /// The smallest palette scoring at least `threshold` and weighing at most `limit` bytes.
    ///
    /// Fewer colors hardly ever look better, so each kind of palette, plain and dithered, is
    /// measured from the most colors down, and stops at the first that falls short: the ones with
    /// fewer colors would fall short too, whether or not that one could be chosen. That usually
    /// takes two measurements instead of eight, which matters because each one takes about a
    /// second for a large picture. A palette is made only when it is next to be measured; a kind
    /// stops too once none of its palettes left may be small enough (ADR 0068). Scores already
    /// known are kept.
    ///
    /// Dithering is by far the slowest part, and adds little or nothing to the score of a palette
    /// that falls well short. So the plain palette with the most colors is made and measured
    /// first, by itself, and the dithered kind is tried only when that one scores within
    /// [`DITHER_HELPS`] of `threshold` (ADR 0078).
    fn smallest_passing(
        &mut self,
        checkpoint: &dyn Fn() -> Result<(), ImageError>,
        threshold: f64,
        limit: u64,
        report: &mut dyn FnMut(f64),
    ) -> Result<Option<usize>, ImageError> {
        let kind = |dithered: bool| {
            let mut found: Vec<usize> = (0..self.tries.len())
                .filter(|&t| self.tries[t].1 == dithered)
                .collect();
            found.sort_by_key(|&t| std::cmp::Reverse(self.tries[t].0));
            found
        };
        let mut kinds = [kind(false), kind(true)].map(|order| order.into_iter().peekable());
        if let Some(most) = self.first_look(checkpoint, report)?
            && self.scores[most].is_some_and(|score| score < threshold - DITHER_HELPS)
        {
            kinds[1].by_ref().for_each(drop);
        }
        let mut passing = Vec::new();
        loop {
            // A kind none of whose palettes left may be small enough adds nothing.
            for order in &mut kinds {
                if !order.clone().any(|t| self.may_fit(t, limit)) {
                    order.by_ref().for_each(drop);
                }
            }
            // The next palette of each kind, made if it wasn't yet.
            let next: Vec<usize> = kinds.iter_mut().filter_map(|k| k.peek().copied()).collect();
            let mut wanted: Vec<usize> = next
                .iter()
                .copied()
                .filter(|&t| self.made[t].is_none())
                .collect();
            if let [only] = wanted[..] {
                // Two at a time: once a kind's first palette has passed, the one after the next
                // is made beside it. Not beside a kind's first, which most often falls short.
                let after = kinds.iter().find_map(|order| {
                    let mut rest = order.clone().filter(|&t| self.made[t].is_none());
                    (rest.next() == Some(only) && self.tries[only].0 != png::PALETTE_SIZES[0])
                        .then(|| rest.next())?
                });
                wanted.extend(after);
            }
            wanted.truncate(self.at_once.max(next.len()));
            self.make(checkpoint, &wanted, report)?;
            // One that couldn't be made says nothing: on to the next of its kind.
            let mut skipped = false;
            for order in &mut kinds {
                skipped |= order.next_if(|&t| self.failed(t)).is_some();
            }
            if skipped {
                continue;
            }
            if next.is_empty() {
                break;
            }
            self.measure(checkpoint, &next)?;
            for order in &mut kinds {
                let Some(&t) = order.peek() else { continue };
                if self.scores[t].unwrap_or(0.0) >= threshold {
                    if self.choosable(t) && self.size(t) as u64 <= limit {
                        passing.push(t);
                    }
                    order.next();
                } else {
                    // Fewer colors would fall short too: this kind is done.
                    order.by_ref().for_each(drop);
                }
            }
        }
        Ok(passing.into_iter().min_by_key(|&t| self.size(t)))
    }
}

/// What choosing a distance for compressing again needs: results encoded, and measured.
trait Tries {
    /// Encodes each of the distances `ns` (indices into the list) not encoded yet.
    fn encode(&mut self, ns: &[usize]) -> Result<(), ImageError>;
    /// Whether distance `n`, already encoded, is small enough to keep.
    fn fits(&self, n: usize) -> bool;
    /// Whether distance `n`, already encoded, scores enough. Each is measured at most once.
    fn passes(&mut self, n: usize) -> Result<bool, ImageError>;
}

/// The loosest of `count` distances, tightest first, that scores enough and is small enough,
/// starting at `start` and moving one step looser or tighter (ADR 0034, item 4). It chooses what
/// measuring every distance it reaches would, but measures a result only when it, or a looser one
/// it would lead to, is small enough to keep, and measures nothing when nothing is (ADR 0068).
fn choose_again(
    tries: &mut impl Tries,
    start: usize,
    count: usize,
) -> Result<Option<usize>, ImageError> {
    let looser: Vec<usize> = (start + 1..count).collect();
    tries.encode(&[start])?;
    if !tries.fits(start) {
        // Measured only to know whether a looser distance may be kept: when none is small
        // enough either, none can be kept.
        tries.encode(&looser)?;
        if !looser.iter().any(|&n| tries.fits(n)) {
            info!("no distance is small enough");
            return Ok(None);
        }
    }
    let mut best = None;
    if tries.passes(start)? {
        if tries.fits(start) {
            best = Some(start);
        }
        for (at, &n) in looser.iter().enumerate() {
            tries.encode(&[n])?;
            if !tries.fits(n) {
                // Its score matters only to go on to a looser one small enough to keep.
                let later = &looser[at + 1..];
                tries.encode(later)?;
                if !later.iter().any(|&l| tries.fits(l)) {
                    break;
                }
            }
            if !tries.passes(n)? {
                break;
            }
            if tries.fits(n) {
                best = Some(n);
            }
        }
    } else if tries.fits(start) {
        // Tighter distances only grow: once one is too big, so are the tighter ones.
        for n in (0..start).rev() {
            tries.encode(&[n])?;
            if !tries.fits(n) {
                break;
            }
            if tries.passes(n)? {
                best = Some(n);
                break;
            }
        }
    }
    Ok(best)
}

/// Compressing a JPEG again: the distances of [`AGAIN_DISTANCES`] encoded by jpegli and measured
/// against the original. The original is decoded and got ready for measuring while the first
/// distance encodes, with `alongside`, or else only once something is to be measured.
struct Again<'j, 'a, F> {
    job: &'j mut Job<'a>,
    input: &'j Path,
    carried: &'j Carried,
    encoded: [Option<Vec<u8>>; AGAIN_DISTANCES.len()],
    /// The original, once decoded; what went wrong decoding it is told only if it is needed.
    reference: Option<Result<Reference, ImageError>>,
    make_reference: Option<F>,
    alongside: bool,
    report: &'j mut dyn FnMut(f64),
    measured: u32,
}

impl<F: FnOnce() -> Result<Reference, ImageError> + Send> Tries for Again<'_, '_, F> {
    /// Encodes the distances `ns` not encoded yet side by side, each a jpegli of its own (ADR
    /// 0068).
    fn encode(&mut self, ns: &[usize]) -> Result<(), ImageError> {
        let todo: Vec<usize> = ns
            .iter()
            .copied()
            .filter(|&n| self.encoded[n].is_none())
            .collect();
        let Some((&first, others)) = todo.split_first() else {
            return Ok(());
        };
        let mut outputs = Vec::new();
        for &n in &todo {
            outputs.push(
                self.job
                    .scratch
                    .file(&format!("d{}.jpg", AGAIN_DISTANCES[n]))?,
            );
        }
        let make = if self.alongside {
            self.make_reference.take()
        } else {
            None
        };
        let (job, input, carried) = (&*self.job, self.input, self.carried);
        let failed = || ImageError::Failed("a thread compressing the image stopped".into());
        let (results, reference) = thread::scope(|scope| {
            let reference = make.map(|make| {
                scope.spawn(move || {
                    share::worker_started();
                    let reference = make()?;
                    reference.prepare();
                    Ok(reference)
                })
            });
            let handles: Vec<_> = others
                .iter()
                .zip(&outputs[1..])
                .map(|(&n, output)| {
                    scope.spawn(move || job.jpegli_into(input, AGAIN_DISTANCES[n], carried, output))
                })
                .collect();
            let mut results =
                vec![job.jpegli_into(input, AGAIN_DISTANCES[first], carried, &outputs[0])];
            results.extend(
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or_else(|_| Err(failed()))),
            );
            let reference = reference.map(|h| h.join().unwrap_or_else(|_| Err(failed())));
            (results, reference)
        });
        if reference.is_some() {
            self.reference = reference;
        }
        for (&n, result) in todo.iter().zip(results) {
            let bytes = result?;
            info!(distance = AGAIN_DISTANCES[n], size = bytes.len(), "encoded");
            self.encoded[n] = Some(bytes);
        }
        Ok(())
    }

    fn fits(&self, n: usize) -> bool {
        self.encoded[n]
            .as_ref()
            .is_some_and(|bytes| bytes.len() as u64 <= self.job.limit)
    }

    fn passes(&mut self, n: usize) -> Result<bool, ImageError> {
        self.job.checkpoint()?;
        if let Some(make) = self.make_reference.take() {
            self.reference = Some(make());
        }
        if self.measured == 0 {
            (self.report)(0.4);
        }
        let reference = match &mut self.reference {
            Some(Ok(reference)) => &*reference,
            slot => {
                return Err(match slot.take() {
                    Some(Err(error)) => error,
                    _ => ImageError::Failed("the original was not decoded".into()),
                });
            }
        };
        let Some(bytes) = &self.encoded[n] else {
            return Err(ImageError::Failed("measured before it was encoded".into()));
        };
        let pixels = decode_with_image(bytes, false)?.reference.pixels;
        let score = reference.score(&pixels);
        self.measured += 1;
        (self.report)(0.4 + 0.18 * f64::from(self.measured));
        info!(
            distance = AGAIN_DISTANCES[n],
            size = bytes.len(),
            ?score,
            "measured"
        );
        Ok(score.is_some_and(|s| s >= AGAIN_SCORE))
    }
}

/// Checks jpegli's result really is a whole picture of the expected size.
fn check_jpeg(bytes: &[u8], expected: (u32, u32)) -> Result<(), ImageError> {
    let dimensions = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .ok_or_else(|| ImageError::Failed("jpegli's result cannot be read".into()))?;
    if dimensions != expected {
        return Err(ImageError::Failed(format!(
            "jpegli's result is {dimensions:?}, expected {expected:?}"
        )));
    }
    Ok(())
}

/// Intermediate files of one image, in the system's temporary folder, deleted when done. Each is
/// noted as a leftover too, so a crash never leaves them behind for good (ADR 0017).
#[derive(Default)]
struct Scratch {
    files: Vec<PathBuf>,
}

impl Scratch {
    fn file(&mut self, name: &str) -> io::Result<PathBuf> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "gracil-image-{}-{id:x}-{name}",
            leftovers::run_tag()
        ));
        leftovers::record_scratch(&path);
        self.files.push(path.clone());
        Ok(path)
    }

    /// A copy of the image `data` read from `source`, with the same extension, on this computer.
    fn copy_of(&mut self, data: &[u8], source: &Path) -> io::Result<PathBuf> {
        let extension = source.extension().map_or_else(String::new, |extension| {
            extension.to_string_lossy().into_owned()
        });
        let path = self.file(&format!("source.{extension}"))?;
        fs::write(&path, data)?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for file in &self.files {
            if let Err(error) = fs::remove_file(file)
                && error.kind() != io::ErrorKind::NotFound
            {
                warn!(%error, ?file, "could not remove an intermediate image file");
            }
        }
    }
}

#[cfg(test)]
mod tests;
