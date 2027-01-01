//! What Gracil changes in EXIF data: the orientation, and what doesn't fit.
//!
//! EXIF data is carried over as it is (ADR 0034, item 10), except when Gracil has already turned
//! the picture upright itself (formats other than JPEG); then the orientation must say "upright",
//! or viewers would turn it a second time.
//! EXIF data too large for a JPEG, and what a TIFF says about itself, are written anew.

const ORIENTATION: u16 = 0x0112;
const SHORT: u16 = 3;

/// `data` without a leading `Exif\0\0`, which some files put before the TIFF structure.
pub fn strip_prefix(data: &[u8]) -> &[u8] {
    data.strip_prefix(b"Exif\0\0").unwrap_or(data)
}

/// The orientation recorded in a TIFF structure, 1 to 8, if there is one.
#[cfg(test)]
pub fn orientation(tiff: &[u8]) -> Option<u16> {
    let (at, order) = orientation_value(tiff)?;
    order.u16(tiff, at)
}

/// Records "upright" (1) as the orientation, if the data has one. Returns whether it changed.
pub fn set_upright(tiff: &mut [u8]) -> bool {
    let Some((at, order)) = orientation_value(tiff) else {
        return false;
    };
    let upright = order.short(1);
    if tiff[at..at + 2] == upright {
        return false;
    }
    tiff[at..at + 2].copy_from_slice(&upright);
    true
}

/// How much brighter than white an iPhone's photo gets, from the camera's private notes: entries
/// 33 and 48, put together as Apple says ("Applying Apple HDR effect to your photos").
pub fn apple_headroom(tiff: &[u8]) -> Option<f64> {
    const NOTES: u16 = 0x927c;
    const START: &[u8] = b"Apple iOS\0\0\x01MM";
    let order = order(tiff)?;
    let main = entries(tiff, order, order.u32(tiff, 4)? as usize);
    let camera = main.iter().find(|entry| entry.tag == EXIF_DIRECTORY)?;
    let camera = entries(tiff, order, order.u32(camera.value, 0)? as usize);
    let notes = camera.iter().find(|entry| entry.tag == NOTES)?.value;
    if !notes.starts_with(START) {
        return None;
    }
    let said = entries(notes, Order::Big, START.len());
    let number = |tag: u16| {
        let value = said.iter().find(|entry| entry.tag == tag)?.value;
        let n = Order::Big.u32(value, 0)?.cast_signed();
        let d = Order::Big.u32(value, 4)?.cast_signed();
        (d != 0).then(|| f64::from(n) / f64::from(d))
    };
    let (first, second) = (number(33), number(48));
    if first.is_none() && second.is_none() {
        return None;
    }
    let (first, second) = (first.unwrap_or(0.0), second.unwrap_or(0.0));
    let stops = match (first < 1.0, second <= 0.01) {
        (true, true) => 1.8 - 20.0 * second,
        (true, false) => 1.601 - 0.101 * second,
        (false, true) => 3.0 - 70.0 * second,
        (false, false) => 2.303 - 0.303 * second,
    };
    Some(stops.max(0.0).exp2())
}

/// The entries of the main directory that describe a picture rather than lay it out: description,
/// maker, model, orientation, resolution and its unit, program, date, author, copyright, stars,
/// and the title, comment, author, keywords and subject Windows writes.
const DESCRIBING: [u16; 18] = [
    0x010e,
    0x010f,
    0x0110,
    ORIENTATION,
    0x011a,
    0x011b,
    0x0128,
    0x0131,
    0x0132,
    0x013b,
    0x4746,
    0x4749,
    0x8298,
    0x9c9b,
    0x9c9c,
    0x9c9d,
    0x9c9e,
    0x9c9f,
];
/// Where the camera's own directory is, and the place's.
const EXIF_DIRECTORY: u16 = 0x8769;
const PLACE_DIRECTORY: u16 = 0x8825;
/// Inside the camera's directory, one whose position would no longer be right.
const INTEROPERABILITY: u16 = 0xa005;
const LONG: u16 = 4;

/// One entry of a directory: its tag, type and count, and its value's bytes.
struct Entry<'a> {
    tag: u16,
    kind: u16,
    count: u32,
    value: &'a [u8],
}

/// What a TIFF structure says about its picture, written anew in at most `room` bytes: from a TIFF
/// file, whose own directory also lays out the picture, or from EXIF data too large to carry as it
/// is. The largest values, such as a camera's private notes, are the first to be left out, and a
/// thumbnail always is.
pub fn rewritten(tiff: &[u8], room: usize) -> Option<Vec<u8>> {
    let order = order(tiff)?;
    let main = entries(tiff, order, order.u32(tiff, 4)? as usize);
    let inside = |tag: u16| {
        let pointer = main.iter().find(|entry| entry.tag == tag);
        pointer
            .and_then(|entry| order.u32(entry.value, 0))
            .map(|at| entries(tiff, order, at as usize))
            .unwrap_or_default()
    };
    let (camera, place) = (inside(EXIF_DIRECTORY), inside(PLACE_DIRECTORY));

    let wanted = |(directory, entry): &(usize, Entry<'_>)| match directory {
        0 => DESCRIBING.contains(&entry.tag),
        _ => entry.tag != INTEROPERABILITY,
    };
    let mut all: Vec<(usize, Entry<'_>)> = [main, camera, place]
        .into_iter()
        .enumerate()
        .flat_map(|(n, entries)| entries.into_iter().map(move |entry| (n, entry)))
        .filter(wanted)
        .collect();
    // The smallest first, as many as there is room for.
    all.sort_by_key(|(_, entry)| entry.value.len());
    // The header, the ends of three directories and the main one's two pointers.
    let mut used = 8 + 3 * 6 + 2 * 12;
    let mut kept: [Vec<Entry<'_>>; 3] = Default::default();
    for (directory, entry) in all {
        used += 12 + entry.value.len().next_multiple_of(2);
        if used > room {
            break;
        }
        kept[directory].push(entry);
    }
    if kept.iter().all(Vec::is_empty) {
        return None;
    }

    let [mut main, camera, place] = kept;
    let mut out = tiff[..4].to_vec();
    out.extend_from_slice(&[0; 4]);
    let mut pointers = Vec::new();
    for (tag, entries) in [(EXIF_DIRECTORY, camera), (PLACE_DIRECTORY, place)] {
        if !entries.is_empty() {
            let at = write_directory(&mut out, order, entries);
            pointers.push((tag, order.long(at)));
        }
    }
    main.extend(pointers.iter().map(|(tag, at)| Entry {
        tag: *tag,
        kind: LONG,
        count: 1,
        value: at,
    }));
    let at = write_directory(&mut out, order, main);
    out[4..8].copy_from_slice(&order.long(at));
    Some(out)
}

/// The entries of the directory at `at` whose values are all there.
fn entries(tiff: &[u8], order: Order, at: usize) -> Vec<Entry<'_>> {
    let read = |entry: usize| {
        let kind = order.u16(tiff, entry + 2)?;
        let count = order.u32(tiff, entry + 4)?;
        let each = match kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 | 13 => 4,
            5 | 10 | 12 => 8,
            _ => return None,
        };
        let length = (count as usize).checked_mul(each)?;
        let start = match length {
            0..=4 => entry + 8,
            _ => order.u32(tiff, entry + 8)? as usize,
        };
        Some(Entry {
            tag: order.u16(tiff, entry)?,
            kind,
            count,
            value: tiff.get(start..start.checked_add(length)?)?,
        })
    };
    let count = order.u16(tiff, at).unwrap_or(0);
    (0..usize::from(count))
        .filter_map(|n| read(at + 2 + n * 12))
        .collect()
}

/// Adds a directory and its values to `out`. Returns where it starts.
fn write_directory(out: &mut Vec<u8>, order: Order, mut entries: Vec<Entry<'_>>) -> u32 {
    entries.sort_by_key(|entry| entry.tag);
    let start = out.len();
    // The values follow the directory: its count, its entries, and that no other comes next.
    let mut value_at = start + 2 + entries.len() * 12 + 4;
    out.extend_from_slice(&order.short(entries.len() as u16));
    for entry in &entries {
        out.extend_from_slice(&order.short(entry.tag));
        out.extend_from_slice(&order.short(entry.kind));
        out.extend_from_slice(&order.long(entry.count));
        if entry.value.len() <= 4 {
            let mut value = [0; 4];
            value[..entry.value.len()].copy_from_slice(entry.value);
            out.extend_from_slice(&value);
        } else {
            out.extend_from_slice(&order.long(value_at as u32));
            value_at += entry.value.len().next_multiple_of(2);
        }
    }
    out.extend_from_slice(&[0; 4]);
    for entry in entries.iter().filter(|entry| entry.value.len() > 4) {
        out.extend_from_slice(entry.value);
        out.resize(out.len().next_multiple_of(2), 0);
    }
    start as u32
}

#[derive(Clone, Copy)]
enum Order {
    Little,
    Big,
}

impl Order {
    fn u16(self, data: &[u8], at: usize) -> Option<u16> {
        let bytes = data.get(at..at + 2)?.try_into().ok()?;
        Some(match self {
            Self::Little => u16::from_le_bytes(bytes),
            Self::Big => u16::from_be_bytes(bytes),
        })
    }

    fn u32(self, data: &[u8], at: usize) -> Option<u32> {
        let bytes = data.get(at..at + 4)?.try_into().ok()?;
        Some(match self {
            Self::Little => u32::from_le_bytes(bytes),
            Self::Big => u32::from_be_bytes(bytes),
        })
    }

    fn short(self, value: u16) -> [u8; 2] {
        match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        }
    }

    fn long(self, value: u32) -> [u8; 4] {
        match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        }
    }
}

/// The byte order of a TIFF structure, or `None` if it isn't one.
fn order(tiff: &[u8]) -> Option<Order> {
    match tiff.get(..4)? {
        b"II*\0" => Some(Order::Little),
        b"MM\0*" => Some(Order::Big),
        _ => None,
    }
}

/// Where the orientation's value sits in the first directory (IFD0), and the byte order.
fn orientation_value(tiff: &[u8]) -> Option<(usize, Order)> {
    let order = order(tiff)?;
    let ifd = order.u32(tiff, 4)? as usize;
    let count = usize::from(order.u16(tiff, ifd)?);
    (0..count).find_map(|n| {
        let entry = ifd + 2 + n * 12;
        let is_orientation = order.u16(tiff, entry)? == ORIENTATION
            && order.u16(tiff, entry + 2)? == SHORT
            && order.u32(tiff, entry + 4)? == 1;
        // A single short sits at the start of the entry's 4-byte value field.
        (is_orientation && tiff.len() >= entry + 10).then_some((entry + 8, order))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A TIFF structure with one entry: the orientation.
    pub(crate) fn with_orientation(value: u16, little: bool) -> Vec<u8> {
        let mut tiff = Vec::new();
        let u16_ = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let u32_ = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        tiff.extend_from_slice(if little { b"II*\0" } else { b"MM\0*" });
        tiff.extend_from_slice(&u32_(8));
        tiff.extend_from_slice(&u16_(1));
        tiff.extend_from_slice(&u16_(ORIENTATION));
        tiff.extend_from_slice(&u16_(SHORT));
        tiff.extend_from_slice(&u32_(1));
        tiff.extend_from_slice(&u16_(value));
        tiff.extend_from_slice(&[0, 0]);
        tiff.extend_from_slice(&u32_(0));
        tiff
    }

    #[test]
    fn turns_the_orientation_upright_in_either_byte_order() {
        for little in [true, false] {
            let mut tiff = with_orientation(6, little);
            assert_eq!(orientation(&tiff), Some(6));
            assert!(set_upright(&mut tiff));
            assert_eq!(orientation(&tiff), Some(1));
            assert!(!set_upright(&mut tiff));
        }
    }

    #[test]
    fn leaves_data_without_an_orientation_alone() {
        let mut nothing = b"MM\0*\0\0\0\x08\0\0".to_vec();
        assert!(!set_upright(&mut nothing));
        assert!(!set_upright(&mut [1, 2, 3]));
        assert_eq!(orientation(b"garbage"), None);
    }

    #[test]
    fn the_exif_prefix_is_optional() {
        assert_eq!(strip_prefix(b"Exif\0\0MM"), b"MM");
        assert_eq!(strip_prefix(b"MM"), b"MM");
    }

    #[test]
    fn data_too_large_loses_its_largest_values_first() {
        for order in [Order::Little, Order::Big] {
            let entry = |tag, value| Entry {
                tag,
                kind: 2,
                count: <[u8]>::len(value) as u32,
                value,
            };
            let notes = vec![7; 70_000];
            let mut tiff = match order {
                Order::Little => b"II*\0\0\0\0\0".to_vec(),
                Order::Big => b"MM\0*\0\0\0\0".to_vec(),
            };
            let camera = vec![entry(0x927c, &notes[..]), entry(0x9003, b"2024:05:06\0")];
            let camera = order.long(write_directory(&mut tiff, order, camera));
            let main = vec![
                entry(0x0110, b"A camera\0"),
                Entry {
                    tag: EXIF_DIRECTORY,
                    kind: LONG,
                    count: 1,
                    value: &camera,
                },
            ];
            let main = order.long(write_directory(&mut tiff, order, main));
            tiff[4..8].copy_from_slice(&main);

            let small = rewritten(&tiff, 65_000).unwrap();
            assert!(small.len() < 200);
            let main = entries(&small, order, order.u32(&small, 4).unwrap() as usize);
            assert_eq!(main.len(), 2);
            assert_eq!(main[0].value, b"A camera\0");
            let camera = order.u32(main[1].value, 0).unwrap() as usize;
            let camera = entries(&small, order, camera);
            assert_eq!(camera.len(), 1);
            assert_eq!(camera[0].value, b"2024:05:06\0");

            let whole = rewritten(&tiff, usize::MAX).unwrap();
            assert!(whole.len() > 70_000);
        }
        assert_eq!(rewritten(b"garbage", 65_000), None);
        assert_eq!(rewritten(b"II*\0\xff\xff\xff\xff", 65_000), None);
    }

    /// An iPhone photo's data, with these two entries in the camera's private notes.
    fn with_apple_notes(first: Option<(i32, i32)>, second: Option<(i32, i32)>) -> Vec<u8> {
        let directory = |entries: &[(u16, u16, u32, u32)]| {
            let mut out = (entries.len() as u16).to_be_bytes().to_vec();
            for (tag, kind, count, value) in entries {
                out.extend([tag.to_be_bytes(), kind.to_be_bytes()].concat());
                out.extend([count.to_be_bytes(), value.to_be_bytes()].concat());
            }
            out.extend([0; 4]);
            out
        };
        let said: Vec<_> = [(33, first), (48, second)]
            .into_iter()
            .filter_map(|(tag, value)| Some((tag, value?)))
            .collect();
        // The notes: their start, the directory, and the values right after it.
        let values = 14 + 2 + 12 * said.len() + 4;
        let entries: Vec<_> = said
            .iter()
            .enumerate()
            .map(|(n, (tag, _))| (*tag, 10, 1, (values + n * 8) as u32))
            .collect();
        let mut notes = b"Apple iOS\0\0\x01MM".to_vec();
        notes.extend(directory(&entries));
        for (_, (n, d)) in said {
            notes.extend([n.to_be_bytes(), d.to_be_bytes()].concat());
        }
        let mut tiff = b"MM\0*\0\0\0\x08".to_vec();
        tiff.extend(directory(&[(EXIF_DIRECTORY, 4, 1, 26)]));
        tiff.extend(directory(&[(0x927c, 7, notes.len() as u32, 44)]));
        tiff.extend(notes);
        tiff
    }

    #[test]
    fn an_iphones_notes_say_how_bright_its_photo_gets() {
        let headroom = |first, second| apple_headroom(&with_apple_notes(first, second));
        // Each of the four cases, as Apple explains them.
        for (first, second, stops) in [
            ((1, 2), (1, 200), 1.7),
            ((1, 2), (1, 1), 1.5),
            ((3, 2), (1, 100), 2.3),
            ((3, 2), (1, 1), 2.0),
        ] {
            let found = headroom(Some(first), Some(second)).unwrap();
            assert!((found.log2() - stops).abs() < 1e-9, "{first:?} {second:?}");
        }
        assert!(headroom(Some((1, 1)), None).is_some());
        assert_eq!(headroom(None, None), None);
        assert_eq!(
            headroom(Some((1, 0)), None),
            None,
            "a fraction over nothing"
        );
        assert_eq!(apple_headroom(&with_orientation(6, false)), None);
        assert_eq!(apple_headroom(b"garbage"), None);
    }
}
