# 0092 — Keep keyboard focus visible in the file list

**Status:** Implemented.
The list scrolls the same way, on GPUI's own focus, since [0095](0095-gpui.md) (2026-12-24).

Tab and Shift+Tab scroll the list when the next control falls outside its visible area. The
list still builds just the visible rows and a small buffer. When scrolling changes which
rows are built, the ring stays with the same file and action. A control also stops accepting
keyboard activation when a pointer scroll takes it out of view. Reusing a row for another
file clears the old focus, including when the user removes the focused file.

Updates [0059](0059-keyboard-reaches-everything.md).
