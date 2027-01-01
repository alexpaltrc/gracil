# 0097 — Photos with movement keep their video

**Status:** Accepted, built (2026-12-30). Adds to items 1, 10 and 11 of
[0034](0034-image-standard.md). *Changed 2026-12-31 by
[ADR 0101](0101-photos-keep-their-extra-brightness.md):* a gain map on its own is kept too (last
paragraph).

## Why

Many phones record a few seconds of video with a photo (Motion Photo, Moving photo) and keep it in
the photo's own file. Gracil wrote a new JPEG from the picture alone, so the video was lost without
a word, and with **Replace** so was the only copy of it.

## What was decided

1. **A JPEG keeps its video, byte for byte.** Everything after the picture's end is put after the
   compressed picture as it was. Phones say where the video is by counting from the end of the
   file, so it is still found.
2. **Its XMP stays whole**, also when it describes an HDR gain map: that map is among what follows
   the picture, so what the description says is still true.
3. **The picture is judged by itself, and the file too.** The 80% of item 3 is asked of the picture
   without its video, so a heavy video never makes the picture lose more; and then of the whole
   file. When the video weighs so much that the file would hardly shrink, it is left as it is.
4. **A HEIC with its video inside is left as it is**, with the same words as the other kinds that
   aren't accepted: the JPEG that Gracil would make of it couldn't hold the video the way it does.
   An iPhone's Live Photo is not this: its video is a file of its own, which Gracil doesn't touch.

What follows the picture is only kept when it holds a video. Anything else there (a gain map or a
small preview on its own) is still left out, as item 11 says. *Since
[ADR 0101](0101-photos-keep-their-extra-brightness.md) a gain map is kept; a small preview is not.*
