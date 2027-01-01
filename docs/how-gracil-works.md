# How Gracil works

*A plain-language explanation of what Gracil does behind its simple window. Written for anyone
who uses Gracil, and kept up to date as Gracil changes. Parts marked "(in progress)" describe
decided behavior that is still being built. Short answers to common questions are in
[Questions and answers](faq.md).*

---

## The promise

Gracil is free and private. You don't need an account, and Gracil doesn't need the internet to
work. Your videos never leave your computer: Gracil sends no videos, file names or usage data
anywhere.

Gracil is open source. GitHub builds the Windows installer from Gracil's public code. Download
and run the installer, then open Gracil from Start. Everything it needs comes with it. Gracil
keeps its settings, log and unfinished list in a `data` folder beside the program.
The main window remembers where you left it. If that place is no longer on screen, Gracil
brings the window into view on an available screen.


## English and Spanish

Gracil speaks English and Spanish. It uses the language Windows is shown in, so there's nothing
to set: if Windows is in Spanish, Gracil is too; otherwise it's in English.

Numbers are written the way Windows writes them for your region, which you set in Windows'
**Settings → Time & language → Language & region**. In Mexico, for example, that is *15,031
files* and *1.2 GB*; in Spain, *15.031 archivos* and *1,2 GB*.

## Light and dark

Gracil follows Windows' light or dark mode, with nothing to set. It uses Windows 11's own colors,
so it looks like the rest of Windows, and its buttons and progress take the accent color you
picked in Windows' **Settings → Personalization → Colors**. If you switch Windows between light
and dark, or pick another accent color, while Gracil is open, Gracil follows right away, fading
gently instead of flashing. Its windows always open in the right colors from the very first
moment.
Every word and every button is chosen to stay easy to read in both, by the usual accessibility
measure: the main button on each screen is filled, so it stands out clearly.
The words on them are white or black, whichever reads better on your accent color, so even a pale
one stays readable.

If you turn on a contrast theme in Windows (**Settings → Accessibility → Contrast themes**),
Gracil draws with that theme's colors alone, and the moment you turn it on or off, Gracil changes
with it. A button lights up in the theme's highlight color when you point at it and gets a clear
border when the keyboard reaches it, and the part of the line still to go is thin and dim, so
nothing depends on shades of grey.

If you turn off **Animation effects** (**Settings → Accessibility → Visual effects**), nothing in
Gracil moves: the pictures, the line, the list and the words change at once instead of gliding.
If you change **Text size** in Windows under **Accessibility**, Gracil's words, buttons and
windows follow at once.

On Windows 11 from version 22H2, the window has the same soft material as Windows' own apps
(Mica), which takes a hint of color from your wallpaper. On earlier versions and with a contrast
theme it is a plain color.

What moves tells you what is happening to your files. They travel one way: they wait on the left,
the one being worked on is large in the middle and gets lighter as it goes, and the finished ones
rest on the right. When the work ends well, the line closes in green, and the last pictures come
together. Opening the list sends the picture to the
corner, and closing it brings it back. You never have to wait for any of it: press again halfway
and it turns around from where it is.

Gracil's symbol is a marble resting on a support: the marble is your video, and the support is
Gracil, which takes care of the technical work. It is Gracil's icon in the window, the taskbar and
File Explorer. It rests on a small tile in Windows' own greys, always the
opposite of Windows so it stands out: a dark tile when Windows is light, a light tile when Windows
is dark. The window's icon changes with Windows' theme too. Next to the clock it appears without a
tile, in black on a light taskbar and in white on a dark one.

## Adding videos and images

Drop photos, videos or folders onto the window. You can also use **Choose files** or
**Choose folders**, or copy them in File Explorer and press **Ctrl+V** in Gracil. The start
screen tells you what Gracil will do with the originals under your current choice. While you drag
files over the window, the outline grows and takes your accent color.
While Gracil looks through folders, you can still choose more files or folders. It tells you
if it finds no photos or videos; with files already on the list, the message appears for a few
seconds under the words. To add to a list, drop more files at any time, or use the two icons at the
bottom left, which appear when you point at the window or use the keyboard. The
kinds of files Gracil takes are listed under "One format: MP4" (videos) and "Images" (photos and
pictures) below.

- Gracil works on several files at once, each kind in the order you added them. Every file goes
  through two steps: first Gracil gets it ready, then it compresses it. While one video
  compresses, the next one gets ready, so no time is lost between them. Two videos are never
  compressed at once: one already keeps the graphics card (or the processor) fully busy. Images
  compress a few at a time alongside the video, on the processor while the video is on the
  graphics card. How many depends on your computer and on what you are doing (see "Working
  without getting in the way" below).
- The picture shown large is the video being compressed, or, with only images, the first image
  being compressed. It is the file's own picture, the one File Explorer shows; a file without one
  shows a small photo or video sign, and a file kept only online is never downloaded just for its
  picture. The line around it fills clockwise from the top as the work advances. With more than
  one file, the line and the large percentage stand for the whole list (see "The line for the
  whole list" below).
- When the work is done, the line closes in green, and the words say how much smaller it came out,
  for example **−35%**, with the size before and after. With more than one file, that is for the
  whole list, and each file's own is on its row.
- To pause, press the button at the bottom, click the picture or press **Space**. The same button,
  now **play** (▶), resumes the work. **Stop all** (■) is at the bottom left of the main window.
  Pause acts on all files together; while
  paused, nothing new starts. Stop stops the whole list at once: files being compressed stop and
  their originals stay as they were, and every file not done yet leaves the list and is kept as
  **12 unfinished files**, with **Resume**, so you can carry on whenever you like (see "Carrying on
  after closing"). Stop answers straight away, even on a slow network or cloud drive.
- Pausing freezes the work exactly where it is, and Gracil stops using the processor and
  graphics card. Resuming carries on from the same point; nothing is lost or started over. You
  can also stop while paused.
- Everything works from the keyboard too. **Tab** goes from one button to the next
  (**Shift+Tab** goes back), and **Enter** or **Space** presses the one with a border around it.
  An icon with the border says what it does. The list scrolls as you tab, and the buttons of a row
  appear when you reach them. Buttons you can't use aren't shown. Open **New files** with **Enter**
  and move the choice with the arrow keys. With no button chosen, **Space** pauses and resumes.
  **Esc** steps back: from the question before leaving, from the **New files** choice, then closes
  the list; it also closes the small window next to the clock. **Ctrl+O** chooses files,
  **Ctrl+Shift+O** chooses folders, **Ctrl+V** adds files copied in File Explorer, and **Ctrl+Z**
  undoes **Clear list**.
- Screen readers can read both windows: how the work goes, each button and each file on the list
  with its state.
- Under the percentage, a line such as **3 of 8 · about 20 min left** says how many files are done
  and the time left when known. Press it to open the list, and press it again (or **Esc**) to close
  it. When results wait for a decision, **2 to save** opens the list on the first of them.
- Each row of the list has the file's picture, name, sizes and state, and how far along it is or
  how much smaller it came out. When a file needs attention, the reason and what to do are written
  under its name. Point at a file's name, in the list or under the picture, to see its whole path.
  With results in, the words above the list add them all up, for example
  **3.4 GB → 2.2 GB**. Only what is still on the list counts.
  The list keeps to the rows you can see, so it opens and closes quickly even with tens of
  thousands of files. In a short window the picture is smaller.
- When the whole list is done, up to three of its pictures come together. The words say how much
  smaller the files came out, how many were saved, with a green check, and their size before and
  after. If a file needs attention, an amber sign says how many, and **Review files** opens the
  list on them. Other endings are said in words: **Sizes stayed the same**, **Nothing was
  compressed** or **List stopped**. The list then has three groups: the files that need attention,
  those saved and those unchanged. After fixing a problem, use **Retry 3** above
  the list, which runs every file it counts; a file on its own has **Retry** under its picture. A
  reattempt keeps each file's
  original saving choice. A moved file or a file that needs a different format has its own
  instructions.
- With the list done, **Show in folder** opens File Explorer with the last saved file selected, and
  **New list** returns to the drop screen and offers **Undo** for a few seconds, or until the first
  new files arrive. To keep the current results, drop more files directly onto the finished view.
- The **×** beside a file, **Remove from list**, takes it off the list.
  **Clear list**, above the open list, empties it; with the list closed and results waiting, it is
  the × at the bottom left. Neither touches
  your original. After **Clear list**, a quiet line says **List cleared · Undo** for a few seconds:
  **Undo** (or **Ctrl+Z**) puts every file back where it was, finished results included. Once the
  line is gone, results nobody chose for are deleted, as when you take a file off the list.
- You can always compress a video again, even one already on the list: if the list is done with
  it (it was replaced, saved, couldn't be compressed or was stopped), it starts again as new.
  Adding a video that is still waiting, being compressed or waiting for your choice does nothing.

## How long is left

While a list is being compressed, Gracil says about how long it has left: after the count of files
done (**3 of 15 · about 20 min left**), in the small window next to the clock too, when you point at
its marble there or look at its name in the taskbar (**Gracil · compressing 42% · about 20 min
left**).

- It is a rough guide, on purpose: about 5, 10, 20, 30 or 45 minutes, then whole hours, such as
  **about 2 h left**. In Spanish, **quedan unos 20 min** or **quedan unas 2 h**.
- It comes down as the work goes on, and only goes up when clearly more is left, for example after
  you add a lot more files, so it never creeps up a minute at a time.
- It shows once at least three files are done and Gracil has watched the work for about half a
  minute, so it knows its pace. It isn't shown while you have paused, while Gracil rests because
  the computer has just woken up, while it waits for a laptop to be plugged in, while
  folders are still being looked through (more files may come), or once only a couple of minutes
  are left.
- Gracil goes by how much there is to compress, not by how many files: a large video counts for
  much more than a photo. It watches its own pace with videos and with images separately, since it
  works on both side by side, and goes by whichever will take longer.

## Replace, or keep a copy

Gracil starts by saving lighter copies beside the originals. It keeps any saving choice you
already made. If you choose **Ask**, Gracil shows how much smaller each file became (for example
**−35%**), its size before and after (for example **120 MB → 78 MB**), and two buttons:

- **Save copy** keeps your original and saves the smaller file next to it (see "Saving a copy"
  below).
- **Replace original** puts the smaller file in place of the original. It keeps the same name and the
  date it was created, so it still looks like the same file in your folders. Its "date modified"
  becomes the moment you replaced it.

You decide after seeing the result, so you never trade your original for a file that didn't
shrink. With two or more files waiting for your choice, two buttons above the open list save every
copy or replace every original they count, for example **Save 3 copies** and **Replace 2
originals**. They apply only to the files counted when you press them.

If you always answer the same way, use **New files**: the choice at the bottom right of the window,
always there, even before you add files. It shows what Gracil does now; press it to choose
**Replace**, **Ask** or **Save copy**. Gracil
keeps that choice for each file as you add it. Changing it affects the next files you add.
On **Ask**, Gracil waits for your decision when the smaller file is ready.
If Gracil can't do what you picked for a file (for example replacing would overwrite another
file), that file waits for you, with the reason in amber and the actions it can take.
When you compress from File Explorer, Gracil uses the same **New files** choice.

In the list, use the folder icon (**Show in folder**) on a saved file's row. File Explorer
opens with the result selected, even if its name or format changed. Hover over a file's name to
read its path.

Once a file is replaced or saved, you can take it straight out of Gracil: press its picture, or its
row in the list, and drag it, the way you drag a file out of File Explorer, into a folder,
a chat or an email. It gets a copy, and the file stays where Gracil put it. When the whole list
is done, dragging the pictures takes every saved file at once. It works from the small window next
to the clock too.

On **Ask**, a finished file waits until you choose. If you take it off the list, the smaller version is
deleted and your original stays exactly as it was. If you exit Gracil first, Gracil asks before
leaving, and the file is compressed again the next time you carry on.

Every compressed video is an MP4 (see "One format: MP4" below). When that gives it a new name,
Gracil shows the new format after the sizes, for example **120 MB → 78 MB · MP4**. Replacing
then creates `IMG_0042.mp4` and removes `IMG_0042.MOV`. If an `IMG_0042.mp4` already exists
there and you choose to replace, Gracil replaces nothing and says why; you can still save a copy.

Good to know: because the name changes, other apps that remembered the old file (for example a
video editing project, or a playlist) won't find it under its old name. If that matters for a
video, choose **Save copy** instead; your original stays exactly where it was.

When something goes wrong, there's no message box. What happened and what to do is written under
the file, for example **Another program is using this file. Close it, then choose again**.

## FFmpeg, the engine underneath

To compress video, Gracil relies on **FFmpeg**, the free, open-source tool trusted across the
industry. It is the gold standard for this kind of work, and Gracil cannot compress anything
without it.

The installer includes FFmpeg in Gracil's `ffmpeg` folder, so there is nothing to download and Gracil
never uses the internet. Its license and where to find its source code are in the `licenses`
folder.

If that folder is ever removed or damaged, Gracil can't compress anything, videos or images: files
show **Can't start** and the reason, **Gracil is missing part of itself. Download Gracil
again from where you got it**, and the empty window says the same right away, under where to drop
files. Download Gracil again and it works as before. Gracil never downloads anything by itself.

## Choosing the fastest way to compress

Once Gracil's window is open, or as soon as you give it files, Gracil checks what your computer
can do; a Gracil waiting quietly next to the clock does it a minute after it starts. It does more
than ask whether a feature exists: it runs a tiny test compression to be sure. Waiting until then
lets the window open sooner.

- **With a graphics card that can compress video**, the card does the work: a recent NVIDIA
  card, an Intel one (including the graphics built into most Intel processors) or an AMD one. That
  is usually many times faster than the processor, and the computer stays responsive. If a
  computer has more than one, NVIDIA comes first, then Intel, then AMD.
- **The graphics card also reads the video** when it can, which leaves the processor free for
  everything else. NVIDIA cards have always done this. Intel and AMD graphics do it too once a
  tiny test at start shows that they can; otherwise the processor reads the video, as before. This
  hasn't been tried on Intel or AMD computers yet, so if the card has any trouble with a video,
  Gracil simply reads it with the processor instead.
- **Without one**, Gracil uses the processor. It is slower but just as good.

You never choose between these. Gracil picks the best one available. The test also tells Gracil
which of the graphics card's quality features work, and it uses the ones that make videos
smaller without making them look worse.

## Working without getting in the way

Gracil is meant to be fast without ever making your computer feel slow or sound like it is
straining.

- Everything Gracil does runs below your other programs: whatever you are using comes first, and
  Gracil works with what is left free. Gracil's own window still answers at once.
- Gracil never uses the whole processor. Windows itself keeps Gracil, and every tool it uses, to
  part of it: half while you are using the computer, three quarters when you have left it alone,
  and a quarter on a laptop running on its battery or when Windows is saving energy. A laptop,
  even plugged in, never gives Gracil more than half. The rest is
  always free for you, which also keeps the computer cooler and its fans quieter, even on a
  simple laptop. On top of that, the video encoder and the quality measure each use at most half
  of what Gracil may use.
- Gracil counts the computer as left alone only when nobody needs it: not while a film, a game, a
  presentation or a call is on, even if the keyboard and mouse are untouched. If it can't tell how
  the computer is doing, it treats it as in use.
- While you are using the computer, and always on a laptop, the tools Gracil uses run in Windows'
  efficiency mode, the one Task Manager marks with a green leaf: Windows runs them at the
  processor's calmest speed, so the computer stays cooler and quieter. When you have left a
  plugged-in desktop computer alone, Windows lets them go at full speed. Gracil's own window never uses
  efficiency mode, so it always answers at once.
- On battery, Gracil also takes on fewer images at once. The work goes slower, and the battery
  lasts longer. Below 30 % battery, the files under way finish and no new one starts; below 15 %,
  everything waits. Each waiting file says **Low battery · waiting**. Plug the laptop in and
  Gracil carries on by itself.
- Gracil only checks the computer while it is working, and only the graphics card it is using.
  With nothing to do, it leaves the computer alone.
- Gracil's window is drawn by the graphics card Windows gives any ordinary window, so on a laptop
  with two, it doesn't wake the larger one. The window only draws while something in it changes,
  as often as your screen can show it, and not at all the rest of the time.
- If the computer goes to sleep, Gracil rests with it, and once it wakes up it tries again
  whatever sleep interrupted.
- While you are using the computer, Gracil takes on fewer images at once. When you have left it
  alone for a minute, it takes on more, and fewer again as soon as you come back. A desktop
  computer, which has no battery and cools better than a laptop, takes on a few more images
  while you use it than a laptop does, as long as it isn't warm or saving energy.
- Large images need more memory, so Gracil starts fewer of them at once and always leaves at least
  half of the free memory for your programs.
- Gracil's tools together may never take more than about two thirds of the computer's memory:
  Windows refuses them more, so the computer never slows to a crawl, and Gracil itself keeps
  working when they reach that limit. On a computer with 8 GB of memory or less, or little of it
  free, the next video waits for the current one to finish before getting ready. An image so
  large it would need more than half of all the memory is left as it is, and Gracil says why.
- Gracil only compresses a file when its drive has room for the result and 2 GB to spare, so the
  drive never fills up. When several files go to the same drive, each one counts the room the
  others will take. Otherwise the file is left as it is, and Gracil says to free up
  space.
- The window stays quick to answer however long the list is and however long Gracil has been
  working, even with tens of thousands of files and hours of work: pause, stop, clearing and
  opening the list always respond at once. Gracil keeps its counts of the list up to date as each
  file changes, instead of going through the whole list again, so a huge list costs the window no
  more than a short one.
- Gracil keeps an eye on how hot the computer runs, so a long list never cooks it, even with
  poor cooling:
  - Gracil never stops to let the computer cool down: it keeps it from getting hot in the first
    place, without you noticing.
  - Gracil reads the graphics card's temperature every second and keeps it at
    about 70 °C at most. Below that it works at full speed. Above it, it takes on fewer images at
    once and works a little less of each second, resting the rest of it, in pauses so short that
    nothing on screen seems to stop and the card's temperature stays even rather than going up
    and down. If the card is still above 70 °C a second later, it eases off a little more, and as
    soon as it is below, it takes on a little more again. So instead of slowing down sharply and
    speeding back up, it settles at the pace that holds the card at 70 °C, never less than a
    quarter of the time. Cards that start slowing themselves down early are kept 20 degrees below
    that point instead. The work only goes a little slower; it never stops.
  - If the card is well above 70 °C, slows itself down because of heat, or Windows holds the
    processor back well below its usual speed for a few seconds, Gracil goes straight to the
    least work, a quarter of the time, and then comes back up step by step.
  - The processor's own temperature can't be read without installing extra software that needs
    full control of the computer, which Gracil never asks for. So for the processor Gracil relies
    on Windows noticing it is held back, and on never using all of it in the first place.
  - This works with NVIDIA, Intel and AMD cards whose driver tells Windows their temperature,
    the same one Task Manager shows. Only NVIDIA cards also say when they start slowing
    themselves down. Most graphics built into the processor don't report a temperature; there
    Gracil relies on the rest of this list.

## Each video gets its own amount of compression

Videos differ: a still interview compresses far more than a football match before anyone can
see a difference. So instead of squeezing every video the same amount, Gracil measures.

- Before compressing, it tries a few short moments from different parts of the video at
  different strengths, and compares each attempt with the original using a well-known measure of
  how people see picture quality. It measures every other picture, which is just as
  reliable and quicker. When the computer's graphics card and FFmpeg allow it, the measuring
  happens on the graphics card too; otherwise on the processor.
- It picks the strongest compression that still looks the same as the original when you watch
  it normally. Easy videos come out much smaller; demanding ones keep the detail they need.
- This takes a few seconds to a minute, while Gracil shows that it's getting ready. Stop works
  the whole time.
- With an NVIDIA graphics card, the short moments stay on the card while they are compressed,
  and only what they are compared with goes to the processor. That makes getting ready quicker
  and leaves the processor freer, with exactly the same result.
- On a desktop computer left alone, Gracil tries several of those short moments at the same
  time, without using more of the processor than one at a time would. While you use the
  computer, on a laptop, with little memory free or for videos larger than 1440p, it tries them
  one at a time.
- Gracil remembers how much compression the last video of the same kind needed (the same size
  and recorded the same way) and tries that first, so a list of similar videos, such as those
  from one phone, gets ready quicker. It keeps this in its `data` folder, so it still knows the
  next time it starts: only those amounts for each kind of video, nothing about your files. When
  Gracil is updated, or compresses with a different kind of graphics card, it starts afresh. For
  the first video of its kind, it starts from a guess made from how much detail the video's own
  file holds. It never changes how much a video is compressed: that is always measured.
- Each try also tells Gracil how quickly the picture changes from one strength to the next, so
  it needs fewer tries to find the right one.
- Very short videos, and videos the measurement can't handle, use a safe standard amount
  instead.

The picture is stored in a finer format than most phones use (10-bit), which keeps skies and
shadows smooth instead of banded.

The same short moments also tell Gracil how big the whole video will come out, before it
compresses anything. Gracil exists to make videos lighter, never heavier: it only goes ahead when
the result will be clearly smaller, about a fifth smaller or more.

## Videos that are already compressed

Some videos have already been squeezed hard, like most downloads from the web or a video Gracil
already compressed once. Compressing them again without any visible change would barely make them
smaller. If you give Gracil one of these, you are asking for it to be smaller still, so Gracil
does that on its own, without asking: it compresses a little harder, keeping the picture's size.
It may look a little less sharp than the first time. Looking exactly like the original is the
promise of a video's first compression; after that, you decide by compressing it again.

Gracil still only goes ahead when the result will be clearly smaller. If not even compressing
harder would manage that, the video stays as it is and shows **Size unchanged**: it is already
compressed about as much as it can be.

Checking this takes a little longer than usual for these videos, up to about half a minute for a
long Full HD video. A video that can't get any smaller is usually recognized much sooner: when
the first tries say it is already very light, Gracil first compresses its short moments as hard
as it ever would, without comparing them, and if even that wouldn't be clearly smaller, it stops
there.

## Size and smoothness

- Every video keeps its picture size: a 4K video stays 4K and a 480p video stays 480p. Gracil
  never makes the picture smaller. For videos larger than 4K, the quality check looks at the
  picture at 4K size, which is what a person sees anyway and needs far less memory; the video
  itself keeps its full size.
- Videos with more than 30 frames per second (60 fps, or slow motion recorded at 120 or 240)
  become 30 frames per second. Videos at 30 or fewer keep exactly the rate they had. Slow-motion
  clips that your phone plays slowed down lose that effect, because the extra frames that made it
  possible are gone.
- Sound that takes much more room than it needs to (for example uncompressed sound from
  cameras) is converted to a compact format that sounds the same for normal listening. Other
  sound is kept as it is.
- iPhones (from the iPhone 16) record two kinds of sound in each video: the usual one, and
  Apple's spatial sound, which FFmpeg can't read yet. Gracil keeps the usual one, which every
  player uses, and leaves the spatial one out. A video whose only sound can't be read isn't
  compressed, so it never loses its sound.

## Never giving up on a video

Videos come from phones, cameras, screen recorders and editing apps, and some are unusual.
Gracil does not reject a video because of that. If the first way of compressing it doesn't work,
Gracil quietly tries simpler ways, one after another:

1. The graphics card reads and compresses the video.
2. The processor reads the video and the graphics card compresses it.
3. Only the picture and sound are kept, in their most compatible form.
4. The processor does everything.

Usually the first way works. You only hear about a problem when none of them succeed.

## What Gracil keeps

A compressed video should still feel like the same video. Gracil keeps:

- the date and time it was recorded, so it still sorts correctly in your gallery;
- its orientation, so phone videos stay upright;
- its title and other details, chapters, the language of each audio track, subtitles and cover
  art;
- the extra details iPhones record.

If a detail can't fit in the compressed file, Gracil leaves just that detail out and keeps the
video.

## One format: MP4

Every video Gracil compresses comes out as an MP4, whatever it was before: MOV from an iPhone,
MKV, AVI and the rest. MP4 plays everywhere (Windows, iPhone, Mac, Android, TVs and web
browsers), so you never have to wonder whether the result will open.

| You add | You get |
|---|---|
| MP4 (`.mp4`) | MP4, same name |
| M4V, MOV, MKV, AVI, WMV, WebM, MTS, M2TS, TS, 3GP, FLV, MPG, MPEG | MP4 (`.mp4` at the end of the name) |

These are the kinds the file picker and File Explorer's menu offer. A video of another kind that
you drop onto the window is tried too: Gracil never turns a video away just because it is
unusual. A still picture of a kind Gracil doesn't read (such as TGA, PSD or JPEG 2000) isn't made
into a video: Gracil says there is no video in it.

A video with a transparent background, made to be placed over another in an editing app, is left as
it is: MP4 would turn that background solid. Gracil looks at the picture itself, so a video that
could have been transparent but isn't is compressed like any other.

A few things only some formats can hold don't fit in MP4, so they are left out and the video is
kept:

- subtitles that are pictures rather than text (as on some movie rips) are left out; text
  subtitles are kept, though fancy styling such as colors and fonts becomes plain text;
- fonts packed inside the file are left out;
- a few kinds of sound MP4 can't hold are converted to a format it can, and still sound the same
  for normal listening (see "Size and smoothness" above).

A video that was already an MP4 keeps its name. Any other video gets `.mp4` at the end of its
name.

## Images

Gracil compresses photos and other images the same way it compresses videos: you add them, it
makes them smaller, and you choose **Replace** or **Save copy**.

| You add | You get |
|---|---|
| JPEG (`.jpg`, `.jpeg`, `.jpe`, `.jfif`) | JPEG, same name |
| PNG (`.png`) | PNG, same name |
| HEIC and HEIF (iPhone photos), AVIF, WebP, TIFF (`.tif`, `.tiff`), BMP | JPEG (`.jpg` at the end of the name), or PNG if the image has see-through parts |
| GIF, moving PNG or WebP, JPEG XL, camera RAW (`.dng`, `.cr2`, `.nef`, `.arw` and the like) | Not compressed: left exactly as it is, and Gracil says why |

- **Two formats, chosen by Gracil.** A PNG stays a PNG, so screenshots and graphics stay sharp.
  Every other image becomes a JPEG, which opens everywhere. An image with see-through parts
  becomes a PNG, since JPEG can't hold them.
  HEIC and AVIF keep their see-through parts too. The extra layers iPhones save with their photos
  (the depth used for portrait mode, for example) aren't see-through parts: those photos become a
  JPEG. A see-through HEIC or AVIF made of tiles, which is rare, is left as it is.
- **One photo compressor: jpegli.** Every JPEG Gracil makes is made by jpegli, Google's modern
  JPEG compressor, which gives smaller photos at the same look than the usual one. It comes
  inside Gracil; nothing is downloaded for it.
- **Nothing pops up.** Gracil reads images itself, in the background. No image viewer or other
  window opens while it works.
- **Looks the same.** The first time, a photo is made smaller without any difference you can see,
  at its own size: Gracil never makes an image smaller in width or height. A PNG is first packed
  more tightly without changing a single dot; when using fewer colors looks the same, Gracil
  does that too. How long an image takes goes by how large its picture is, not by how much its
  file weighs: a PNG of a few hundred kilobytes can hold a very large picture, and take several
  seconds.
- **Compressing again** an image Gracil already made smaller loses a little, without asking, as
  it does for videos. If it still can't get clearly smaller, it shows **Size unchanged**.
- **Never heavier.** An image is only offered when the result is clearly smaller.
- **What stays:** the date taken, the camera, the place, descriptions and captions, which way is
  up, and the colors.
- **Photos with movement:** some phones record a few seconds of video with each photo, in the same
  file. In a JPEG, Gracil makes the picture smaller and keeps that video as it is. A HEIC with
  its video inside is left exactly as it is.
- **Photos that shine on HDR screens:** recent phones store with a photo how much brighter the sun, a
  lamp or a reflection gets on a screen that can show it. Gracil keeps that, also when it turns an
  iPhone photo (HEIC) into a JPEG. A picture with transparency becomes a PNG, which
  can't hold it.
- **Not accepted:** moving images (for now), TIFF files with several pages (a scanned document, for
  example) or with colors made for a printing press, camera RAW files, JPEG XL, and pictures stored
  only in HDR, without an ordinary version inside. They are left exactly as they are, and Gracil
  says what to do instead. Kinds of file that are never accepted aren't offered in the file picker
  or in File Explorer's menu.
- **How long:** a phone photo takes under a second, or a few seconds when it was already
  compressed; a large PNG a few seconds; a very large photo compressed again about ten seconds.
  Gracil only checks how a result looks when it could be kept, and while one photo is being made
  smaller it already gets the original ready for that check.
- **With videos.** Images and videos share one list. Images compress a few at a time on the
  processor while a video compresses on the graphics card.
- **The line for the whole list.** With more than one file, the line around the picture stands for
  the whole list: it is split into equal parts, one per file, and moves along as the files being
  compressed advance. The percentage below it is the whole list's too. Adding files while Gracil
  works makes the parts smaller, so the line moves back a little. While folders are still being
  looked through, it never reaches the top: more files may still come, and it only closes at the
  real end of the list. The marble next to the clock follows the same progress. In the list, the
  line around a small picture is just that file's. When the whole list is done, the next file you
  add starts a fresh line.

## Your original is safe

Gracil never writes over your video while it works.

- The compressed version is written to a separate temporary file next to the original.
- When it finishes, Gracil checks the result: it must open correctly, be compressed properly and
  last as long as the original.
- If you cancel, or anything fails, the temporary file is removed and your original is exactly as
  it was.
- When you replace the original, the swap is done with Windows' own safe replacement, which
  keeps your original aside until the new file is fully in place. If anything goes wrong, your
  original is put back.
- While it is set aside, your original sits next to the video for a moment with a name like
  `Clip.mp4.gracil-1a2b3.bak`, and Gracil removes it once the smaller video is in place. Right
  then, other programs (your antivirus, Windows search, File Explorer's thumbnails) sometimes
  open it briefly, so Gracil may not be able to remove it at once. It keeps trying for about a
  minute, and anything still left is removed the next time Gracil starts.
- If Gracil is closed suddenly (the computer loses power, or Gracil is forced to quit), the
  compression it was doing stops with it; nothing keeps working in the background. It may leave
  its temporary files behind. The next time Gracil starts, it tidies them away. If it was
  in the middle of replacing a video, it puts your original back. Gracil keeps a note of each
  temporary file it makes and only ever removes those, never a file just because its name looks
  similar. Files on a drive that isn't connected are tidied once it is.
- If the compressed file isn't smaller than the original, Gracil doesn't keep it. It shows
  **Size unchanged**, without **Save copy** or **Replace original**, since there is nothing to
  choose. When it is the only file, the words under it say why.
- If much of a video can't be read (a download cut short, a drive that is failing), Gracil says it
  couldn't be compressed and leaves it as it is, instead of offering a version with pieces
  missing.
- If you (or another program) change a file while Gracil compresses it, Gracil notices before
  putting anything in its place. It leaves your file as it is now, lets the compressed version go,
  and says so. Add the file again to compress the new version.
- A file marked read-only is never replaced, and Gracil never takes the mark off. If you
  choose to replace it, Gracil leaves it as it is and says why, and you can still **Save copy**.
- If the original is deleted or moved before you choose, there is nothing to replace, but you can
  still **Save copy**: the compressed version is saved in the folder where the original was.
- Before compressing, Gracil makes sure it can save files in the folder, by making an empty file
  there and removing it at once. If the folder doesn't take new files, Gracil says so straight
  away instead of after the whole compression.
- If FFmpeg stops answering or advancing (a damaged file, a network drive that stalled), Gracil waits five
  minutes (ten for a video larger than 4K), then stops it and tries the next way of
  compressing. Time paused, resting or asleep doesn't count.
- Results on the same drive are put in place one at a time, in the order you chose them; a slow
  network drive never holds up saving onto another drive. Finished files you let go
  (with **×**, **Clear list**, or when **Undo** goes away) are deleted in the background, so the window
  never waits on a slow drive. If another program has one open, Gracil keeps trying for about a
  minute, and again the next time it starts.
- Very long names still work: when a name is near Windows' limit, Gracil shortens the end of the
  temporary, copy and backup names so they fit, never cutting a letter in two.

## Saving a copy

When you choose **Save copy**, the compressed copy is saved next to it with
`Gracil-` in front of the name: `Vacation.mp4` becomes `Gracil-Vacation.mp4`. If that name is
already taken, Gracil uses `Gracil-Vacation (2).mp4`, and so on. Gracil never overwrites an
existing file, even on older USB drives where Windows moves files differently.

## Only one Gracil

Gracil runs once. If you open it again while it is already running, from its folder, the taskbar
or anywhere else, the Gracil you have opens its window and comes forward, even when it was working
quietly next to the clock. If you open videos with it, they join the same list.

## From File Explorer

Right-click videos, images or a folder in File Explorer, choose **Show more options**, then
**Send to** and **Gracil**. Gracil is there from the first time you open it, with nothing to set
up. You can send many files and folders at once; other files picked along with them are left
alone.

Gracil can also have its own commands in File Explorer's menu, without going through **Send to**.
Right-click its marble next to the clock and, under **File Explorer integration**, tick **Show
Gracil in File Explorer's menu…**. These
commands are for everyone who uses the computer, so Windows asks you once whether to allow it. Then,
under **Show more options**, videos and images show **Compress with Gracil**, and a folder shows
**Gracil** with **Compress videos and images**, **Compress videos only** and **Compress images
only**.

What happens next follows the **New files** choice at the bottom right of Gracil's window, the same for
**Send to** and for Gracil's own commands:

- On **Replace** or **Save copy**: the files are compressed without opening the big window, and
  each one is put where the choice says.
- On **Ask**, in the middle: Gracil's window opens and asks you about each file once all are
  compressed (or sooner, from the list), just as when you drop files on it.

So the words in File Explorer never change; changing **New files** is all it takes.

For a folder, Gracil compresses every video and image inside it, subfolders included. *Compress
videos only* leaves the images alone and *Compress images only* leaves the videos alone; **Send
to** always takes both.

Gracil looks through a folder in the background, so its window keeps responding even when the folder
is large or lives on a network or cloud drive (OneDrive, Filen, a NAS…). The same goes for whatever
you drop on the window or choose with its buttons, however many files there are. Files join the list
folder by folder, and compressing starts with the first ones found while Gracil keeps looking; until
it finds the first, the window says **Looking for videos and images…**, and after that the count
of files says **looking for more**. Looking only reads the names of the files. On a
cloud drive, each file is still downloaded when its turn comes to be compressed, and the smaller
version is uploaded when it is saved, so that part goes as fast as your connection. A file kept
only online says **Downloading** while it comes down. A large video's download is never mistaken
for a stuck file, and pausing or **Stop all** acts on it within moments. A file that was kept only
online needs room on your drive for its download as well as for its smaller version, and once
Gracil is done with it (saved, let go or removed from the list, even before it compressed), the
cloud drive may free up that room again, as **Free up space** does.
Each image is read from the drive only once, and a few are read ahead while others compress, so
the waiting overlaps with the work, but never so many that they crowd your computer's memory.

A folder brings in only your own files: hidden files and folders, the Recycle Bin, Windows'
`System Volume Information` and the extra files a Mac leaves on USB drives (names starting with
`._`, and `.Trashes`) are left out. Folders you gave their own icon or look, which Windows marks
as system or read-only, are still looked through. A hidden file you add by itself is still taken.

If Gracil is already running, the files join its list. If Gracil wasn't running, it starts for
that. When **New files** is on **Replace** or **Save copy**, so the big window never opened,
it closes by itself once the work is done and every file is in place, as soon as you have closed
the small window if it opened, and clicked the marble if something went wrong.

Gracil puts itself in **Send to** each time it starts. If you'd rather not have it there, untick **Show Gracil in Send to**,
in the same **File Explorer integration** menu; tick it again to bring it back. To remove Gracil's
own commands, untick **Show Gracil in File Explorer's menu…**. Windows asks for permission.


## Starting with Windows

Gracil starts by itself when you sign in to Windows, and waits quietly next to the clock, with no
window, until you give it videos. If you'd rather it didn't, untick **Start with Windows** in the
menu of its marble next to the clock; you can still open `gracil.exe` from its folder whenever
you like. Gracil isn't listed in Windows' own startup settings: it asks Windows to start it just
once, at the next sign-in, and asks again each time it runs. That way, once its folder is
deleted, Windows forgets it by itself.

## Removing Gracil

Open **Settings → Apps → Installed apps** and uninstall Gracil. Windows removes the program,
its Start menu shortcut, **Send to**, and its next sign-in entry. If you turned on Gracil's own
commands in File Explorer, Windows asks for permission to remove them too. Gracil's data and
preferences are kept for a future installation.

## Closing Gracil

Closing the window doesn't stop Gracil. It keeps working next to the clock, where its marble
tells you how things are going:

- the whole marble: nothing is compressing;
- a ring filling up around the marble: Gracil is working, and the ring shows how far along it
  is, for the whole list when there is more than one file;
- two bars: the compression is paused;
- a marble in the warning color (orange-brown on a light taskbar, yellow on a dark one): something
  went wrong while the windows were closed. It shows once nothing is compressing any more, and
  stays until you click it: the small window then opens on the file that went wrong, and the
  marble turns back to normal.

Pointing at the marble says the same in words, and so does Gracil's name in the taskbar and in
Alt+Tab, which is also what screen readers read, for example **Gracil · compressing 42%**, or with
a longer list **Gracil · compressing 42% · about 20 min left** (see "How long is left"). Before
the work starts moving it says **Gracil · getting ready**, or **Gracil · downloading** for a file
kept only online; while results wait for you and nothing else goes on, **Gracil · 2 files to
save**; while a low battery holds the work, **Gracil · low battery, waiting**; once the list is
done, **Gracil · done · 28 MB in copies** (or **Gracil · done**), **Gracil · files to review** or
**Gracil · List stopped**; and for the warning color,
**Gracil · click to see what happened**. Right-click the marble for its menu: **Open
Gracil**; then **Start with Windows**; **File Explorer integration**, with **Show Gracil in Send
to**, **Show Gracil in File Explorer's menu…** and **Show mini-window when compressing from File
Explorer**; then **Exit**. Its last line, in gray, is the version you have, for example
**Gracil 1.2.1**.

If you minimize the window instead, a line under its icon in the taskbar grows as the work goes on, and
turns yellow while the compression is paused.

Click the marble and a small window, the mini-window, opens at once, right next to it, wherever
your taskbar is. It
shows the file being compressed and how far along it is; use its button, or click the picture, to
pause or carry on (stopping is only in the big window, where it is clear what stops). When the work
is done, it shows how much smaller each file became with **Save copy** and **Replace**, so you can
choose right there without opening the big window (unless **New files** already chose for you). Several
results are shown one after another. At the end it shows how the list went and the sizes before and
after. You can drop more files or folders on it. It
closes when you switch to another window, and compression carries on. You can also close it
with **×**, **Esc**, or by clicking the marble again.
The **Open Gracil** icon beside the **×** hides the mini-window and brings the main window forward,
even if you minimized it. The mini-window is made each time it opens and let go when it closes, so
a Gracil waiting next to the clock all day costs as little as it can.

File Explorer can compress files in the background. To have the mini-window open when the main
window is closed or minimized, right-click the marble and, under **File Explorer
integration**, tick **Show mini-window when compressing from File Explorer**. The preview goes away after a few seconds unless you click into it. New
installations leave this off. Gracil remembers your choice, and it never changes how files are
compressed.

**Exit** is how you quit Gracil. If nothing is compressing, waiting or waiting for your choice, and
no folder is still being looked through, Gracil quits straight away. Otherwise it first asks, and
tells you exactly what will happen: the file being compressed stops and its original stays exactly
as it was, files still waiting are kept for next time, finished files still waiting for **Replace**
or **Save copy** are discarded, to be compressed again next time (see below), and folders still
being looked through are kept for next time too. Choose **Keep working**, the highlighted button, or press **Esc**, to carry on. If
the work finishes while you decide, the question goes away. Gracil quits within a few seconds, even
if a file it was working on is on a slow network or cloud drive; only a file being put in its place
is always finished first.

If you open Gracil, or send it files from File Explorer, just as it is quitting, it opens again as
soon as it has finished quitting and does what you asked.

When Gracil quits, finished files you didn't choose for are deleted; their originals stay as
they were, and they are on the list to carry on with.

Gracil never holds up Windows shutting down, restarting or signing out. When Windows ends, Gracil
writes down the files that were left at once and stops its work, so you can carry on next time.

## Carrying on after closing

If Gracil closes before its list is done, because you chose **Exit** while it worked, because
something made it stop suddenly or because the computer was turned off, it remembers which files
were left. Next time, the window says **12 unfinished files**, and **Resume** puts them back on the
list. It is the main button when the window has nothing else to do. You can pick new files or use
**×** to dismiss the unfinished list and leave those files as they are. Folders Gracil was still looking through are looked
through again. Files that were being compressed start again from their beginning; files already done
aren't done again, except perhaps the last few before a sudden stop. Finished videos you
hadn't chosen for count as unfinished, since they are deleted when Gracil closes. If you used
File Explorer's **Replace** or **Save copy**, that choice comes back with them. The list stays
on your computer, in Gracil's `data` folder, and is gone once everything on it is done.

## What Gracil writes down

Gracil keeps a simple diary of what it did, such as which way it compressed each video, so
problems can be understood later. It stays on your computer, in Gracil's `data` folder, and only
the last seven days are kept. Each day's diary stops growing at about 20 MB: past that, one line
says so, and only problems are written down, briefly.
