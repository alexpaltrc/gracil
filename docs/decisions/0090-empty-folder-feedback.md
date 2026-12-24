# 0090 — Empty folder feedback during a batch

**Status:** Implemented.
The search and its empty state are updated by [0094](0094-clear-batch-states-and-paste.md).

When the latest scan finds nothing, show the same plain message as on the start screen.
If the list already has files, use its existing status line for eight seconds so the ring,
list and actions stay in place. The next intake clears any old feedback. In a scan of several
folders, files found anywhere are enough to proceed quietly.

Extends [0089](0089-review-and-retry.md).
