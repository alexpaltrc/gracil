# 0087 — Temporary tray panel and clearer result location

**Status:** Implemented. Updated by [ADR 0088](0088-window-and-batch-review.md) for the folder icon.

The tray mini-window is for a quick look. Switching to another window hides it and the work
carries on. A warning remains available in the tray after focus loss. The existing manual
ways to open and close the panel still work. Automatic previews close after eight seconds
unless they receive focus or the user is dragging files onto them. New installations leave
automatic opening from File Explorer off. Existing installations keep their preference.

When saving copies, the empty main window says where they will go. Selecting a saved result
under **Show files** shows the result's path and offers **Show in folder**. File Explorer
selects the exact output, whether Gracil made a copy or replaced the original.

Updates [0021](0021-mini-window.md), [0066](0066-quiet-states-in-words-and-a-lighter-start.md),
and [0085](0085-copies-first.md).
