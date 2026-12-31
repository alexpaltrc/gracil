# Development setup

## Requirements

- Windows 11 x64
- Rust stable (MSVC toolchain), at least the `rust-version` in `Cargo.toml`
- Git
- Visual Studio Build Tools with the C++ workload, CMake and Ninja: only to build jpegli
  (`scripts/build-jpegli.ps1`, ADR 0034), the JPEG encoder Gracil uses for photos
- Optionally NASM (on `PATH`, in `%ProgramFiles%\NASM`, or its portable zip from nasm.us unpacked
  into `%LOCALAPPDATA%\bin\NASM`): with it, the build script builds jpegli's JPEG reader with
  SIMD, which reads JPEGs a little quicker with the same output (ADR 0068). An existing
  `target\jpegli\build` must be deleted for the script to build it again

## Everyday commands

```powershell
.\scripts\check.ps1   # formatting, Clippy (warnings are errors) and tests
cargo test -p gracil-core
```

The tests that run a real FFmpeg (`crates/gracil-core/tests/compress.rs`) use the one on `PATH`
and skip themselves, with a note, when there is none, as on GitHub's machines.

Every commit must pass `scripts/check.ps1`. On Linux, such as in a cloud session,
`scripts/check.sh` runs what can run there ([Developing from the cloud](cloud.md)).

`rust-toolchain.toml` names the toolchain, so `rustup` installs the right one by itself.

`cargo run --release -p gracil-core --example compress -- <file>` compresses one file with the
engine alone, without the interface: proof that the engine stands on its own (ADR 0001).

## Running the app

`cargo run -p gracil-ui` opens a development build. It is a Gracil of its own: it runs beside
the Gracil in daily use and the installed Gracil Dev and never hands them its files
([ADR 0075](../decisions/0075-a-development-build-of-its-own.md),
[ADR 0082](../decisions/0082-gracil-dev-installed.md)); its window and tray say **Gracil Dev**,
with the "Dev" band on its icons. To compress videos, it uses the FFmpeg on `PATH`, which should be the pinned
build ([FFmpeg](ffmpeg.md)); images need `cjpegli.exe`, built once with
`scripts/build-jpegli.ps1`, which the build finds in `target\jpegli`. It never opens a console window, even in development builds, so
what you test is what users see. Logs and crashes go to the `data\logs` folder beside the build,
such as `target\debug\data\logs` (ADR 0050). A build in `target` keeps its own settings there
and never puts itself in File Explorer or in the start with Windows.

The interface follows the Windows display language. To check the other language, set
`GRACIL_LANGUAGE` to `en` or `es` before running (ADR 0011). In the same way, `GRACIL_THEME` set
to `light`, `dark` or `contrast` shows another theme, and `GRACIL_TEXT_SCALE` (such as `1.5`) another
text size, without changing Windows'.

## Pictures of the interface

The tests in `crates/gracil-ui/src/ui/tests.rs` draw both windows off the screen with the real
letters and renderer. Two that are skipped by default save what they draw in the folder
`GRACIL_CAPTURES` (ADR 0095):

```powershell
$env:GRACIL_CAPTURES = "$env:TEMP\gracil"; mkdir $env:GRACIL_CAPTURES
cargo test -p gracil-ui captures -- --ignored   # every moment, theme and scale
cargo test -p gracil-ui films -- --ignored      # every change of the window, every 40 ms
```

`GRACIL_LANGUAGE` set to `en` draws them in English, `GRACIL_ONLY` saves only those whose name
contains it, and `GRACIL_PICTURES` names a folder of pictures (`0.png`, `1.png`…) to use as the
files' own.

`scripts/readme-images.ps1` uses them to make the README's pictures of the window. Run it when the
interface changes how it looks ([what each picture is](../../design/README.md)).

To time the real app, `cargo run --profile timing -p gracil-ui` builds one as fast as a release
that still runs beside the Gracil in daily use (ADR 0078). A development build is slower at
Gracil's own work, so it is for looking, not for timing.

## Tests that touch files

Tests that create, rename or delete files must only do so inside a fresh directory under the
system temporary folder, and remove it afterwards. Never point tests at real personal files.
