# 0091 — Keep the results visible and make mixed batches clear

**Status:** Implemented. The folder button moved from the footer to each saved row in
[ADR 0093](0093-direct-file-actions.md).
The completion marks are extended by [0094](0094-clear-batch-states-and-paste.md).
The look and the movement are now those of [0096](0096-the-picture-gets-lighter.md) (2026-12-24); what people can do stays.

In a short main window, tighten the vertical spacing first. The selected result's folder button
moves into the footer and shows the full saved path on hover instead of adding a line above the
rows. The drawer stops handling input as soon as it starts closing, while the closing animation
continues. The row's remove icon says **Remove from list** on hover so its scope is clear.
Full path tips wait briefly before appearing so they don't cover the list as it opens.
Selecting a row dismisses its tip and leaves the original path available over the
focused name. The list's folder action provides the saved path, so the small focus
does not repeat the saved name.

A batch with saved files and files needing attention has a neutral ring and a review heading.
It still reports copies and space freed. A green check requires a saved result with nothing to
review or resume from that batch.

Updates [0039](0039-a-clear-done.md), [0076](0076-the-ring-stays.md) and
[0088](0088-window-and-batch-review.md).
