//! The extra brightness of a phone's photo: its HDR gain map (ADR 0101).
//!
//! Such a photo is an ordinary picture with a second, smaller one that says how much brighter each
//! part gets on an HDR screen. A JPEG keeps it after the picture ([`super::jpeg`] leaves it as it
//! is); a HEIC or an AVIF keeps it as another item, which is written here the way a JPEG holds it,
//! described twice so every reader finds it: as ISO 21496-1 says, and as Ultra HDR's XMP does.

use std::fmt::Write as _;

/// What marks ISO 21496-1 data in a JPEG, in both pictures.
pub const ISO: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";
/// What the main picture says: the versions of the standard needed to read it.
pub const ISO_VERSIONS: &[u8] = &[0; 4];
/// The curve Apple stores its maps with, as Chrome reads them.
const APPLE_CURVE: f64 = 1.961;

/// How a map's values turn into brightness, one for each color.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Channel {
    min: f64,
    max: f64,
    gamma: f64,
    base_offset: f64,
    alternate_offset: f64,
}

/// What ISO 21496-1 says of a gain map whose main picture is the ordinary one.
#[derive(Debug, Clone, PartialEq)]
pub struct Meaning {
    /// As the standard writes it.
    iso: Vec<u8>,
    /// How much brighter than white the screen must be, in stops, for the map to show in full.
    headroom: f64,
    channels: Vec<Channel>,
}

impl Meaning {
    /// Reads `iso`, or `None` when it asks for a newer reader, makes no sense, or its main picture
    /// is the HDR one.
    pub fn read(iso: &[u8]) -> Option<Self> {
        let u32_at = |at: usize| Some(u32::from_be_bytes(iso.get(at..at + 4)?.try_into().ok()?));
        let unsigned = |at: usize| {
            let (n, d) = (u32_at(at)?, u32_at(at + 4)?);
            (d != 0).then(|| f64::from(n) / f64::from(d))
        };
        let signed = |at: usize| {
            let (n, d) = (u32_at(at)?.cast_signed(), u32_at(at + 4)?);
            (d != 0).then(|| f64::from(n) / f64::from(d))
        };
        if iso.get(..2)? != [0, 0] {
            return None;
        }
        let count = if iso.get(4)? & 0x80 == 0 { 1 } else { 3 };
        let (base, headroom) = (unsigned(5)?, unsigned(13)?);
        let channels = (0..count)
            .map(|n| {
                let at = 21 + n * 40;
                let channel = Channel {
                    min: signed(at)?,
                    max: signed(at + 8)?,
                    gamma: unsigned(at + 16)?,
                    base_offset: signed(at + 24)?,
                    alternate_offset: signed(at + 32)?,
                };
                (channel.gamma > 0.0 && channel.max >= channel.min).then_some(channel)
            })
            .collect::<Option<Vec<_>>>()?;
        (base == 0.0 && headroom > 0.0).then(|| Self {
            iso: iso[..21 + count * 40].to_vec(),
            headroom,
            channels,
        })
    }

    /// A map whose values go evenly from no change to `headroom` stops brighter.
    fn even(headroom: f64) -> Option<Self> {
        const PARTS: u32 = 1_000_000;
        let stops = (headroom * f64::from(PARTS)).round() as u32;
        let mut iso = vec![0, 0, 0, 0, 0x40];
        for (n, d) in [
            (0, 1),
            (stops, PARTS),
            (0, 1),
            (stops, PARTS),
            (1, 1),
            (0, 1),
            (0, 1),
        ] {
            iso.extend_from_slice(&n.to_be_bytes());
            iso.extend_from_slice(&u32::to_be_bytes(d));
        }
        Self::read(&iso)
    }

    /// The ISO 21496-1 segment of the map's own picture.
    pub fn iso_segment(&self) -> Vec<u8> {
        [ISO, &self.iso].concat()
    }

    /// The XMP packet of the map's own picture, as Ultra HDR writes it.
    pub fn xmp(&self) -> Vec<u8> {
        let mut attributes = String::new();
        let mut elements = String::new();
        let mut say = |name: &str, value: fn(&Channel) -> f64| {
            let values: Vec<f64> = self.channels.iter().map(value).collect();
            if values.iter().all(|value| *value == values[0]) {
                let _ = write!(attributes, " hdrgm:{name}=\"{}\"", values[0]);
            } else {
                let _ = write!(elements, "<hdrgm:{name}><rdf:Seq>");
                for value in values {
                    let _ = write!(elements, "<rdf:li>{value}</rdf:li>");
                }
                let _ = write!(elements, "</rdf:Seq></hdrgm:{name}>");
            }
        };
        say("GainMapMin", |c| c.min);
        say("GainMapMax", |c| c.max);
        say("Gamma", |c| c.gamma);
        say("OffsetSDR", |c| c.base_offset);
        say("OffsetHDR", |c| c.alternate_offset);
        packet(&format!(
            "<rdf:Description rdf:about=\"\" {HDRGM} hdrgm:Version=\"1.0\"{attributes} \
             hdrgm:HDRCapacityMin=\"0\" hdrgm:HDRCapacityMax=\"{}\" \
             hdrgm:BaseRenditionIsHDR=\"False\">{elements}</rdf:Description>",
            self.headroom
        ))
    }
}

const HDRGM: &str = "xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\"";
const RDF_END: &[u8] = b"</rdf:RDF>";

fn packet(description: &str) -> Vec<u8> {
    format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF \
         xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">{description}</rdf:RDF>\
         </x:xmpmeta>"
    )
    .into_bytes()
}

/// The main picture's XMP packet once a map of `length` bytes follows it: what `own` says and
/// where the map is, in at most `room` bytes. When both can't go together `own` stays as it is:
/// the map is still found by the other two ways a JPEG says where it is.
pub fn main_xmp(own: Option<&[u8]>, length: usize, room: usize) -> Vec<u8> {
    let description = format!(
        "<rdf:Description rdf:about=\"\" {HDRGM} \
         xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" \
         xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" hdrgm:Version=\"1.0\">\
         <Container:Directory><rdf:Seq>\
         <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"Primary\" \
         Item:Mime=\"image/jpeg\"/></rdf:li>\
         <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"GainMap\" \
         Item:Mime=\"image/jpeg\" Item:Length=\"{length}\"/></rdf:li>\
         </rdf:Seq></Container:Directory></rdf:Description>"
    );
    let Some(own) = own.filter(|own| own.len() <= room) else {
        return packet(&description);
    };
    let end = own
        .windows(RDF_END.len())
        .rposition(|bytes| bytes == RDF_END);
    match end {
        Some(end) if own.len() + description.len() <= room => {
            [&own[..end], description.as_bytes(), &own[end..]].concat()
        }
        _ => own.to_vec(),
    }
}

/// How much brighter than white an iPhone's photo gets, which its map's own XMP says since iOS 17
/// or so; before, only the camera's private notes do ([`super::exif::apple_headroom`]).
pub fn apple_headroom(xmp: &[u8]) -> Option<f64> {
    const NAME: &[u8] = b"HDRGainMapHeadroom";
    let at = xmp.windows(NAME.len()).position(|bytes| bytes == NAME)? + NAME.len();
    let value: String = xmp[at..]
        .iter()
        .skip_while(|byte| matches!(byte, b'=' | b'"' | b'\'' | b'>' | b' ' | b'\n' | b'\r'))
        .take_while(|byte| byte.is_ascii_digit() || **byte == b'.')
        .map(|byte| char::from(*byte))
        .collect();
    value.parse().ok()
}

/// Turns the values of an iPhone's map, in `pixels`, into those of one that goes evenly from no
/// change to `headroom` times brighter, which every reader knows. `None` when it changes nothing.
pub fn from_apple(pixels: &mut [u8], headroom: f64) -> Option<Meaning> {
    if !(headroom > 1.001 && headroom < 1000.0) {
        return None;
    }
    let stops = headroom.log2();
    let table: [u8; 256] = std::array::from_fn(|value| {
        let brighter = (headroom - 1.0) * (value as f64 / 255.0).powf(APPLE_CURVE);
        ((1.0 + brighter).log2() / stops * 255.0).round() as u8
    });
    for value in pixels {
        *value = table[usize::from(*value)];
    }
    Meaning::even(stops)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> &str {
        std::str::from_utf8(bytes).unwrap()
    }

    #[test]
    fn an_iphones_map_shows_the_same_brightness_told_the_common_way() {
        let headroom = 4.5;
        let mut pixels: Vec<u8> = (0..=255).collect();
        let meaning = from_apple(&mut pixels, headroom).unwrap();
        assert_eq!((pixels[0], pixels[255]), (0, 255));
        for (value, stored) in pixels.iter().enumerate() {
            let apple = 1.0 + (headroom - 1.0) * (value as f64 / 255.0).powf(APPLE_CURVE);
            let common = (f64::from(*stored) / 255.0 * meaning.headroom).exp2();
            assert!((common / apple - 1.0).abs() < 0.005, "{value}");
        }
        assert_eq!(from_apple(&mut [1], 1.0), None);
        assert_eq!(from_apple(&mut [1], f64::NAN), None);
    }

    #[test]
    fn reads_the_brightness_an_iphone_writes() {
        let xmp = b"<HDRGainMap:HDRGainMapHeadroom>4.532783</HDRGainMap:HDRGainMapHeadroom>";
        assert_eq!(apple_headroom(xmp), Some(4.532783));
        assert_eq!(apple_headroom(b"<a HDRGainMapHeadroom=\"2\"/>"), Some(2.0));
        assert_eq!(apple_headroom(b"<HDRGainMap:HDRGainMapVersion>65536"), None);
    }

    #[test]
    fn reads_what_the_standard_says_and_refuses_what_it_cannot_follow() {
        let meaning = Meaning::even(2.0).unwrap();
        assert_eq!(Meaning::read(&meaning.iso), Some(meaning.clone()));
        // Bytes a newer writer adds after what is known are left out.
        let longer = [&meaning.iso[..], b"more"].concat();
        assert_eq!(Meaning::read(&longer), Some(meaning.clone()));

        let changed = |at: usize, value: u8| {
            let mut iso = meaning.iso.clone();
            iso[at] = value;
            Meaning::read(&iso)
        };
        assert_eq!(changed(1, 1), None, "needs a newer reader");
        assert_eq!(changed(8, 1), None, "the main picture is not the plain one");
        assert_eq!(changed(12, 0), None, "a fraction over nothing");
        assert_eq!(changed(4, 0x80), None, "three colors, and only one told");
        assert_eq!(Meaning::read(&meaning.iso[..60]), None);
        assert_eq!(Meaning::read(b""), None);
    }

    #[test]
    fn tells_each_color_apart_only_when_they_differ() {
        let mut meaning = Meaning::even(2.0).unwrap();
        assert!(text(&meaning.xmp()).contains(" hdrgm:GainMapMax=\"2\""));
        meaning.channels = vec![meaning.channels[0]; 3];
        meaning.channels[1].max = 1.5;
        let xmp = meaning.xmp();
        assert!(text(&xmp).contains(
            "<hdrgm:GainMapMax><rdf:Seq><rdf:li>2</rdf:li><rdf:li>1.5</rdf:li><rdf:li>2</rdf:li>"
        ));
        assert!(text(&xmp).contains(" hdrgm:GainMapMin=\"0\""));
    }

    #[test]
    fn the_photos_own_description_stays_beside_where_the_map_is() {
        let own = packet("<rdf:Description dc:title=\"Beach\"/>");
        let both = main_xmp(Some(&own), 1234, 60_000);
        assert!(text(&both).contains("dc:title=\"Beach\""));
        assert!(text(&both).contains("Item:Length=\"1234\""));
        assert!(text(&both).ends_with("</rdf:RDF></x:xmpmeta>"));
        // No room for both, or nowhere to put it: the photo's own stays.
        assert_eq!(main_xmp(Some(&own), 1234, own.len() + 10), own);
        assert_eq!(main_xmp(Some(b"<x/>"), 1234, 60_000), b"<x/>");
        assert!(text(&main_xmp(None, 1234, 60_000)).contains("1234"));
    }
}
