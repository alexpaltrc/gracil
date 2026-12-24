# 0093 — Make file actions direct throughout the main window

**Status:** Implemented.
Add and recovery controls are extended by [0094](0094-clear-batch-states-and-paste.md).
The look and the movement are now those of [0096](0096-the-picture-gets-lighter.md) (2026-12-24); what people can do stays.

The start card shows the current saving behavior and offers a quiet folder picker beside
the file picker. Both use the saving choice captured when the picker opened. A drag over an
existing batch keeps its focus in place and puts the release instruction below it.

A saved row has its own folder button with the full saved path on hover. The button uses
the same file-specific keyboard focus as the other row controls. In a short window this
leaves the selected row's path on its name and folder control.

The count of results to save opens the next choice even while the list is open. A result
shows the available saving actions and keeps its inline explanation if it needs one.
An unchanged result describes what happened to its size. New batch offers a plainly
labeled Undo for the previous list.

Updates [0055](0055-natural-first-use.md), [0076](0076-the-ring-stays.md),
[0084](0084-saving-results.md), [0088](0088-window-and-batch-review.md) and
[0091](0091-compact-drawer-and-mixed-results.md).
