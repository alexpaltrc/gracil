//! The little Gracil reads of a TIFF itself: how many pages it holds. The `image` crate reads only
//! the first, so a scanned document would lose the rest.

/// More pages than this are not counted: the answer no longer changes.
const ENOUGH: usize = 2;
/// Directories followed at most, so a file whose directories point at each other ends too.
const MOST_DIRECTORIES: usize = 64;

/// What a directory holds, in the newer tag and in the older one it replaced.
const NEW_SUBFILE_TYPE: u16 = 254;
const SUBFILE_TYPE: u16 = 255;
/// Bits of the newer tag: a smaller version of another picture, and its transparency mask.
const REDUCED: u32 = 1;
const MASK: u32 = 4;
/// Value of the older tag for a smaller version.
const OLD_REDUCED: u32 = 2;

/// Whether `data` is a TIFF with more than one page. Thumbnails and masks are not pages.
pub(super) fn has_pages(data: &[u8]) -> bool {
    pages(data) >= ENOUGH
}

fn pages(data: &[u8]) -> usize {
    let little = match data.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return 0,
    };
    let short = |at: usize| -> Option<u16> {
        let bytes = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let long = |at: usize| -> Option<u32> {
        let bytes = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };
    // One entry: tag, type, count and value, in 12 bytes. A 16-bit value sits in the first two of
    // its four bytes, whatever the byte order.
    let value = |entry: usize| match short(entry + 2)? {
        3 => short(entry + 8).map(u32::from),
        _ => long(entry + 8),
    };

    let mut pages = 0;
    let mut next = long(4);
    for _ in 0..MOST_DIRECTORIES {
        let Some(directory) = next.filter(|&at| at != 0).map(|at| at as usize) else {
            break;
        };
        let Some(entries) = short(directory).map(usize::from) else {
            break;
        };
        let is_page =
            (0..entries)
                .map(|n| directory + 2 + n * 12)
                .all(|entry| match short(entry) {
                    Some(NEW_SUBFILE_TYPE) => {
                        value(entry).is_none_or(|v| v & (REDUCED | MASK) == 0)
                    }
                    Some(SUBFILE_TYPE) => value(entry) != Some(OLD_REDUCED),
                    _ => true,
                });
        pages += usize::from(is_page && entries > 0);
        if pages >= ENOUGH {
            break;
        }
        next = long(directory + 2 + entries * 12);
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TIFF of directories with one entry each: its tag, type and value.
    fn tiff(little: bool, directories: &[(u16, u16, u32)]) -> Vec<u8> {
        let short = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let long = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut data = if little { b"II*\0" } else { b"MM\0*" }.to_vec();
        data.extend(long(8));
        for (n, &(tag, kind, value)) in directories.iter().enumerate() {
            data.extend(short(1));
            data.extend(short(tag));
            data.extend(short(kind));
            data.extend(long(1));
            if kind == 3 {
                data.extend(short(value as u16));
                data.extend(short(0));
            } else {
                data.extend(long(value));
            }
            let last = n + 1 == directories.len();
            data.extend(long(if last { 0 } else { 8 + 18 * (n as u32 + 1) }));
        }
        data
    }

    #[test]
    fn pages_are_told_from_thumbnails_and_masks() {
        const WIDTH: (u16, u16, u32) = (256, 4, 100);
        for little in [true, false] {
            let has = |directories: &[_]| has_pages(&tiff(little, directories));
            assert!(!has(&[WIDTH]));
            assert!(has(&[WIDTH, WIDTH]));
            assert!(has(&[(254, 4, 2), (254, 4, 2)]), "pages that say so");
            assert!(!has(&[WIDTH, (254, 4, 1)]), "a thumbnail");
            assert!(!has(&[(254, 4, 1), WIDTH]), "a thumbnail first");
            assert!(!has(&[WIDTH, (254, 4, 4)]), "a mask");
            assert!(!has(&[WIDTH, (255, 3, 2)]), "a thumbnail, the older way");
            assert!(has(&[WIDTH, (254, 4, 1), WIDTH]));
        }
    }

    #[test]
    fn a_broken_file_ends() {
        let mut looped = tiff(true, &[(254, 4, 1)]);
        let end = looped.len() - 4;
        looped[end..].copy_from_slice(&8u32.to_le_bytes());
        assert!(!has_pages(&looped));
        assert!(!has_pages(b"II*\0\xff\xff\xff\xff"));
        assert!(!has_pages(b"II*\0"));
        let cut = tiff(false, &[(256, 4, 100), (256, 4, 100)]);
        assert!(!has_pages(&cut[..20]));
    }
}
