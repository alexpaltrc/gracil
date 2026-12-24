# 0088 — Remember the window and make batches easier to review

**Status:** Implemented. Updated by [ADR 0089](0089-review-and-retry.md) for review and retry and
[ADR 0091](0091-compact-drawer-and-mixed-results.md) for short windows and drawer input, and
[ADR 0093](0093-direct-file-actions.md) for direct result actions and drop feedback.
The look and the movement are now those of [0096](0096-the-picture-gets-lighter.md) (2026-12-24); what people can do stays.

Gracil remembers the last normal position of the main window. It restores within an available
monitor's work area and centers the window on first launch.

The saving choice is captured at intake, before scanning or processing. Each added file retains
that choice, including Ask, through Stop and Resume. Older unfinished entries without a saving
choice ask. Adding a duplicate while it still waits or runs keeps its original choice.

Show files remains the main action at completion. It opens the appropriate group, with problems
first when present, and shows its instructions inline. Saved and unchanged files have their
own groups. Row virtualization applies to every group. New batch returns to the drop screen and
offers Undo for the old list. Dragging more files onto the completed view still adds them.

The drawer and the surrounding space grow and shrink with the same progress and settle without
removing an extra gap at the end. The collapse and open-folder actions use labeled tooltips
on icons. Key saving choices and next steps keep their text.

Updates [0025](0025-always-replace-or-copy.md), [0039](0039-a-clear-done.md),
[0056](0056-the-list-unfolds.md), [0076](0076-the-ring-stays.md), [0084](0084-saving-results.md),
[0085](0085-copies-first.md), and [0087](0087-tray-and-result-location.md).
