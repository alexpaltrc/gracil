# Questions and answers

*Questions people have asked about Gracil, with plain answers. [How Gracil
works](how-gracil-works.md) explains everything in more depth.*

---

## How do I get Gracil?

Download and run the `Gracil-<version>-setup.exe` installer from **Releases** on GitHub.
Gracil is free and open source and requires 64-bit Windows 11.

If you have version 1.1 from its zip, first right-click Gracil next to the clock and
choose **Prepare to delete Gracil**, then run the installer. Your settings start afresh. To keep
them, before you delete the old folder and with Gracil closed, copy its `data` folder into
`%LOCALAPPDATA%\Programs\Gracil`.

## Windows warned me before opening Gracil. Is it safe?

Windows can warn about unsigned programs. Gracil's code is public, and GitHub builds its installer
from the tagged code. Installers of the versions after 1.2.1 also carry GitHub's seal, which proves that
they were built there and that nobody changed them since. With
[GitHub's command-line tool](https://cli.github.com) anyone can check it:
`gh attestation verify Gracil-<version>-setup.exe --repo alexpaltrc/gracil`.

## After installing, is Gracil next to the clock right away?

Not until you open it once. From then on it also starts by itself every time you sign in to
Windows, waiting next to the clock without opening a window.

Closing Gracil's window doesn't quit it: the window goes away and Gracil stays next to the clock,
ready for more videos. Only **Exit**, in the menu of its marble next to the clock, quits it.

## If I quit Gracil, can I still compress videos from File Explorer?

Yes. Right-click videos in File Explorer, choose **Show more options**, then **Send to** and
**Gracil**, whether Gracil is running or not. The same goes for Gracil's own commands in File
Explorer's menu, if you turned them on in the menu of its marble, under **File Explorer
integration**.

If Gracil isn't running when you send videos, it starts quietly and compresses them: without its
big window when **New files**, at the bottom right of that window, is on **Replace** or **Save
copy**, and with it, to ask you, when it is on **Ask**. The small window next to the clock opens so
you can watch only if you turned that on in the menu of the marble. On **Replace** or **Save copy**, when the work is done and
you've closed the small window, Gracil quits again by itself; if something went wrong, its marble
turns to the warning color and Gracil waits until you click it. The next time you sign in to
Windows, it starts as usual.

## After replacing a video, a file ending in ".bak" appeared next to it. What is it?

It's your original video, set aside while Gracil put the smaller one in its place, for example
`Clip.mp4.gracil-1a2b3.bak`. Gracil removes it as soon as the smaller video is in place. If
another program was looking at the file just then (your antivirus, Windows search or File
Explorer's thumbnails often do, for a moment), Gracil keeps trying for about a minute, and if it
still can't, it removes the file the next time it starts. You can also delete it yourself: the
smaller video is already in place.

## How do I remove Gracil?

Use **Settings → Apps → Installed apps → Gracil → Uninstall**. This removes Gracil, its Start
menu shortcut, **Send to**, and its next sign-in entry. If you enabled Gracil's own File Explorer
commands, Windows asks for permission to remove them too. Your data folder and preferences stay
available if you reinstall.
