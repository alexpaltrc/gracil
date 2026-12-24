# 0096 — The picture gets lighter

**Status:** Accepted, built (2026-12-24). The product owner asked for the interface and its
movement to be made again, free of what had been decided. Replaces the look and the movement of
[0014](0014-progress-dial.md), [0038](0038-a-ring-without-its-track.md),
[0039](0039-a-clear-done.md), [0056](0056-the-list-unfolds.md) and
[0076](0076-the-ring-stays.md), and picking a file from
[0036](0036-sizes-and-the-way-back.md). Changes the layout of
[0055](0055-natural-first-use.md), [0057](0057-always-in-sight.md),
[0088](0088-window-and-batch-review.md), [0091](0091-compact-drawer-and-mixed-results.md),
[0093](0093-direct-file-actions.md) and [0094](0094-clear-batch-states-and-paste.md); what they let
people do stays.

## Why

The window showed ten things while it worked. Files were only names. Opening the list swapped one
ring for another, every change rose and faded in alike, and the end said how much the copies
weighed but not how much they had shrunk.

Three directions were built in GPUI and compared by reviewers who knew nothing of them: a ring, a
list without one, and the picture of the file. The ring won for its structure (one object, one
number, one axis), not for being a circle: a circle crops photos and looks like an avatar. The
picture told best what happens to a file. What was built is the picture with the ring's restraint.

## What was decided

1. **The picture of the file is the interface.** It stands in the middle, and its own rounded
   outline is the progress of the whole list. The picture shrinks inside that outline as it is
   compressed; a file on its own ends at the size its new weight gives it.
2. **Files travel one way: in, lighter, out.** The ones that wait lie on the left, the ones done
   on the right. A picture is always the same object going from place to place; none goes away
   while another like it appears. The middle is never empty while there is work.
3. **One column of words, one big number.** While it works: the percentage, **3 of 8**, the name
   of the file. When done: how much smaller, **8 files saved**, the size before and after.
4. **The count is the door to the list.** Pressing **3 of 8** sends the picture to the corner, the
   words go beside it and the list rises to them; pressing it again undoes the same movement, from
   wherever it is. There is no separate button for the list.
5. **The end is seen before it is told apart.** The outline closes in green, and only then the
   files done come out from behind to stand with the last one. A green check stands before the
   count of files saved. When something needs attention, a
   line with a warning says how many, and the main button is **Review files**.
6. **The foot is quiet.** Pause is always there. Adding files, adding folders and stopping appear
   with the pointer over the window or as soon as the keyboard is used. The choice for **New
   files** is always there and opens in place.
7. **Everything that moves has weight and can turn back.** Springs move, fades never do; what stays
   the same doesn't blink. With **Animation effects** off everything arrives at once.
8. **The mini-window is the same thing, small.**
9. **Taken out:** the marble that rolled around the ring, the cards, the line above the ring that
   named what it stood for, picking a file to see it large (its row already says and does
   everything), and the signs in the middle of the ring.
10. **An answer is for the file it was given to.** The second press of a double click doesn't choose
    for the file that comes next, nor take it off the list.
