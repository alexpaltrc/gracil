# 0100 — Everything Gracil needs lives in the repository

**Status:** Accepted, built (2026-12-30). Decided by the product owner. Replaces item 2 of
[ADR 0074](0074-gracils-own-ways.md), which kept material that isn't code outside the repository.

## Why

The drawings of the icon and the way the README's pictures were made were kept elsewhere, beside
tests and drafts. The shapes of the icon were copied by hand into a script, and the pictures could
not be made again from what the repository held.

## What was decided

1. **Everything Gracil uses is in the repository**, and nothing it needs is anywhere else.
2. **`design/` holds the originals of its identity.** What the program, the installer or the README
   reads stays where they look for it, and is made again with a command from its original.
   `design/README.md` says what each piece is, where it is used and how it is made.
3. **A file that isn't code comes in for one of three reasons**: the app, its installer, the README or
   a current document uses it; it is published; or it is the original or the recipe of one of those.
   Drafts, tests, options not chosen and replaced versions stay out, and a new version of a piece takes
   the place and the name of the old one.
4. **Never in the repository**: keys, certificates, personal data, and what a build makes. Installers
   are on GitHub's releases.
5. **`scripts/icons.ps1` reads the drawings** in `design/icon` instead of a copy of their shapes, and
   **`scripts/readme-images.ps1`** makes the README's pictures of the window.
