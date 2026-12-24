# 0084 — Make the scope of saving visible

**Status:** Implemented and updated by ADRs 0085, 0088 and [0093](0093-direct-file-actions.md).

*Updated by [ADR 0085](0085-copies-first.md).* Save copy is the initial choice and the mini-window uses one Open Gracil link.

*Updated by [ADR 0088](0088-window-and-batch-review.md).* The default applies to newly added
files. Each queued file keeps its original choice.

A choice can affect one result, the eligible results currently in the list, or files that
finish later. The main card names the original and puts Save copy first. Each batch button
captures the eligible file IDs behind its count. The default stays visible at the foot of the
window, with its three choices available on demand. Existing saved preferences still apply.

The footer separates work remaining from choices pending. The main window gives Stop all a
separate keyboard target. Selecting a row exposes its path. The mini-window can open the main
list at a pending result. The main completion view explains dragging until the first successful
outward drag. Exit explains unsaved results first and keeps continuing as the primary action.

File Explorer options share a tray submenu. When the output extension changes, the format
appears before the save buttons. The collapsed default says when automatic replacement is on.

Opening the main window hides the mini-window first, so it cannot cover the main window.
