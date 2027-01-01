# 0103 — Progress on the taskbar button

**Status:** Accepted, built (2026-12-31). Decided by the product owner. Adds to
[0020](0020-tray.md).

## Why

Who minimizes Gracil's window instead of closing it looks at its button in the taskbar, and that
button showed nothing but a name. Windows has shown progress there since Windows 7.

## What was decided

1. **A line grows under the window's icon with the work done**, in the color Windows gives it, through Windows' own `ITaskbarList3`: the same
   share as the line around the picture, of the whole list when there is more than one file.
2. **Paused is yellow** and stays where it was. Nothing in progress shows nothing.
3. **There is no red.** With the window open, a file that went wrong is in its list and the button's
   name says **files to review**; red would need a moment to go away, and there is no good one.
4. **Windows is told only when a whole percentage changes**, and again when it makes the button anew:
   as the window first shows, and when File Explorer restarts.

## Not chosen

`Windows.UI.Shell.Tasks`, the cards with an app's long tasks in the taskbar, is experimental and only
for apps installed as a package, which Gracil isn't ([ADR 0086](0086-installer-only.md)).
