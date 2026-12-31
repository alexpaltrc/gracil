# 0074 — Gracil's own ways

**Status:** Accepted, built (2026-11-15). Decided by the product owner. The first two points of
item 1 changed by [ADR 0081](0081-the-owners-gracil-installed.md): the owner's Gracil is
installed, and Gracil Dev is installed beside it ([ADR 0082](0082-gracil-dev-installed.md)).
Distribution or uninstall updated by [ADR 0086](0086-installer-only.md). Item 2
replaced by [ADR 0100](0100-everything-in-the-repository.md): all of it lives in the repository.

**Context.** Some of the ways Gracil is made and shipped were decided early and on purpose, and
they hold even where other projects of the same owner do things differently.

**Decision.**

1. **Gracil keeps these, on purpose:**
   - **A portable zip only**, with no MSIX and no installer ([ADR 0050](0050-portable-and-open-source.md)).
   - **No separate Dev copy.** The owner uses the newest Gracil every day, in `Documents\Gracil`
     ([ADR 0071](0071-daily-gracil-outside-the-project.md), [ADR 0073](0073-always-up-to-date.md)).
   - **Data beside `gracil.exe`**, in its `data` folder, so Gracil goes wherever its folder goes
     ([ADR 0054](0054-wholly-portable.md)), not in `%LOCALAPPDATA%`.
   - **GPL 3.0 or later**, and **public on GitHub** from its first release.
   - **Documentation in English.**
2. **Material that isn't code** (screenshots, brand material, backups) lives outside the
   repository.
3. **Commits never carry a personal email.** They use GitHub's private address, and the earlier
   history was rewritten to it before the repository went public.

**Consequences.** A change that touches one of these points is raised with the owner first.
