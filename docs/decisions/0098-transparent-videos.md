# 0098 — Videos with a transparent background are left as they are

**Status:** Accepted, built (2026-12-30). An exception to "any video FFmpeg can read is accepted"
(spec §45).

## Why

Titles, logos and effects made to go over another video have a transparent background. Gracil's
results are HEVC in an MP4 (ADR 0012), encoded without transparency, so the background came out
solid, and with **Replace** the video was no longer good for what it was made for.

## What was decided

1. **A video with any transparency is left as it is**, and the list says why.
2. **What counts is the picture, not its format.** Screen recorders and editing apps often write
   formats with room for transparency that is never used, and those files are the heaviest of all.
   A video whose format has that room is looked at whole until the first frame with a pixel that is
   clearly not solid. A solid one takes one extra read; every other video takes none.
3. **Transparency kept apart from the picture counts too**: VP8 and VP9 in WebM (the `alpha_mode`
   tag; only `libvpx` reads it) and HEVC with a second layer for the same view.
4. **If the video can't be looked at, it is taken as transparent**: leaving a file alone loses
   nothing.

## Not chosen

Writing HEVC with transparency: `libx265` can, but graphics cards can't, and few programs outside
Apple's show it.
