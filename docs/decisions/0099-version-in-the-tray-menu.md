# 0099 — The version is the last line of the tray menu

**Status:** Accepted, built (2026-12-30).

## Why

Nothing in Gracil said which version was running, so it was hard to know whether an update had
arrived, or what to write when reporting a problem.

## What was decided

1. **The tray menu ends with the name and the version**, such as **Gracil 1.2.1**, after **Exit** and
   a separator. It is gray and does nothing when clicked. It can be read at any time, also while
   files are compressed, and screen readers reach it like the rest of the menu.
2. **It is written as the changelog writes it** (ADR 0027): `1.2` for `1.2.0`. Gracil Dev says its own
   name and the version in development, such as **Gracil Dev 1.2.1-dev**.
3. **It is nowhere else in the app.** Few people need it, and seldom.

## Not chosen

- A corner of the empty window: easiest to find, but one more thing on the first screen.
- The window's title: it is also the name in the taskbar and in Alt+Tab.
- The words shown when pointing at the marble: hard to discover, and they say how the work goes.
