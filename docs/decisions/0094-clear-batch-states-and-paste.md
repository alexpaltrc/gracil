# 0094 — Clear batch states and paste from File Explorer

**Status:** Implemented.
The look and the movement are now those of [0096](0096-the-picture-gets-lighter.md) (2026-12-24); how a list ended is said in words.

An empty list with unfinished work gives **Resume** the accent. Both pickers remain available,
and an icon dismisses only the list of unfinished files. With an active or completed list,
unfinished work has a quieter place below the ring.
After **New batch**, its Undo stays available until its timer ends or the next batch accepts
its first files. Undo can't mix the previous results into the new batch.

Folder searches keep the pickers available. An empty search shows its result on the start card,
in the mini-window when it has no file to show, or briefly below the ring during a batch. Two
icon buttons add files or folders during work and in the open results. **Ctrl+V** adds files
or folders copied in File Explorer, with the same saving rule and folder search as a drop.
Gracil reads only the file list and only in response to Paste.

The ring marks completion with a check, work that needs attention with an exclamation mark,
interruption with a stop square, and unchanged size with an equals sign. An interrupted batch
still reports its saved results. The window title and taskbar also distinguish interruption
and unchanged sizes. While a file is being prepared, the status says so until compression begins.

Updates [0039](0039-a-clear-done.md), [0042](0042-carrying-on-after-closing.md),
[0055](0055-natural-first-use.md), [0076](0076-the-ring-stays.md),
[0090](0090-empty-folder-feedback.md), [0091](0091-compact-drawer-and-mixed-results.md) and
[0093](0093-direct-file-actions.md).
