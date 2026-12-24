# 0085 — Save copies by default

**Status:** Implemented. Updated by [ADR 0087](0087-tray-and-result-location.md) for the
mini-window and the location of saved results, and by [ADR 0088](0088-window-and-batch-review.md)
for the timing of the saving choice and the results list.
Text size is followed live since [0095](0095-gpui.md) (2026-12-24).

New installations save lighter copies next to the originals. Existing settings retain their
choice. If an older settings file has no valid save choice, Gracil still asks. Replacement
requires choosing it for a result or enabling automatic replacement in **After each file**.

At completion, the ring keeps its transition and the focus highlights **Show files**. The
summary reports the size of the copies and the space freed by replacements separately.
The file list shows instructions under the affected file. Already-small files have a plain
status. Only visible rows and a few nearby rows are built.

The mini-window has quieter controls and keeps the preference for opening automatically from
File Explorer when the main window is closed or minimized. **Open Gracil** hides the
mini-window before restoring or opening the main one. Both windows follow Windows text size
when Gracil starts.

Updates [0021](0021-mini-window.md), [0025](0025-always-replace-or-copy.md),
[0039](0039-a-clear-done.md), [0055](0055-natural-first-use.md),
[0060](0060-reasons-in-sight.md), [0061](0061-windows-accessibility-settings.md),
[0066](0066-quiet-states-in-words-and-a-lighter-start.md), [0076](0076-the-ring-stays.md)
and [0084](0084-saving-results.md).
