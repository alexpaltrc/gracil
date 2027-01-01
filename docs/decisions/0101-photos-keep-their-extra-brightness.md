# 0101 — Photos keep their extra brightness

**Status:** Accepted, built (2026-12-31). Decided by the product owner. Changes items 1, 10 and 11
of [0034](0034-image-standard.md) and the last paragraph of [0097](0097-photos-with-movement.md).

## Why

Recent phones store with each photo a second, smaller picture, the gain map, which says how much
brighter each part gets on an HDR screen. Gracil left it out, so on such a screen the sun, lamps and
reflections of a compressed photo no longer shone, and nothing said so.

## What was decided

1. **A JPEG keeps its gain map, byte for byte.** What follows the picture is kept when it holds a
   gain map, as it is when it holds a video. On the photos tried the map was about 2% of the file:
   making it smaller would gain nothing worth a loss.
2. **Every way a JPEG says where the map is stays true.** The ISO 21496-1 segment and the XMP are
   carried over, and the Multi-Picture Format list is rewritten with the new places. A list that makes
   no sense is left out; the map still follows the picture.
3. **A HEIC or an AVIF gives its map to the JPEG it becomes**, as Ultra HDR and ISO 21496-1 say, both,
   so that every reader finds it. The map is stored at jpegli's distance 1.0, in gray when it has one
   value for every color.
4. **An iPhone's own kind of map is turned into the common one.** Its values follow a curve only
   Apple describes, and how bright it gets is in the map's XMP or in the camera's private notes. Gracil
   works out the brightness of each value and writes it on the even scale every reader knows.
5. **The picture is judged by itself**, as in ADR 0097: the 80% of item 3 of 0034 is asked of the
   picture without its map in a JPEG, and of the whole file always.
6. **A map that can't be followed never stops a photo.** One that is mirrored, cut, of another shape
   than its picture, or that asks for a newer reader is left out, as before, and the log says why.
   With transparency the result is a PNG, which has no gain map.
7. **True HDR (PQ or HLG) is still left as it is**: it has no ordinary picture to compress.

## How it was checked

Photos from an iPhone, Google's Ultra HDR samples and libavif's own test pictures: in each result the
list names two whole pictures, the description gives the map's true length, and the map lies on its
picture, the same way up.
