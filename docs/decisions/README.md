# Architecture Decision Records

Short records of decisions that a future developer might otherwise undo without knowing why.
One file per decision, numbered. To change a decision, add a new record that supersedes the old one.

| # | Decision |
|---|---|
| [0001](0001-core-independent-from-ui.md) | The compression core does not depend on the UI |
| [0002](0002-ffmpeg-as-external-process.md) | FFmpeg runs as a bundled external process |
| [0003](0003-iced-with-wgpu.md) | Iced with the WGPU renderer (superseded by 0095) |
| [0004](0004-one-encode-at-a-time.md) | One compression at a time (superseded by 0040) |
| 0005 | MSIX packaging (removed by 0053; Gracil is a portable zip, 0050) |
| [0006](0006-explorer-extension-forwards-only.md) | The Explorer extension only forwards requests (superseded in part by 0058: there is no extension any more) |
| [0007](0007-close-to-tray.md) | Closing the window always minimizes to the tray |
| [0008](0008-ffmpeg-detected-or-provisioned.md) | FFmpeg is found, never downloaded: the copy in the zip, or PATH while developing (changed by 0050, 0053) |
| [0009](0009-choose-after-compressing.md) | The main window asks replace or copy after compressing |
| [0010](0010-replacing-updates-modified-date.md) | Replacing keeps the creation date and updates the modified date |
| [0011](0011-english-and-spanish.md) | Gracil speaks English and Spanish, following Windows (File Explorer's part changed by 0058) |
| [0012](0012-every-result-is-mp4.md) | Every compressed video is an MP4 |
| [0013](0013-pause-suspends-ffmpeg.md) | Pause suspends FFmpeg's threads |
| [0014](0014-progress-dial.md) | Progress is a dial that holds the controls (superseded by 0096) |
| [0015](0015-piedra-identity.md) | The marble identity: icon, Piedra palette and following Windows' theme (palette superseded by 0031) |
| [0016](0016-app-icon.md) | The app icon lives in gracil.exe |
| [0017](0017-leftovers-ledger.md) | Leftover temporary files are tracked in a ledger, not recognized by name |
| [0018](0018-ffmpeg-ends-with-gracil.md) | FFmpeg ends with Gracil, through a job object |
| [0019](0019-single-instance.md) | One Gracil per session: a named mutex and a named pipe |
| [0020](0020-tray.md) | The tray icon is drawn by Gracil, on a thread of its own |
| [0021](0021-mini-window.md) | The mini-window opens from the tray icon, and its one setting lives in the tray menu (updated by 0085 and 0087) (changed by 0095 and 0096) |
| [0022](0022-explorer-command.md) | File Explorer's menu is one Rust `IExplorerCommand` with two subcommands (superseded by 0058) |
| 0023 | Building the MSIX package (removed by 0053) |
| [0024](0024-start-with-windows.md) | Gracil starts with Windows, always (changed by 0050 and 0054: a setting in the tray menu) |
| [0025](0025-always-replace-or-copy.md) | "Always": replace or save a copy without being asked (updated by 0085 and 0088) |
| 0026 | Piedra tiles for the package icons (removed by 0053) |
| [0027](0027-version-scheme.md) | Versions stay small: 1.0 at the first public release, then slowly |
| [0028](0028-quality-standard.md) | Gracil's quality standard: each video finds its own level (amended by 0029 and 0033) |
| [0029](0029-lighter-never-heavier.md) | Lighter, never heavier: predicted sizes and lighter choices for already-compressed videos (lighter choices superseded by 0033) |
| [0030](0030-faster-quality-measurement.md) | Faster quality measurement: every other frame, and on the GPU when FFmpeg can |
| [0031](0031-windows-11-colors.md) | Windows 11's own colors and the user's accent |
| [0032](0032-resolution-pill.md) | "Always": keep the resolution, ask, or reduce (withdrawn) |
| [0033](0033-keep-the-resolution.md) | Every video keeps its resolution; compressing again loses a little, without asking |
| [0034](0034-image-standard.md) | Gracil's image standard: PNG stays PNG, the rest becomes jpegli JPEG; images first, the dial counts the list ("images first" superseded by 0040) |
| [0035](0035-explorer-folders-and-always.md) | File Explorer: folders, one kind at a time, words that follow the Always setting (words superseded by 0058) |
| [0036](0036-sizes-and-the-way-back.md) | Sizes before and after, the list added up, and the way back to the work (picking a file superseded by 0096) |
| [0037](0037-looking-through-folders-in-the-background.md) | Folders from File Explorer are looked through in the background, folder by folder |
| [0038](0038-a-ring-without-its-track.md) | The ring has no visible track and no line between pause and stop (superseded by 0096) |
| [0039](0039-a-clear-done.md) | A clear "done": a green check in the ring, the room saved, and how the list went (changed by 0055 and 0076) (updated by 0085, 0088, 0091 and 0094) (look superseded by 0096) |
| [0040](0040-several-files-at-once-without-getting-in-the-way.md) | Several files at once: one video, images beside it, the next file got ready, never in the way |
| [0041](0041-the-window-keeps-up-with-long-work.md) | The window keeps up with long work: Direct3D 12 (how it draws changed by 0095), library errors logged, list counted once per change |
| [0042](0042-carrying-on-after-closing.md) | Unfinished files are kept, and offered with **Continue** the next time Gracil opens (updated by 0094) |
| [0043](0043-never-too-hot.md) | Never too hot: fewer images when warm, everything waits when too hot, reading NVIDIA cards and Windows' processor limit |
| [0044](0044-stop-means-stop.md) | Stop stops the whole list at once and offers it with **Continue**; Exit never waits on a slow drive |
| [0045](0045-breathing-instead-of-cooling-down.md) | Breathing instead of cooling down: short unseen rests that grow with the heat, never a stop |
| [0046](0046-holding-a-steady-temperature.md) | Holding a steady temperature: about 70 °C at most, one-second breaths, the work share eased up and down gradually |
| [0047](0047-sound-ffmpeg-cannot-read.md) | Sound FFmpeg can't read, such as iPhones' spatial audio, is left out while other sound remains |
| [0048](0048-see-through-heif-and-avif.md) | See-through HEIF and AVIF keep their transparency; depth and mattes aren't transparency |
| [0049](0049-limits-windows-enforces.md) | Limits Windows enforces: part of the processor (less while in use and on battery), memory per process, room on the drive |
| [0050](0050-portable-and-open-source.md) | Portable, free and open source on GitHub, without the Store: a zip with FFmpeg, data beside the program, the classic File Explorer menu (the menu superseded by 0058) (updated by 0086) |
| [0051](0051-efficiency-mode-and-any-card-temperature.md) | Windows' efficiency mode for the tools while the computer is in use or on battery; the temperature of Intel and AMD graphics cards from their driver |
| [0052](0052-intel-and-amd-encoders.md) | Compressing on Intel (Quick Sync) and AMD graphics, after NVIDIA and before the processor, with tiers and test encodes as for NVENC |
| [0053](0053-ready-for-github.md) | Ready for GitHub: no FFmpeg download, nothing left from the Store, `-Copy` keeps the daily Gracil in one place (changed by 0054 and 0071) (updated by 0086) |
| [0054](0054-wholly-portable.md) | Wholly portable: data only in Gracil's folder, a start with Windows that forgets itself, **Prepare to delete Gracil**, GPL-3.0-or-later with every library's license (superseded in part by 0058; changed by 0071) (updated by 0086) |
| [0055](0055-natural-first-use.md) | Natural from the first use: folders can be dropped, an honest done screen, a breathing "getting ready", Exit that counts every loss, a few keys (updated by 0085, 0086 and 0093) (updated by 0094) (look changed by 0096) |
| [0056](0056-the-list-unfolds.md) | The list unfolds and folds away instead of appearing at once (superseded by 0096) |
| [0057](0057-always-in-sight.md) | **Always** stays in sight, the empty window included (superseded in part by 0058) (look changed by 0096) |
| [0058](0058-explorer-send-to-and-main-menu.md) | File Explorer: **Send to** for everyone, and a main menu for the whole computer turned on from the tray; the menu DLL is gone (updated by 0086) |
| [0059](0059-keyboard-reaches-everything.md) | The keyboard reaches every control: Tab moves a ring, Enter or Space presses, arrows move **Always** (updated by 0092) (look changed by 0096) |
| [0060](0060-reasons-in-sight.md) | Reasons are written out under the file shown large; the middle of **Always** says **Ask** (updated by 0085) |
| [0061](0061-windows-accessibility-settings.md) | Gracil follows Windows' **Animation effects** and **contrast themes**; text on the accent is white or black, whichever reads better (updated by 0085) (changed by 0095) |
| [0062](0062-compressing-documents.md) | *Proposed:* compressing documents (Word, Excel, PowerPoint, OpenDocument, PDF) by making the pictures inside them smaller, nothing else changed |
| [0063](0063-safe-on-any-computer.md) | Safe on any computer: idle only when nobody needs it, laptops capped at half, a low battery waits, sleep rests and retries, memory over the whole job, above 4K measured at 4K, a window drawn without a graphics card (the window without a graphics card changed by 0095) |
| [0064](0064-robust-with-real-files.md) | Robust with real files: a file that changed is left alone, a stuck tool is stopped, results placed in order, cloud files freed up again, read-only never replaced, system folders left out, shutdown keeps the list, a Gracil inside its zip says so |
| [0065](0065-speed.md) | Speed: the list counts as it goes, samples stay on the graphics card and run together on an idle desktop, each search starts where the last video like it ended, capabilities detected all at once, a few more images on a desktop in use, Intel and AMD graphics decode too (untried on that hardware) |
| [0066](0066-quiet-states-in-words-and-a-lighter-start.md) | Quiet states in words (tray tip and title, the mini-window done, why files failed, inside the zip, downloading, Exit while looking), and a lighter start: the engine after the first window, no hidden mini-window in the tray, Direct3D 12 alone, fewer frames (updated by 0085 and 0087) (how windows open changed by 0095) |
| [0067](0067-fewer-levels-measured.md) | Fewer levels measured: steps by how fast the score falls, compressing again gives up too, one encode tells first whether anything can be small enough, a jump to where the size may stop being too big, a first guess from bits per pixel, every measure thread handed out; memory read again while a video waits |
| [0068](0068-images-sooner.md) | Images sooner, with the same results: compressing again measures only what can be kept, PNG palettes made as needed, SSIMULACRA2 inside Gracil with the original's side worked out once, fused multiply-add and blurs side by side, shared threads kept to one tool's share, jpegli's reader with SIMD once NASM is installed |
| [0069](0069-a-quiet-time-left.md) | A quiet time left: *about 20 min* after the files left and in the tray tip, rounded coarsely, never creeping up, hidden while paused, resting, looking or near the end; worked out from each kind's bytes and pace |
| [0070](0070-hints-kept-between-starts.md) | The quality search's hints kept from one start to the next in `hints.txt` in the data folder (changes ADR 0065, item 3): numbers by kind of video only, ignored after a new Gracil, FFmpeg or encoder setting, at most 64 kinds (updated by 0086) |
| [0071](0071-daily-gracil-outside-the-project.md) | The Gracil in daily use lives in `Documents\Gracil`, outside the project, so the project holds no Gracil to open (changes ADR 0054, item 5) |
| [0072](0072-developing-from-the-cloud.md) | Developing from the cloud: the toolchain named in the repository, cloud sessions that prepare themselves, Linux checks for what builds there, Windows on GitHub for the rest |
| [0073](0073-always-up-to-date.md) | The Gracil in daily use always up to date: `scripts/update.ps1` after every change on this computer, and the **Actualizar Gracil** shortcut on the desktop for work from the cloud |
| [0074](0074-gracils-own-ways.md) | Gracil's own ways, kept on purpose: portable only, no Dev copy, data beside the program, GPL and public, English documentation; material that isn't code outside the repository; commits without a personal email (updated by 0086 and 0100) |
| [0075](0075-a-development-build-of-its-own.md) | A development build runs beside the Gracil in daily use: its own name among the running programs, **Gracil Dev** in its title, drawn like a release, `GRACIL_THEME`; every interface change is looked at there first |
| [0076](0076-the-ring-stays.md) | The ring stays through everything that happens to a file (changes ADRs 0038, 0039 and 0056): how much smaller in its middle, then the check; a large and a small focus, picked to fit; an open list takes the room; cards; a line under the focus that is always one line; movement on springs (updated by 0085, 0088, 0091 and 0093) (updated by 0094) (superseded by 0096) |
| [0077](0077-where-things-live.md) | Where things live: icons with the crate that links them, the FFmpeg pin beside its script, one way to lay out a module, one zip, and a root with only what must be there (updated by 0086) |
| [0078](0078-png-less-work-same-result.md) | A PNG takes half the work for the same result: the plain palette first, dithering only when it could make a difference, a palette too big to keep still measured, the lossless version made alongside; the rules that hold Gracil back measured and kept; a `timing` build to time the real app |
| [0079](0079-releases-built-on-github.md) | Releases are built on GitHub, from the tagged code on a clean machine: a tag ends in a draft with the zip and its changelog notes, which the owner publishes; run by hand it is a trial that publishes nothing (updated by 0086; installers sealed by 0102) |
| [0080](0080-documentation-always-true.md) | The documentation always says what is true today: every document updated in the same commit as the change, history only in decision records, nothing that ages by itself, a pass over the documentation before every release |
| [0081](0081-the-owners-gracil-installed.md) | The owner's Gracil is installed from a release, per user in `%LOCALAPPDATA%\Programs\Gracil` (changes ADRs 0071, 0073 and 0074): it changes only with a release, releases stay a zip, Gracil Dev is built by 0082 (updated by 0086) |
| [0082](0082-gracil-dev-installed.md) | Gracil Dev, installed beside the owner's Gracil in `%LOCALAPPDATA%\Programs\Gracil Dev` (completes 0081, changes 0073 and 0075): its own names in Windows, an amber "Dev" band on its icons, `scripts/update.ps1` installs every change (updated by 0086) |
| [0083](0083-carry-a-result-out.md) | A result is carried out of the window: a file put in place is dragged from its ring or row like a file from File Explorer, Windows leads the drag, and only a copy is offered (look changed by 0096) |
| [0084](0084-saving-results.md) | Show the scope of each save action (updated by 0085, 0088 and 0093) |
| [0085](0085-copies-first.md) | Save copies by default for new installations, report their weight separately from space freed, and show instructions in the list (updated by 0087 and 0088) (text size changed by 0095) |
| [0086](0086-installer-only.md) | One Windows installer built on GitHub. Uninstall removes Windows integration and keeps user data |
| [0087](0087-tray-and-result-location.md) | Hide the mini-window when it loses focus, and let users find the exact saved file in Explorer (updated by 0088) |
| [0088](0088-window-and-batch-review.md) | Remember the window, capture saving choices at intake, and give finished batches grouped results and a way back to the drop screen (updated by 0089, 0091 and 0093) (look changed by 0096) |
| [0089](0089-review-and-retry.md) | Review failed files, retry eligible problems, and make folder intake clear (updated by 0090) |
| [0090](0090-empty-folder-feedback.md) | A scan that finds no files gives feedback during an existing batch as well as on the start screen (updated by 0094) |
| [0091](0091-compact-drawer-and-mixed-results.md) | Leave room for rows in short windows, disable the drawer as it closes, and give mixed results a review heading (folder button moved by 0093) (updated by 0094) (look changed by 0096) |
| [0092](0092-keyboard-focus-follows-the-list.md) | Keep the Tab focus visible while scrolling the file list and tied to the same file and action (changed by 0095) |
| [0093](0093-direct-file-actions.md) | Choose folders in the start screen, keep the ring during a drop, and open saved files or reach pending choices directly (updated by 0094) (look changed by 0096) |
| [0094](0094-clear-batch-states-and-paste.md) | Resume unfinished work directly, distinguish batch outcomes, and add files or folders from Explorer or the batch controls (look changed by 0096) |
| [0095](0095-gpui.md) | GPUI instead of Iced: Direct3D 11 and DirectWrite, movement at the screen's own rate, Mica, screen readers, live text size, one pinned commit (supersedes 0003) |
| [0096](0096-the-picture-gets-lighter.md) | The picture gets lighter: the picture of the file is the interface and its outline the progress; files wait on the left and rest on the right; the count opens the list (supersedes 0014, 0038, 0056 and 0076) |
| [0097](0097-photos-with-movement.md) | Photos with movement keep the video their phone recorded with them; a HEIC with one inside is left as it is (adds to 0034) |
| [0098](0098-transparent-videos.md) | Videos with a transparent background are left as they are; one that only could be transparent is compressed |
| [0099](0099-version-in-the-tray-menu.md) | The version is the last line of the tray menu, and nowhere else in the app |
| [0100](0100-everything-in-the-repository.md) | Everything Gracil needs lives in the repository, with the originals of its identity in `design/`; drafts and tests stay out (changes 0074) |
| [0101](0101-photos-keep-their-extra-brightness.md) | Photos keep the map of their extra brightness on HDR screens; an iPhone's is turned into the common kind (changes 0034 and 0097) |
| [0102](0102-sealed-installers.md) | GitHub seals each installer it builds, so anyone can check that it came from the public code; it is not a Windows signature (adds to 0079 and 0086) |
| [0103](0103-progress-in-the-taskbar.md) | A line under the icon of Gracil's window in the taskbar grows with the work done, yellow while paused (adds to 0020) |
