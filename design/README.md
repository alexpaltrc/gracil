# Gracil's identity

*Grácil* is Spanish for slender, light and graceful. The icon is a marble resting on its support.

Only what is in use today is here. Everything can be drawn again from what the repository holds.

| Piece | Where it is used | How it is made |
|---|---|---|
| `icon/gracil-for-dark.svg` | The marble for dark tiles, with a white support | The original: edit it by hand |
| `icon/gracil-for-light.svg` | The marble for light tiles, with a near-black support | The original: edit it by hand |
| `../crates/gracil-ui/icons/*.ico` | The program, its window and the installer, for Gracil and Gracil Dev | `scripts/icons.ps1`, from the two originals |
| `../docs/images/icon-on-dark.png`, `icon-on-light.png` | The top of the README | `scripts/icons.ps1`, with the icons |
| `../docs/images/gracil.png`, `list.png` | The README's pictures of the window | `scripts/readme-images.ps1`, from the interface itself and landscapes it draws |

The icon next to the clock is drawn by Gracil in one color, from the same shapes written in
`crates/gracil-windows/src/tray/picture.rs`. If the originals change, change it there too.

Drafts, tests and options that were not chosen stay out of the repository
([ADR 0100](../docs/decisions/0100-everything-in-the-repository.md)).
