# 0086 — Publish a Windows installer

**Status:** Implemented. Applies to future releases built from this source.

GitHub stages Gracil, the pinned FFmpeg and jpegli, and their licenses, then builds one Inno
Setup installer. A tag creates a draft release for the owner to publish. A manual workflow
run keeps the installer as a build artifact. Previous release assets stay in place.

The installer updates the existing per-user installation and keeps its data. Gracil Dev uses
the same installer script with its own app identity, path and menus.

Remove **Prepare to delete Gracil** from the tray. The Windows uninstaller removes the Start
menu shortcut, Send to, and the next sign-in entry. If the admin-installed Explorer menu
belongs to that executable, uninstall waits for the same elevated command used by the tray
setting to remove it. Windows asks for permission, and uninstall reports a failure to remove
the commands. Settings and data are kept for a reinstall.

Changes the distribution and cleanup decisions in ADRs 0050, 0053, 0054, 0055, 0058, 0070,
0074, 0077, 0079 and 0081. The side-by-side installation in ADR 0082 continues with the shared
installer staging script.
