# 0089 — Review and retry the files that need it

**Status:** Implemented. Empty scan feedback extended to existing batches by [0090](0090-empty-folder-feedback.md).

The start screen explicitly accepts folders and reports an empty media scan inline. A finished
batch with problems uses **Review files** as its main action and opens **Needs attention**.
When no files need attention, **Show files** is the main action.

The attention group offers one counted **Retry** action for failed files that can be attempted
at their existing paths. Existing successful and unchanged results remain in the list.
The retry reads the input again, keeps the original saving choice, and uses the normal
compression and replacement checks. Files that moved or changed, or require a different
format, retain their instructions for adding the file again. A result that is already
compressed and needs a saving choice uses the existing save controls.

Updates [0088](0088-window-and-batch-review.md).
