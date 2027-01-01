//! The description a picture carries as XMP: captions, keywords, stars and people.
//!
//! It is carried over as it is (ADR 0034, item 10), except for the orientation it may repeat: once
//! Gracil has turned the picture upright itself, that says "upright" too.

const ORIENTATION: &[u8] = b"tiff:Orientation";

/// Whether the packet describes an HDR gain map, which only a result with one may say (ADR 0101).
pub fn is_gain_map(xmp: &[u8]) -> bool {
    xmp.windows(6).any(|bytes| bytes == b"hdrgm:")
}

/// Records "upright" (1) wherever the packet says the orientation: `tiff:Orientation="6"` or
/// `<tiff:Orientation>6<`.
pub fn set_upright(xmp: &mut [u8]) {
    let mut at = 0;
    while let Some(found) = xmp[at..]
        .windows(ORIENTATION.len())
        .position(|bytes| bytes == ORIENTATION)
    {
        at += found + ORIENTATION.len();
        let value = xmp[at..]
            .iter()
            .position(|byte| !matches!(byte, b'=' | b'"' | b'\'' | b'>' | b' ' | b'\n' | b'\r'));
        if let Some(value) = value
            && value > 0
            && matches!(xmp[at + value], b'1'..=b'8')
        {
            xmp[at + value] = b'1';
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_the_orientation_upright_however_it_is_written() {
        for (before, after) in [
            (
                r#"<a tiff:Orientation="6"/>"#,
                r#"<a tiff:Orientation="1"/>"#,
            ),
            (
                r"<a tiff:Orientation = '8'/>",
                r"<a tiff:Orientation = '1'/>",
            ),
            (
                "<tiff:Orientation>3</tiff:Orientation>",
                "<tiff:Orientation>1</tiff:Orientation>",
            ),
            ("<tiff:OrientationNote>6", "<tiff:OrientationNote>6"),
            ("6 tiff:Orientation", "6 tiff:Orientation"),
        ] {
            let mut xmp = before.as_bytes().to_vec();
            set_upright(&mut xmp);
            assert_eq!(xmp, after.as_bytes());
        }
    }

    #[test]
    fn knows_a_gain_map() {
        assert!(is_gain_map(b"<a hdrgm:Version='1.0'/>"));
        assert!(!is_gain_map(b"<a/>"));
    }
}
