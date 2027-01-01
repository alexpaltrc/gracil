//! Carrying a photo's information into the JPEG jpegli writes.
//!
//! jpegli keeps the color profile of a JPEG it reads, but not its EXIF data (date taken, camera,
//! location, orientation), its XMP data or its IPTC captions. Gracil copies those segments from
//! the original into the result itself, right after the result's opening segments (ADR 0034).

use std::borrow::Cow;

use super::{exif, gain_map, xmp};

const SOI: u8 = 0xd8;
const EOI: u8 = 0xd9;
const SOS: u8 = 0xda;
const APP0: u8 = 0xe0;
const APP1: u8 = 0xe1;
const APP2: u8 = 0xe2;
const APP13: u8 = 0xed;

const EXIF: &[u8] = b"Exif\0\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ICC: &[u8] = b"ICC_PROFILE\0";
/// Where every picture in the file is, as the Multi-Picture Format says it.
const MPF: &[u8] = b"MPF\0";
/// What an iPhone calls the map of its photo's extra brightness.
const APPLE_MAP: &[u8] = b"urn:com:apple:photo:2020:aux:hdrgainmap";
/// The most a segment can hold, its 2-byte length included.
const MAX_SEGMENT: usize = 0xffff;

/// One segment before the picture data: its marker and what follows its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Segment<'a> {
    marker: u8,
    /// Where `payload` starts in the file.
    at: usize,
    payload: &'a [u8],
}

/// The segments before the picture data, or `None` if `data` is not a JPEG.
fn segments(data: &[u8]) -> Option<Vec<Segment<'_>>> {
    opening(data).map(|(segments, _)| segments)
}

/// The segments before the picture data, and where that data's first marker is.
fn opening(data: &[u8]) -> Option<(Vec<Segment<'_>>, usize)> {
    if data.get(..2)? != [0xff, SOI] {
        return None;
    }
    let mut found = Vec::new();
    let mut at = 2;
    loop {
        // Fill bytes may come before a marker.
        while data.get(at) == Some(&0xff) && data.get(at + 1) == Some(&0xff) {
            at += 1;
        }
        if *data.get(at)? != 0xff {
            return None;
        }
        let marker = *data.get(at + 1)?;
        if marker == SOS {
            return Some((found, at));
        }
        let length = usize::from(u16::from_be_bytes([*data.get(at + 2)?, *data.get(at + 3)?]));
        let payload = data.get(at + 4..at + 2 + length)?;
        found.push(Segment {
            marker,
            at: at + 4,
            payload,
        });
        at += 2 + length;
    }
}

/// Where the picture in a JPEG ends: right after its end marker, past every scan.
fn picture_end(data: &[u8]) -> Option<usize> {
    let (_, mut at) = opening(data)?;
    loop {
        // To the next marker. In the picture data an 0xff is followed by a 0, or is one of the
        // restart marks, which are part of it; several in a row are filling.
        at += data.get(at..)?.windows(2).position(|pair| {
            pair[0] == 0xff && !matches!(pair[1], 0 | 0xff | 0x01 | 0xd0..=0xd7)
        })?;
        if data[at + 1] == EOI {
            return Some(at + 2);
        }
        let length = usize::from(u16::from_be_bytes([*data.get(at + 2)?, *data.get(at + 3)?]));
        at += 2 + length;
    }
}

/// What follows the picture and is kept with it, byte for byte: the few seconds of video a phone
/// records with a photo (ADR 0097), and the map of its extra brightness (ADR 0101). `None` when
/// there is neither.
pub fn kept_after(data: &[u8]) -> Option<&[u8]> {
    let after = data.get(picture_end(data)?..)?;
    (has_video(after) || has_gain_map(after)).then_some(after)
}

fn has_video(after: &[u8]) -> bool {
    // An MP4 starts with a short box that says so.
    after.windows(8).any(|start| {
        &start[4..] == b"ftyp"
            && start[..2] == [0, 0]
            && u16::from_be_bytes([start[2], start[3]]) >= 16
    })
}

/// Whether a whole picture in `after` says it is a gain map.
fn has_gain_map(after: &[u8]) -> bool {
    after
        .windows(3)
        .enumerate()
        .filter(|(_, bytes)| *bytes == [0xff, SOI, 0xff])
        .any(|(at, _)| {
            let picture = &after[at..];
            let says_so = segments(picture).is_some_and(|segments| {
                segments.iter().any(|s| match s.marker {
                    APP1 => {
                        s.payload.starts_with(XMP)
                            && (xmp::is_gain_map(s.payload)
                                || s.payload.windows(APPLE_MAP.len()).any(|b| b == APPLE_MAP))
                    }
                    APP2 => s.payload.starts_with(gain_map::ISO),
                    _ => false,
                })
            });
            says_so && picture_end(picture).is_some()
        })
}

/// `made`, the new picture of `original`, with what followed the old one after it, and the list of
/// where every picture is, if the original had one, telling their new places.
pub fn with_after(original: &[u8], made: Vec<u8>, after: &[u8]) -> Vec<u8> {
    let old_end = original.len() - after.len();
    let list = segments(original)
        .unwrap_or_default()
        .into_iter()
        .find(|s| s.marker == APP2 && s.payload.starts_with(MPF));
    let moved = list.and_then(|list| {
        let at = list_place(&made)?;
        let new_end = made.len() + 4 + list.payload.len();
        let mut payload = list.payload.to_vec();
        move_pictures(&mut payload, list.at, old_end, at + 4, new_end)?;
        Some(insert(&made, at, &encode(APP2, &payload)))
    });
    let mut out = moved.unwrap_or(made);
    out.extend_from_slice(after);
    out
}

/// `picture` with `map`, its gain map, after it, and the list of where both are. The rest of what
/// tells them apart is in what `picture` carries ([`Carried::with_gain_map`]).
pub fn with_gain_map(picture: &[u8], map: &[u8]) -> Option<Vec<u8>> {
    let at = list_place(picture)?;
    let end = u32::try_from(picture.len() + 4 + LIST_BYTES).ok()?;
    let offset = end - u32::try_from(at + 4 + MPF.len()).ok()?;
    let mut list = MPF.to_vec();
    list.extend_from_slice(b"MM\0\x2a\0\0\0\x08\0\x03");
    list.extend_from_slice(b"\xb0\0\0\x07\0\0\0\x040100");
    list.extend_from_slice(b"\xb0\x01\0\x04\0\0\0\x01\0\0\0\x02");
    list.extend_from_slice(b"\xb0\x02\0\x07\0\0\0\x20\0\0\0\x32\0\0\0\0");
    for (kind, size, offset) in [(0x0003_0000, end, 0), (0, map.len() as u32, offset)] {
        for value in [kind, size, offset, 0] {
            list.extend_from_slice(&u32::to_be_bytes(value));
        }
    }
    debug_assert_eq!(list.len(), LIST_BYTES);
    let mut out = insert(picture, at, &encode(APP2, &list));
    out.extend_from_slice(map);
    Some(out)
}

/// How long the list [`with_gain_map`] writes is.
const LIST_BYTES: usize = 86;

/// Where the list of pictures goes: after everything else said before the picture itself.
fn list_place(data: &[u8]) -> Option<usize> {
    let said = segments(data)?
        .into_iter()
        .take_while(|s| matches!(s.marker, 0xe0..=0xef))
        .last();
    Some(said.map_or(2, |s| s.at + s.payload.len()))
}

fn insert(data: &[u8], at: usize, segment: &[u8]) -> Vec<u8> {
    [&data[..at], segment, &data[at..]].concat()
}

/// Rewrites a list of pictures, whose segment's content was at `old_at` and is now at `new_at`,
/// for a first picture that ended at `old_end` and now ends at `new_end`. `None` when it doesn't
/// read well or names something that isn't after the first picture.
fn move_pictures(
    list: &mut [u8],
    old_at: usize,
    old_end: usize,
    new_at: usize,
    new_end: usize,
) -> Option<()> {
    let little = list.get(4..6)? == b"II";
    let read = |list: &[u8], at: usize, bytes: usize| -> Option<usize> {
        let value = list.get(MPF.len() + at..MPF.len() + at + bytes)?;
        let add = |sum: usize, byte: &u8| sum << 8 | usize::from(*byte);
        Some(if little {
            value.iter().rev().fold(0, add)
        } else {
            value.iter().fold(0, add)
        })
    };
    let write = |list: &mut [u8], at: usize, value: usize| {
        let value = u32::try_from(value).ok()?;
        let bytes = if little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        list.get_mut(MPF.len() + at..MPF.len() + at + 4)?
            .copy_from_slice(&bytes);
        Some(())
    };
    let directory = read(list, 4, 4)?;
    let pictures = (0..read(list, directory, 2)?)
        .map(|n| directory + 2 + n * 12)
        .find(|&entry| read(list, entry, 2) == Some(0xb002))?;
    let (bytes, start) = (read(list, pictures + 4, 4)?, read(list, pictures + 8, 4)?);
    write(list, start + 4, new_end)?;
    for entry in (16..bytes).step_by(16).map(|n| start + n) {
        let offset = read(list, entry + 8, 4)?;
        let after = (old_at + MPF.len() + offset).checked_sub(old_end)?;
        write(list, entry + 8, new_end + after - new_at - MPF.len())?;
    }
    Some(())
}

/// The most a segment can hold of what it is for.
const ROOM: usize = MAX_SEGMENT - 2;
/// The longest XMP packet a JPEG can hold.
pub const XMP_ROOM: usize = ROOM - XMP.len();

/// The information worth carrying over from a JPEG, as whole segments ready to insert.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Carried {
    segments: Vec<Vec<u8>>,
}

impl Carried {
    /// EXIF, XMP and IPTC segments from `original`. With `whole`, what follows the picture is kept
    /// as it is (ADRs 0097 and 0101), so what says that a gain map is there stays too; without,
    /// there is none, and an XMP packet describing one is left behind.
    pub fn from_jpeg(original: &[u8], whole: bool) -> Self {
        let segments = segments(original)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| match s.marker {
                APP1 => {
                    s.payload.starts_with(EXIF)
                        || (s.payload.starts_with(XMP) && (whole || !xmp::is_gain_map(s.payload)))
                }
                APP2 => whole && s.payload.starts_with(gain_map::ISO),
                APP13 => true,
                _ => false,
            })
            .map(|s| encode(s.marker, s.payload))
            .collect();
        Self { segments }
    }

    /// EXIF data (a TIFF structure), XMP data and an ICC profile from a picture of another format.
    /// EXIF data too large for a JPEG keeps what fits of it.
    pub fn from_parts(exif: Option<&[u8]>, xmp: Option<&[u8]>, icc: Option<&[u8]>) -> Self {
        let mut segments = Vec::new();
        if let Some(tiff) = exif {
            let room = ROOM - EXIF.len();
            let fitting = if tiff.len() <= room {
                Some(Cow::Borrowed(tiff))
            } else {
                exif::rewritten(tiff, room).map(Cow::Owned)
            };
            if let Some(tiff) = fitting {
                segments.push(encode(APP1, &[EXIF, &tiff].concat()));
            }
        }
        if let Some(xmp) = xmp
            && XMP.len() + xmp.len() <= ROOM
        {
            segments.push(encode(APP1, &[XMP, xmp].concat()));
        }
        if let Some(icc) = icc {
            segments.extend(icc_segments(icc));
        }
        Self { segments }
    }

    /// What the main picture of a photo says when a gain map follows it.
    pub fn with_gain_map(mut self) -> Self {
        let says = [gain_map::ISO, gain_map::ISO_VERSIONS].concat();
        self.segments.push(encode(APP2, &says));
        self
    }

    /// What a gain map says of itself.
    pub fn of_gain_map(meaning: &gain_map::Meaning) -> Self {
        let mut carried = Self::from_parts(None, Some(&meaning.xmp()), None);
        carried.segments.push(encode(APP2, &meaning.iso_segment()));
        carried
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// `result` with the carried segments inserted after its opening JFIF segment, if it has one,
    /// or right after its start. Segments of the same kind already in `result` are replaced.
    pub fn insert_into(&self, result: &[u8]) -> Option<Vec<u8>> {
        let existing = segments(result)?;
        let carries = |marker: u8, prefix: &[u8]| {
            self.segments
                .iter()
                .any(|s| s[1] == marker && s.get(4..).is_some_and(|p| p.starts_with(prefix)))
        };
        let mut out =
            Vec::with_capacity(result.len() + self.segments.iter().map(Vec::len).sum::<usize>());
        out.extend_from_slice(&[0xff, SOI]);
        let mut inserted = false;
        let mut at = 2;
        for segment in &existing {
            let whole = 4 + segment.payload.len();
            // Find this segment's start in `result`, past any fill bytes.
            while result[at + 1] == 0xff {
                at += 1;
            }
            let bytes = &result[at..at + whole];
            at += whole;
            if !inserted && segment.marker != APP0 {
                self.segments.iter().for_each(|s| out.extend_from_slice(s));
                inserted = true;
            }
            let replaced = (segment.marker == APP1
                && (carries(APP1, EXIF) && segment.payload.starts_with(EXIF)
                    || carries(APP1, XMP) && segment.payload.starts_with(XMP)))
                || (segment.marker == APP2
                    && carries(APP2, ICC)
                    && segment.payload.starts_with(ICC))
                || (segment.marker == APP13 && carries(APP13, b""));
            if !replaced {
                out.extend_from_slice(bytes);
            }
        }
        if !inserted {
            self.segments.iter().for_each(|s| out.extend_from_slice(s));
        }
        out.extend_from_slice(&result[at..]);
        Some(out)
    }
}

/// A segment with its marker and length.
fn encode(marker: u8, payload: &[u8]) -> Vec<u8> {
    let length = (payload.len() + 2) as u16;
    let mut segment = vec![0xff, marker];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(payload);
    segment
}

/// An ICC profile split across as many APP2 segments as it needs.
fn icc_segments(icc: &[u8]) -> Vec<Vec<u8>> {
    let room = MAX_SEGMENT - 2 - ICC.len() - 2;
    let chunks: Vec<&[u8]> = icc.chunks(room).collect();
    let Ok(count) = u8::try_from(chunks.len()) else {
        return Vec::new();
    };
    chunks
        .iter()
        .enumerate()
        .map(|(n, chunk)| {
            let mut payload = ICC.to_vec();
            payload.extend_from_slice(&[n as u8 + 1, count]);
            payload.extend_from_slice(chunk);
            encode(APP2, &payload)
        })
        .collect()
}

/// The EXIF data in a JPEG, as a TIFF structure.
#[cfg(test)]
pub fn exif_of(data: &[u8]) -> Option<&[u8]> {
    segments(data)?
        .into_iter()
        .find(|s| s.marker == APP1 && s.payload.starts_with(EXIF))
        .map(|s| &s.payload[EXIF.len()..])
}

/// Whether a JPEG carries an ICC profile.
#[cfg(test)]
pub fn has_icc(data: &[u8]) -> bool {
    segments(data)
        .unwrap_or_default()
        .iter()
        .any(|s| s.marker == APP2 && s.payload.starts_with(ICC))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(segments: &[Vec<u8>]) -> Vec<u8> {
        let mut data = vec![0xff, SOI];
        segments.iter().for_each(|s| data.extend_from_slice(s));
        data.extend_from_slice(&[0xff, SOS, 0, 2, 1, 2, 3, 0xff, 0xd9]);
        data
    }

    fn jfif() -> Vec<u8> {
        encode(APP0, b"JFIF\0\x01\x02\0\0\x01\0\x01\0\0")
    }

    #[test]
    fn copies_exif_xmp_and_iptc_after_jfif() {
        let exif = encode(APP1, b"Exif\0\0MM\0*");
        let xmp = encode(APP1, &[XMP, b"<x/>"].concat());
        let iptc = encode(APP13, b"Photoshop 3.0\0");
        let mpf = encode(APP2, b"MPF\0data");
        let original = jpeg(&[jfif(), exif.clone(), mpf, xmp.clone(), iptc.clone()]);
        let icc = encode(APP2, b"ICC_PROFILE\0\x01\x01profile");
        let result = jpeg(&[jfif(), icc.clone()]);

        let carried = Carried::from_jpeg(&original, false);
        let out = carried.insert_into(&result).unwrap();
        assert_eq!(out, jpeg(&[jfif(), exif, xmp, iptc, icc]));
        assert_eq!(exif_of(&out), Some(&b"MM\0*"[..]));
        assert!(has_icc(&out));
    }

    #[test]
    fn leaves_a_gain_map_description_behind() {
        let original = jpeg(&[encode(APP1, &[XMP, b"<hdrgm:Version/>"].concat())]);
        assert!(Carried::from_jpeg(&original, false).is_empty());
        assert!(!Carried::from_jpeg(&original, true).is_empty());
    }

    #[test]
    fn finds_the_video_after_a_photo_with_movement() {
        let mp4 = b"\0\0\0\x18ftypmp42\0\0\0\0isommp42";
        // Several scans, a restart mark, an escaped 0xff and filling before the end.
        let mut photo = jpeg(&[jfif()]);
        photo.truncate(photo.len() - 2);
        photo.extend_from_slice(&[0xff, 0, 0xff, 0xd3, 9, 0xff, SOS, 0, 4, 0xff, EOI, 7]);
        photo.extend_from_slice(&[0xff, 0xff, EOI]);
        assert_eq!(picture_end(&photo), Some(photo.len()));
        assert_eq!(kept_after(&photo), None);

        // Straight after it, or after what the phone's maker puts between.
        for between in [&b""[..], &b"MotionPhoto_Data"[..]] {
            let after = [between, mp4, b"SEFT"].concat();
            let whole = [&photo[..], &after].concat();
            assert_eq!(kept_after(&whole), Some(&after[..]));
        }
        // Something else after the picture, or a picture cut short.
        assert_eq!(kept_after(&[&photo[..], b"ftyp and more"].concat()), None);
        assert_eq!(kept_after(&photo[..photo.len() - 1]), None);
        assert_eq!(kept_after(b""), None);
    }

    #[test]
    fn inserts_right_after_the_start_without_jfif() {
        let carried = Carried::from_parts(Some(b"II*\0"), None, None);
        let dqt = encode(0xdb, &[0; 65]);
        let out = carried
            .insert_into(&jpeg(std::slice::from_ref(&dqt)))
            .unwrap();
        assert_eq!(out, jpeg(&[encode(APP1, b"Exif\0\0II*\0"), dqt]));
    }

    #[test]
    fn carries_the_description_of_another_format() {
        let carried = Carried::from_parts(None, Some(b"<x/>"), None);
        let out = carried.insert_into(&jpeg(&[jfif()])).unwrap();
        let xmp = encode(APP1, &[XMP, b"<x/>"].concat());
        assert_eq!(out, jpeg(&[jfif(), xmp]));
        // One that no segment can hold is left out, and the rest still goes.
        let carried = Carried::from_parts(None, Some(&[b' '; 70_000]), Some(b"profile"));
        assert_eq!(carried.segments.len(), 1);
    }

    #[test]
    fn a_large_profile_is_split() {
        let icc = vec![7u8; 150_000];
        let segments = icc_segments(&icc);
        assert_eq!(segments.len(), 3);
        assert!(segments.iter().all(|s| s.len() <= MAX_SEGMENT + 2));
        let rejoined: Vec<u8> = segments.iter().flat_map(|s| s[18..].to_vec()).collect();
        assert_eq!(rejoined, icc);
        assert_eq!(&segments[2][16..18], &[3, 3]);
    }

    #[test]
    fn not_a_jpeg_is_refused() {
        assert_eq!(Carried::default().insert_into(b"PNG"), None);
        assert_eq!(exif_of(b""), None);
    }

    /// A gain map as Ultra HDR stores it: a picture that says it is one.
    fn a_map() -> Vec<u8> {
        jpeg(&[
            jfif(),
            encode(APP1, &[XMP, b"<hdrgm:GainMapMax/>"].concat()),
        ])
    }

    #[test]
    fn finds_the_gain_map_after_a_photo_however_it_says_so() {
        let photo = jpeg(&[jfif()]);
        let ways = [
            encode(APP1, &[XMP, b"<hdrgm:GainMapMax/>"].concat()),
            encode(APP1, &[XMP, APPLE_MAP].concat()),
            encode(APP2, &[gain_map::ISO, b"said"].concat()),
        ];
        for way in ways {
            let map = jpeg(&[jfif(), way]);
            let after = [b"\0\0", &map[..]].concat();
            assert_eq!(kept_after(&[&photo[..], &after].concat()), Some(&after[..]));
            // One cut short is of no use.
            let cut = &after[..after.len() - 1];
            assert_eq!(kept_after(&[&photo[..], cut].concat()), None);
        }
        // A small preview is not a gain map.
        assert_eq!(kept_after(&[&photo[..], &photo].concat()), None);
    }

    /// Every picture the list of pictures in `data` names, read as a viewer does.
    fn listed(data: &[u8], little: bool) -> Vec<&[u8]> {
        let list = segments(data)
            .unwrap()
            .into_iter()
            .find(|s| s.payload.starts_with(MPF))
            .unwrap();
        let base = list.at + MPF.len();
        let number = |at: usize| {
            let bytes = data[base + at..base + at + 4].try_into().unwrap();
            (if little {
                u32::from_le_bytes(bytes)
            } else {
                u32::from_be_bytes(bytes)
            }) as usize
        };
        [50, 66]
            .map(|entry| {
                let (size, offset) = (number(entry + 4), number(entry + 8));
                let start = if offset == 0 { 0 } else { base + offset };
                &data[start..start + size]
            })
            .to_vec()
    }

    /// The list [`with_gain_map`] writes, with its numbers the other way round.
    fn little_list(size: u32, offset: u32) -> Vec<u8> {
        let mut list = b"MPF\0II\x2a\0\x08\0\0\0\x03\0".to_vec();
        list.extend_from_slice(b"\0\xb0\x07\0\x04\0\0\x000100");
        list.extend_from_slice(b"\x01\xb0\x04\0\x01\0\0\0\x02\0\0\0");
        list.extend_from_slice(b"\x02\xb0\x07\0\x20\0\0\0\x32\0\0\0\0\0\0\0");
        for value in [0x0003_0000, 1, 0, 0, 0, size, offset, 0] {
            list.extend_from_slice(&u32::to_le_bytes(value));
        }
        encode(APP2, &list)
    }

    #[test]
    fn the_list_of_pictures_tells_where_each_one_ends_up() {
        let map = a_map();
        let profile = encode(APP2, b"ICC_PROFILE\0\x01\x01profile");
        let photo = jpeg(&[jfif(), profile.clone()]);
        let whole = with_gain_map(&photo, &map).unwrap();
        let first = whole.len() - map.len();
        assert_eq!(listed(&whole, false), [&whole[..first], &map]);
        assert_eq!(kept_after(&whole), Some(&map[..]));

        // Compressed: the new picture has another size, and the list another place.
        let made = jpeg(&[jfif(), profile, encode(0xdb, &[0; 65])]);
        let out = with_after(&whole, made.clone(), &map);
        assert_eq!(out, with_gain_map(&made, &map).unwrap());

        // The same with the numbers the other way round, and something before the map.
        let after = [b"\0\0\0", &map[..]].concat();
        let end = jpeg(&[little_list(0, 0)]).len();
        // The list's content starts at 6, and its own numbers count from 10.
        let list = little_list(map.len() as u32, (end + 3 - 10) as u32);
        let whole = [jpeg(&[list]), after.clone()].concat();
        assert_eq!(listed(&whole, true)[1], map);
        let out = with_after(&whole, made, &after);
        let first = out.len() - after.len();
        assert_eq!(listed(&out, true), [&out[..first], &map]);
    }

    #[test]
    fn a_list_of_pictures_that_makes_no_sense_is_left_out() {
        let map = a_map();
        let made = jpeg(&[jfif()]);
        let plain = [&made[..], &map].concat();
        // One names a picture inside the first, one is cut short, and one isn't a list.
        let lists = [
            little_list(map.len() as u32, 4),
            encode(APP2, b"MPF\0II\x2a\0\x08\0\0\0\x03\0"),
            encode(APP2, b"MPF\0"),
        ];
        for list in lists {
            let whole = [&jpeg(&[list])[..], &map].concat();
            assert_eq!(with_after(&whole, made.clone(), &map), plain);
        }
    }

    #[test]
    fn a_photo_with_its_gain_map_goes_on_saying_so() {
        let iso = encode(APP2, &[gain_map::ISO, gain_map::ISO_VERSIONS].concat());
        let original = jpeg(&[jfif(), iso.clone()]);
        assert!(Carried::from_jpeg(&original, false).is_empty());
        for carried in [
            Carried::from_jpeg(&original, true),
            Carried::default().with_gain_map(),
        ] {
            assert_eq!(carried.segments, std::slice::from_ref(&iso));
        }
    }
}
