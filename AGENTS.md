# Gracil — notes for AI assistants

Gracil is a small, free and open-source Windows 11 app that compresses videos and images: drop
them in and it makes them smaller while they look the same. Rust workspace, Windows installer, GPL.

## Project rules

- The product and engineering specification is `docs/specification.md`. Read the relevant
  sections before changing behavior; section 81 lists what must never change silently.
- Architecture: `docs/architecture/overview.md`. Decisions: `docs/decisions/` (add an ADR rather
  than silently reversing one).
- `gracil-core` must never depend on GPUI or any windowing crate.
- `unsafe` is denied workspace-wide; only Windows-integration crates may opt in, with documented
  safety comments.
- Versioning, changelog style and commit rules: `docs/development/versioning.md`.
  The changelog is user-facing, plain language, no technical terms.
- Tests that touch the filesystem use fresh temporary directories only.
- **Everything Gracil needs lives in this repository** (ADR 0100). A picture or other file that
  isn't code comes in only if something uses it today or it is the original or recipe of one that
  does; `design/README.md` lists each one. Drafts, tests and options not chosen stay out, in a
  temporary folder; a new version takes the name of the old one. Never keys or personal data.
- **The documentation always says what is true today** (ADR 0080). Every commit that builds,
  changes or drops something searches `docs/`, `README.md` and `AGENTS.md` for it and updates
  every place that mentions it, including the decision record's **Status** line, its index row,
  and the status of any earlier record it changes. Only decision records keep history; the
  rest describe the present. *Planned*, *proposed*, *later*, *for now* or "(in progress)" only
  for what is truly not built. Nothing that ages by itself (current version, list of releases).
  Before every release, those words are searched for and each one confirmed or fixed.
- `docs/how-gracil-works.md` is the user-facing explanation of how Gracil works. Update it in the
  same commit as any change to behavior a user could notice or ask about. Plain language, no
  jargon; mark decided-but-unbuilt behavior "(in progress)" and remove the mark once it ships.
- When something goes wrong, Gracil shows it quietly in the interface instead of opening a dialog
  (spec §2.3).
- Every interface change is looked at in a development build (`cargo run -p gracil-ui`), which
  runs beside the installed copies of Gracil without touching them (ADR 0075).
- Commits use GitHub's private (noreply) address of their author, never a personal email.

## Layout and commands

| Path | Contents |
|---|---|
| `crates/gracil-core` | The compression engine: pure Rust, also built and tested on Linux |
| `crates/gracil-ui` | The app: windows, tray, mini-window (GPUI, drawn with Direct3D 11) |
| `crates/gracil-windows` | Windows integration; the only crate allowed `unsafe` |
| `scripts/` | `check.ps1` / `check.sh` (checks), `stage-installer.ps1` (bundles the FFmpeg pinned in `ffmpeg.psd1`), `installer.ps1` / `installer.iss` (the release or Gracil Dev installer), `update.ps1` (installs Gracil Dev), `build-jpegli.ps1`, `licenses.ps1`, `icons.ps1` (the icons, from `design/`), `readme-images.ps1` (the README's pictures of the window), `release-notes.ps1` (a release's notes from the changelog), `cloud-setup.sh` (prepares a cloud session) |
| `.github/workflows/` | `check.yml` (checks on Windows and Linux), `release.yml` (a release's Windows installer, from a pushed tag) |
| `docs/` | Specification, architecture, decisions, development guides, user explanations |
| `design/` | The originals of the icon; its `README.md` says what each picture is and how it is made |

- **Check:** `scripts/check.ps1` before every commit; Clippy warnings are errors.
- **Releases** are built by GitHub from a pushed tag and left as a draft; only the owner
  publishes them, and no release is built or kept on this computer (ADR 0079).
  When resuming release work in any coding assistant, inspect the current branch and
  `git status --short --branch`, then follow the pre-tag verification in the versioning guide.
- **The owner's Gracil** is installed in `%LOCALAPPDATA%\Programs\Gracil` and changes only with
  a release: once the owner publishes one, download its installer with
  `scripts/installer.ps1 -Version X.Y.Z` and run it over the installed Gracil (ADR 0081).
- **Gracil Dev** is installed beside it in `%LOCALAPPDATA%\Programs\Gracil Dev`, with its own
  name, icons (an amber "Dev" band), test data and place in Windows (ADR 0082).
  `scripts/update.ps1 -NoPull -NoPause` installs it over the last one and reopens it if it was
  open.
- **Cloud (Linux):** run `scripts/check.sh` instead. It checks formatting, Clippy and the tests
  of `gracil-core`, and Clippy of `gracil-windows`; `gracil-ui` can't be built there. Work on a
  branch, open a pull request and say in it that changes to `gracil-ui` or `gracil-windows` are
  not yet tried on Windows (`docs/development/cloud.md`, ADR 0072). GitHub's CI checks Windows and
  Linux; a change isn't done while it fails.
- **Branches** are merged into `main` only once their checks pass and the owner approves, and
  are never deleted without the owner's approval.
