# Decisions

What SleekTwin does and how it behaves, as decided before writing the app. The code follows this
page. If they differ, one of them has to be fixed.

## Purpose

SleekTwin answers one question: **can I delete this folder?** It is not presented as a duplicate
finder, even though it finds duplicates.

- It works with any folder the system can open. It knows nothing about a particular cloud service.
- The interface is in English.
- It runs on Windows and Linux.

## Cleanup and Reference

| Name | Meaning | Color |
|---|---|---|
| **Cleanup** | The folders you would like to empty | Orange |
| **Reference** | The folders where your files are sorted. Optional | Blue |

- Each side accepts several folders.
- Nothing is ever deleted in Reference. It may only receive copies of missing files.
- A Reference folder placed inside a Cleanup folder is refused, unless it is ignored there. The answer
  then says to keep it.
- A Cleanup folder can be inside a Reference folder, for example `Photos\Old phone` in `Photos`. Its own files
  then do not count as copies.
- A chosen folder that another chosen folder ignores is refused, because it would not be checked.
- The app reopens the last folders used, with what was ignored in them. There are no saved checks, and it
  does not scan by itself.
- When a change could make an answer wrong, the results leave the screen until the next scan. For example,
  after removing a Reference folder, or when an ignored folder has to be checked. `Undo` brings them back.
  Files that have not changed are not read again.
- Other folders stop a scan. Ignoring something more, or undoing it, does not.

### Choosing folders

- Folders are added with a button, or by dropping them on Cleanup or Reference.
- A subfolder is ignored with a button on the card of its folder. Dropping it where its folder already is
  does the same, because adding it would change nothing. The app says so before the drop. With the `Add`
  button, a folder that is already inside another one is refused instead, with the reason.
- Dropping a subfolder of Cleanup on Reference adds it there and ignores it in Cleanup. For example, to
  empty `D:\` and keep `D:\Photos`.
- `Start over` empties both lists. No file is touched, and the rules that always apply stay. It asks for
  no confirmation, but `Undo` stays on screen until a folder is added.
- Files cannot be dragged from the window to the file explorer. `Show in folder` is enough, and moving a
  file that way would skip every check.

## Answers by folder

The answer is given for the largest possible folder first. It is what makes the result quick to read
and to act on. Each file also has its own answer, visible by opening the folder or in the list.

- Missing files: a folder is safe to delete when everything inside it is, wherever the copies are.
- Duplicates: files that have copies in the same places are one result, and so are identical folders.
- When a folder is only partly safe, the answers of its subfolders and files show where to look.

## Two modes

One scan answers both questions, and switching from one to the other does not scan again.

**Missing files**: "Is everything already in Reference?"

- `Tree` and `List` show the same results in two ways. What needs attention comes first.
- A filter opens the folders where only some files match. A folder that matches entirely stays closed,
  because it is one answer.
- When a file has several copies in Reference, its row shows one of them, then `+2 copies`. The one shown
  has the path that ends most like the original: for `Ski trip/IMG_0301.jpg`, it is
  `2026/Ski trip/IMG_0301.jpg` rather than `Best of/photo 12.jpg`. The details list the others. This only
  changes what is displayed: any copy makes the file safe.
- The details of a missing file say `Not in Reference`, then how many other copies are in Cleanup. They never
  say that it is the only copy: SleekTwin does not look anywhere else.
- Files that only exist in Reference are not listed, and a note says so.
- Scattered files count: a Cleanup folder is safe to delete even if its files are spread over many
  Reference folders.

**Duplicates**: "What exists more than once?"

- Reference is optional here.
- `Folders` puts together the files that have copies in the same folders of Cleanup. They are one block,
  such as `640 identical files`, with one line for each of these folders. Nobody goes through 640 results
  one by one.

  | Files | Blocks |
  |---|---|
  | The same subfolders in each copy, at any depth | The same block |
  | Somewhere else in one of the copies | Another block |
  | A folder of Cleanup identical to one of Reference, subfolders included | Its own block, such as `Ski trip, identical folders` |
  | Several copies in the same folder, such as `a.jpg` and `a (1).jpg` | One block for that folder |

- A block only counts the files that these folders have in common: `640 of 910 files`. Opening it shows all
  of them, in their subfolders.
- Reference is usually sorted in another way. Its line then says `spread over 22 subfolders`, and the
  details list them.
- `List` shows each file with all its copies.
- Until its files are read in full, a block says `640 files that look identical` and `Up to 2.1 GB to free`.
- What frees the most space comes first. Copies that are only in Reference are listed too, because they are
  good to know, but last and with `Nothing to free`.
- Ignoring a file here ignores all its copies in Cleanup, for both questions.

## Statuses

| Where | Status | Meaning |
|---|---|---|
| Missing files | `Safe to delete` | Every file exists in Reference, and was compared in full |
| | `Safe, N ignored` | The same, but the files you ignore stay |
| | `Missing`, `Keep: N missing` | At least one file exists nowhere in Reference |
| | `Checking…` | Looks identical so far, not compared in full yet |
| | `Can't tell` | A file could not be read |
| | `Ignored by you` | Left out by you, may be your only copy |
| | `Safe, keep Photos` | The same, but `Photos` is in Reference, inside this folder |
| | `System leftover` | Not checked, goes with its folder |
| | `System folder` | Not checked, never deleted |
| | `To delete yourself` | The folder `SleekTwin Trash`, see [below](#drives-without-a-recycle-bin) |
| Duplicates | `Always kept` | In Reference |
| | `Safe to delete`, `640 files safe` | There is a copy in Reference, compared in full |
| | `Keep one` | All the copies are in Cleanup. Nothing says yet which one to keep |
| | `Last copy, kept` | No other copy would remain |
| | `To Recycle Bin`, `640 to Recycle Bin` | Ticked |
| | `Kept` | Not ticked, in a block where you chose what goes |
| | `Never deleted` | In a system folder that you added yourself |

## How files are compared

Names and dates never prove that two files are identical. Only the content does.

1. A file whose size exists nowhere else is unique. It is not opened.
2. Files of the same size are compared on their first and last 64 KB.
3. Files that still look identical are read in full (BLAKE3).

- Results appear after step 2, when missing files are already certain. Full reading continues in the
  background and turns `Checking…` into `Safe to delete`. It can be paused.
- The files that have no copy on the other side are compared last, with those of their own side. Only
  Duplicates needs them, so the answers of Missing files do not wait.
- There is no choice between a quick and a full check.
- Results are kept in a cache. A file is read again if its path, size or dates changed. The disk
  also keeps its own date of the last change, so an edit is seen even if a program puts the old date back.
- The cache only saves time. If it is damaged or cannot be written, files are read again.
- Links are never followed. A link in Cleanup is `Can't tell`: its target could be anything.
- Empty files have no content to lose. They never prevent a folder from being safe.
- A copy in a recycle bin does not count, because it is about to disappear. This includes the bins of
  a NAS and the photos that Android has marked as deleted.
- If a Reference file cannot be read, the Cleanup files of the same size are `Can't tell`, not
  `Missing`. The details show this Reference file, why it was not read, and how many others there are.
- Files that only exist online are never downloaded without asking. If one has to be read, the answer is
  `Can't tell`.

### Two paths, one file

The same file can be reached through two paths, for example a network drive and a local folder. That
is not a copy, and deleting one would delete both. SleekTwin compares the real paths, then the identity
of the file on its disk (volume and file number).

A path of Reference that leads to a file of Cleanup is not a copy of any file of Cleanup. Otherwise, two
identical photos of the same backup would each make the other one safe, and both would be deleted.

Known limit: some online drives give no identity. SleekTwin then cannot see that such a drive shows a
folder of this computer.

A hard link is a second name for the same content, in another place. Deleting one of them loses
nothing, but frees no space. Known limit: Duplicates counts it as space to free.

## Copying missing files

- `Copy 12 missing files…` copies everything that is missing, whatever the filter. The right-click menu and
  the details do the same for one file or one folder. What is not wanted is ignored first.
- There is no checkbox for it in the list: there, a ticked checkbox always means "to the Recycle Bin".
- The copies go to `To sort`, in the first Reference folder. They keep their folders:
  `To sort\Phone\Camera\a.jpg`. The user can choose another folder. The app proposes it again while it is in
  Reference.
- The user copies wherever they want, because a copy deletes nothing. What stays strict is the answer: a file
  only becomes `Safe to delete` if the next scan will find its copy. Otherwise, it is copied and stays
  `Missing`, and the window says why.
- When the folder is not in Reference, a checkbox proposes to add it. It is ticked, because the copies are
  usually made to delete the originals. The answers stay, without a new scan: one more folder in Reference can
  only make more files safe. If this folder already had files, they are not compared until the next scan.
- It is the same for a folder in Cleanup, which leaves Cleanup when it joins Reference.
- In a recycle bin or in an ignored folder, there is only a warning, because a scan never looks there.
- What counts is where the copies really are, after following the links.
- The only thing that prevents a copy is a drive without enough space.
- Nothing is ever replaced. If `a.jpg` already exists, the copy is `a (2).jpg`.
- Each copy is read again from the drive, and only counts if it is identical. The original can then be deleted
  safely, without a new scan.
- A file that has changed since the scan is not copied, and neither is one that is only online.
- If a copy fails, the file stays missing and the window says why. When the drive is full, the rest is not
  tried.
- The content, the name and the date are copied. The other properties are not, such as the owner or the
  read-only mark.
- Until a copy is complete, it is named `sleektwin-copy-….part`. After a stop, this file is removed. After a
  power cut, it may stay there: it can be deleted.
- Two missing files with the same content are both copied, so that each folder is complete.
- In Duplicates, the copies are listed at once. A folder that was copied as a whole only gets its own block
  at the next scan.
- Nothing is copied during a scan: more files could still turn out to be missing, and both would use the same
  drives. When the scan is paused, it is possible.

## Deletion

Files go to the Recycle Bin, called `Trash` on Linux, or to a folder of SleekTwin on the
[drives that have none](#drives-without-a-recycle-bin). SleekTwin never deletes anything for good.

### What can be ticked

- A ticked checkbox always means "to the Recycle Bin".
- Only what is `Safe to delete` can be ticked. A missing file can only be deleted
  [by itself, or with its whole folder](#one-row-at-a-time). A folder with missing files can be ticked too: its
  safe files go, and the rest stays.
- A checkbox has three states: nothing, a part (a dash), or everything that can go. One click ticks everything
  that can go, the next one unticks it all. It is the same for a file, a folder, a block, and the whole list.
- The checkbox above the list, and the button `Select the 3,057 safe files`, tick all that the filters let
  through, even in closed folders. The checkbox of a folder is for the whole folder.
- The bottom of the window always says how many files are ticked, and how many of them a filter hides.
- Each mode has its own ticks: the reasons to delete are not the same.
- A new scan starts without any tick. After `Pause` and `Resume`, the ticks stay on the files that are still
  safe.
- Nothing can be deleted during a scan, only once it is paused or finished.

In Duplicates, one copy of everything always stays:

- When there is one in Reference, it is this one, and all those of Cleanup can go.
- When there is none, the first line of the block stays, unless you choose another one. The last copy cannot be
  ticked.
- In the same folder, the shortest name stays: `a.jpg` rather than `a (1).jpg`.
- Copies that only look identical cannot be ticked before they are read in full.

`Select automatically…` ticks many copies at once. Each line of its menu says what it ticks, not what it keeps,
because the checkboxes are about what goes:

- `Of what Reference already has`: all the copies of the files that are in Reference.
- `In Phone 2026-08`: the copies in this folder. There is one line for each folder of Cleanup that has some.
- `All but the oldest`, by date of modification, and `All but the shortest path`. For the shortest path, the folder
  counts first, then the name, so that files that are together stay together as much as possible.

How it works:

- One copy always stays. When Reference has one, it is that one.
- When all the copies of a file are in the folder of a line, or when the others are already ticked, the one with the
  shortest path is not ticked.
- The lines add up: a click on one folder, then on another one, ticks both. The two `All but` lines decide for all
  the copies of each file, so they can also untick some.
- Each line has the number of copies that it would add. When there is none, it is greyed out.
- It is for all that the filters let through, even in closed blocks. The rest keeps its ticks.
- It only ticks. Nothing moves before the usual confirmation.

### Before moving anything

- The confirmation says how many files go, from which folders, and what stays there: missing files, ignored
  files, and those that could not be checked. It also counts the hidden files, and the system leftovers that go
  with their folder.
- In these windows, a gray card is always the place where the files go. What goes is a simple list.
- Just before each file goes, SleekTwin looks at it again, and at its copy: both must be there, with the size
  and the date they had during the scan. The copy must be another file, and must not be about to go too. If one
  of these is not true, the file stays, and the window says why.
- On memory cards and USB sticks, the dates are not reliable enough: the file and its copy are read again in
  full. On other drives, the disk keeps its own date of the last change, so a result from the cache is as good
  as a new one, and nothing is read again.

### What goes, and what stays

- A folder where nothing would stay goes in one piece, so that it can be restored in one piece.
- When only a part of a folder goes, its subfolders that become empty are removed.
- A chosen folder that becomes empty goes too, and leaves the list. The confirmation has a checkbox to keep it,
  for example when it still receives files.
- System leftovers go with their folder. Files you ignore stay where they are.
- Nothing goes from Reference, even when it is inside Cleanup.
- Nothing goes from system and program folders, even when you add one of them yourself.
- After `Stop`, what was already moved stays in the Recycle Bin.
- The results follow without a new scan. A file that stayed because it, or its copy, has changed becomes `Can't
  tell`: its answer is not certain any more.

### One row at a time

- The details have a trash icon for each copy in Cleanup, and the right-click menu has the same action. What is
  ticked does not matter there.
- A single file that has a copy goes at once, without a confirmation. A message says so, with `Undo`, and the
  next file is selected.
- A folder, or several files, always asks first.
- The menu says what goes:

| Folder | In the menu |
|---|---|
| All safe | `Move the folder to Recycle Bin…` |
| Some files are safe | `Move 1,191 safe files to Recycle Bin…` |
| All of it, although some files have no copy | In red, `Move the whole folder to Recycle Bin…`, then `12 files are not in Reference` |
| The same, when some files stay because you ignore them | In red, `Move all 1,204 files to Recycle Bin…`, because the folder itself stays |

- What has no copy, a missing file or one that could not be checked, has its own confirmation, in red. It shows
  the path, with the name in bold, how many files would be lost, and a few of their names. For a folder, it is
  only in the right-click menu.
- This is not there before all the files of the folder are read. It still leaves what you ignore, what is in
  Reference, and what is in system folders.
- In Duplicates, a line of an open block stands for several copies, so only the details can delete one of them.
  For the same reason, the `Delete` key does nothing.

### Undo

- The last change stays written at the top of the window, with `Undo`, as the message about it goes away after
  a few seconds. `Ctrl+Z` does what this button does, and nothing when it is not there.
- `Undo` takes back the changes one by one, the last one first: folders added or removed, `Ignore for now`, and
  single files that were deleted.
- A file goes from the Recycle Bin back to where it was, and the results are those of before. It never replaces
  anything: if another file has its name now, the file stays in the Recycle Bin.
- After a folder, or several files, the top of the window has `Open Recycle Bin` instead, to restore them from
  there. When they are in `SleekTwin Trash`, it has `Show in folder`. The changes of before cannot be undone any more: `Undo` would be about something else than what was
  just done.
- After a new scan or a copy, deleted files only come back from the Recycle Bin, because the results have
  changed.

### Drives without a Recycle Bin

Most network drives and USB sticks have none. Their files are moved to a folder named `SleekTwin Trash`, on the same
drive, that the user deletes later.

- It is next to the chosen folder, so that the chosen folder can go too: `E:\Backup\Phone` goes to
  `E:\Backup\SleekTwin Trash\Phone`. It is inside the chosen folder when this one is a whole drive, or when the
  folder around it cannot be written.
- It is never at the root of the drive. On Linux, a drive has no bin precisely when its root cannot be written, so
  nothing could be made there.
- The files keep their subfolders: moving them out of this folder puts them back. `Undo` does it for a single file.
- When a folder is deleted after some of its files, it joins them. Nothing is replaced: a second `a.jpg` becomes
  `a (2).jpg`.
- Everything on screen names the place where the files really go: buttons, menus, statuses and messages. When some
  go to the Recycle Bin and others to this folder, they name neither, and the confirmation shows both.
- The space is only freed once this folder is deleted. Until then, a reminder stays on the left, above the button
  that scans, with its size and where it is. It is still there after the app was closed.
- The reminder is counted again after each deletion, after each scan, and when the user comes back to the window. It
  leaves the screen when the folder is deleted, or when its drive is not there. In that case, it comes back with
  the drive.
- Scans never look in a folder with this name, on both sides. Nothing in it is deleted again.
- On a drive where nothing can be written, the files stay where they are, and the confirmation says so.

### Synced folders

A service such as OneDrive keeps some folders online too. What is deleted there may also be deleted online.

- It is only a warning, as it can be exactly what the user wants. It says `may`: the service could be paused, or keep
  the file.
- The confirmation has it in orange, with the name that the service gives to Windows: `Phone 2026-12 is in a OneDrive
  folder`. When only some of the files that go are concerned, or when they are in several synced folders, it says how
  many.
- A single file that goes without a confirmation has it in the message that follows.
- A synced folder inside a chosen one, such as a whole drive, is found too. On network drives and USB sticks, only the
  chosen folders are looked at: asking about each of their folders would be slow.
- Only Windows knows these folders, and only when the service has told it. Without the warning, it is not sure that
  nothing happens online. On Linux, there is never a warning.
- A file that is only online never goes, even with `Delete this file anyway?`: Windows would remove it without keeping
  it in the Recycle Bin.

## Ignored folders and files

There are two ways to ignore something:

| | `Ignore for now` | `Always ignored` |
|---|---|---|
| What | This folder or this file, on this side | A name, an ending or a path, everywhere |
| Until | Its Cleanup or Reference folder is removed from the list | The rule is removed |

`Ignore for now` is also the way to go through a long list of missing files. The file leaves the list, the
next one is shown, and `Undo` brings it back.

`Always ignored` has its own window, with the rules of the user first, then those that are there by default:

| By default | Applies to | Why |
|---|---|---|
| **System and program folders** | Both questions | They are never deleted. A copy there does not count: an update can remove it |
| **Hidden folders**, such as `.git` | Duplicates | Mostly files of programs and projects, copied from one to the other |
| **System leftovers**: `Thumbs.db`, `desktop.ini`, `.DS_Store` | Both questions | Made by Windows and macOS. They go with their folder |

- Each of them can be turned off. System folders are then checked, but still never deleted.
- In Missing files, Cleanup is always checked entirely, except for system folders, system leftovers, and what
  the user ignores.
- What is ignored always stays visible: the rules and the number of files are on the left side, and a filter
  lists them. A system leftover goes with its folder. A file you ignore may be your only copy.
- The filter `All` has everything that was checked, so not the ignored files. They have to leave the list when
  they are ignored.

| Example | Answer |
|---|---|
| `Phone` has a photo found in Reference, and `film.mov` that you ignore | Safe to delete, except for 1 ignored file (not checked) |
| `Videos` only has `film.mov` | Not safe, because nothing was checked |
| `Old` only has `Thumbs.db` | Safe to delete |
| The only copy of a photo is in a Reference folder that you ignore | Missing, because SleekTwin does not look there |

- Files you ignore are counted, can be listed, and are never moved.
- A folder that contains files you ignore is orange. Green always means that the whole folder can go.
- A folder added by hand is always scanned, even if its own name matches a rule.
- A folder that is no longer ignored is checked before it gets an answer.

### System folders

- They come from the system in use, not from a list of names: the `Windows` folder of an old computer's
  backup, or a photo folder with that name, is checked. On Windows, they are `Windows`, `Program Files`,
  `ProgramData` and your `AppData`, wherever they are. On Linux, `/usr`, `/etc`, `/var` and the others. The
  window lists them all.
- `System Volume Information` on Windows, and `lost+found` on Linux, are ignored on every drive. Only the
  system can read them, so without this a USB stick could never be safe to delete. The same goes for the
  Recycle Bin of each drive, `$RECYCLE.BIN` or `.Trash-1000`, and for `SleekTwin Trash`: what is in it is already
  deleted.
- They are not even listed, which makes the scan of a whole drive much faster. This is why the app says how
  many folders were skipped, and not how many files.

### Hidden folders

- A file is left out of Duplicates only when all its copies are in hidden folders. For example, the same file in
  `Old/app/.git` and `New/app/.git`.
- If one copy is in an ordinary folder, the file is listed with all its copies. Otherwise, a photo whose copy
  in Reference is in a hidden folder would be `Safe to delete` in Missing files, and nowhere in Duplicates.
- On Windows, a folder is hidden by its name or by its attribute.
- In Missing files, hidden files and folders are always checked, and shown with a paler icon. A hidden copy in
  Reference counts, unless it is in a recycle bin.

### Rules

| You type | It ignores |
|---|---|
| `Screenshots` | Every file or folder with that name |
| `*.tmp` | Every name that ends with `.tmp`. `*` and `?` are accepted anywhere |
| `photos/export` | Every path that ends that way |
| `E:\Old`, or `/home/you/old` on Linux | Only that folder |

- While you type, the window says what the rule means, how many files of Cleanup it ignores, and whether
  adding it needs a new scan or stops the current one.
- `Always ignore…`, in the right-click menu, opens the window with the name already there. Nothing is added
  until `Add`.
- A new rule applies at once. It needs a new scan when it leaves out a copy in Reference, because a file could
  then be missing. During a scan, it stops it. Removing a rule needs a new scan too, because these files may
  never have been read, unless it was added since the last one.
- When a new scan is needed, the window has a button for it, next to `Done`.
- `/` and `\` both work. Upper and lower case are the same on Windows and different on Linux. A rule that
  would ignore everything is refused, such as `*` or a whole drive.
- System leftovers are only files. A folder named `Thumbs.db` is checked. Upper and lower case are the
  same for them, even on Linux.
- On the command line, `--ignore` adds a rule, and `--system` checks the system folders too. A rule that
  matches nothing is shown with `0 files`, because it is probably a typing mistake.

## CSV export

- `Export CSV` saves the rows of the list, in the same order, with the filter and the name typed by the user.
  In the tree and in blocks, it saves the files, not the folders.
- In Missing files, there is one line for each file: status, path, size, date, closest copy in Reference,
  number of other copies, and a note. The note says why a file could not be read, or which rule ignores it.
- In Duplicates, there is one line for each copy. Those of the same content have the same number.
- The separator is the one of the computer. Where the comma is for decimals, such as in French, Excel needs a
  semicolon.
- If the user types a name without an extension, `.csv` is added, and an existing file with that name is not
  replaced: the window of the system could not warn about it.

## Where data is stored

| | Windows | Linux |
|---|---|---|
| Settings, last folders, ignored rules | `%APPDATA%\SleekTwin` | `~/.config/sleektwin` |
| Cache | `%LOCALAPPDATA%\SleekTwin` | `~/.cache/sleektwin` |

- The cache holds the path, size, dates and fingerprint of each file. It never holds their content.
- The text of the licenses is written next to it when you open it, the report of the last problem, and the number of
  the latest version.
- The cache can be deleted at any time: files are simply read again. The settings show its size and
  offer to clear it.
- Files that no longer exist are removed from the cache the next time their folder is checked.
- A file changed less than three seconds before it is read is not kept, because another change could have
  the same date.
- Known limit: memory cards and USB sticks (FAT and exFAT) only have the date that programs can put back.
  An edit that keeps the same size and the same date is not seen there. This is why their files are read
  again before a deletion.
- SleekTwin writes nothing in the folders it scans, except when you copy files there, and for `SleekTwin Trash`.

## Download and install

- Each version has four files: a Windows installer, the Windows app alone in a `.zip`, a `.deb`, and a Linux archive.
  The command line comes with the last three.
- The installer is for one user, in `%LOCALAPPDATA%\Programs\SleekTwin`, so Windows does not ask for the password of an
  administrator. The app is in the Start menu. The icon on the desktop is a choice, not ticked.
- A new version installs over the old one and keeps the settings. If the app is open, the installer closes it. During a
  copy or a deletion, the app finishes first.
- When a user removes the app, Windows asks whether to delete its settings and its cache too. The answer is no unless
  the user changes it. `SleekTwin Trash` folders are never touched: they have the user's files.
- The `.deb` works from Ubuntu 22.04, Zorin 17 and Debian 12. Each pull request installs it on Ubuntu 22.04 and
  Debian 12, opens the app and removes it, and does the same with the installer on Windows.
- Without a graphics card, for example in a virtual machine, the processor draws the window. On X11, the Vulkan driver
  of older systems then leaves it black, so the app starts again with OpenGL as soon as it opens.
- Known limit: nothing is signed, so Windows shows a warning before the installer starts.

## Interface

The [mockup](mockup) is the model.

- The right-click menu offers `Open`, `Show in folder`, `Show the copy in Reference`, `Copy path`, `Copy to
  Reference…`, `Move to Recycle Bin`, `Ignore for now` and `Always ignore…`. Every line has an
  icon, so that the labels stay aligned.
- Every change of the folders, or of what is ignored in them, can be undone.
- The two sides can be made larger or smaller with the mouse. The widths are remembered, and a double
  click goes back to the usual one.
- In a small window, the dates disappear first, then the details of the selected row. The name filter goes on
  a second line.
- A scan has its own screen: how much is done, the time left, and the three steps. While files are being
  listed, their total is not known, so the screen shows how many are found instead of a percentage.
- The time left comes from the reading speed of the last 30 seconds. Files that do not have to be read
  again are checked first, because they are quick and would make this time wrong.
- The results replace that screen as soon as the starts and the ends are compared. The missing files are
  known then, and can already be dealt with while the other files are read in full.
- During the scan, the title says `so far`: a file that looks identical can still differ in the middle.
  Until it is read in full, its status is `Checking…`, never `Safe to delete`.
- The filter `Checking` takes the place of `Can't tell` during the scan, because a small window has no room
  for both.
- Files are read folder after folder, so that the answers of the folders come one after the other. The rows
  stay in the same order until the scan ends or is paused. Only their answers change.
- One button starts and stops the scan. It is always at the same place, and its name follows what is on
  screen:

  | On screen | Button |
  |---|---|
  | No results | `Scan` |
  | A scan, without results yet | `Stop` |
  | A scan, with results | `Pause` |
  | A paused scan | `Resume` |
  | A finished scan | `Scan again` |

- After `Pause`, what is already known stays, and the rest is `Not checked`.
- `Resume` first looks for what has changed in the folders. The results stay on screen in the meantime.
  Files already read are not read again, even if the app was closed since.
  If a copy has disappeared during the pause, its files are not safe any more.
- A file ignored during the pause is not read.

| Key | Action |
|---|---|
| `F5` | Scan |
| Arrows | Go through the rows, open or close a folder |
| `Enter`, or double click | Open the file, or the folder of the tree |
| `Space` | Show the file in large, or go back |
| `I` | Ignore for now, and go to the next one |
| `Ctrl+Z` | The same as `Undo`, at the top of the window |
| `Ctrl+F` | Filter by name |

- In Duplicates, the keys go from one block to the next, and the list scrolls to show all the lines of the
  block. If there are too many for the window, its title stays at the top.
- Dark mode follows the system. The button at the top changes it, and it is remembered.

### Pictures

- The details of a file start with its picture, entire and the right way up. Its place always has the
  same size, so that nothing moves from one picture to the next.
- A file without a picture has no empty place. It has a larger icon next to its name instead. The details
  change only once the answer is known, so they do not blink when going through the files.
- In large, the arrows go through the files on screen, and `I` ignores one for now. This is a quick way to
  decide what to do with the missing photos.
- The app reads the usual formats itself: JPEG, PNG, WebP, GIF, TIFF and BMP. For the others, such as
  videos and HEIC, it shows the picture that the file explorer has. On Windows, it asks for it. On Linux,
  it can only use those that already exist.
- Videos are not played. `Open video` opens the usual player.
- A file that is only online shows no picture, because reading it would download it.
- There is one icon for photos, videos, audio, documents, archives, and everything else. They are gray:
  the colors already mean Cleanup, Reference and the answers.
- The type of a file is only for display, and never changes an answer. It comes from the extension.

### About

- The logo at the top left and the `i` button at the top right open the same window. It has the version, the
  copyright, and what a user can need: new versions, how to report a problem, the last problem if there was
  one, and the licenses.
- The buttons open the browser, and nothing is sent by itself. The only time that SleekTwin connects to the internet
  is to look for a new version: see below.
- The licenses are those of everything that the app and the command line use. The list is made at each build from the
  components of this very build, so nothing can be forgotten. A component whose license is not known stops the build.
- They are in a text file, that the usual text editor opens: it is long, and easier to search there. A page would not
  open in the browsers that cannot read hidden folders, as on Ubuntu.

### New versions

- When it opens, SleekTwin asks GitHub for the number of the latest version, once a day at most. It says nothing about
  the user, the files, the system, or its own version.
- If there is a newer one, there is a dot on the `i` button, and the window about the app has a button that opens the
  page. There is no message: the user may be in the middle of something.
- It downloads and installs nothing. The app would have to replace itself while it is open, and a `.deb` needs the
  password of an administrator.
- `Tell me about new versions` turns it off. SleekTwin never connects to the internet then.
- Without an answer, for example offline, it says nothing, and the next start asks again.

### When the app itself fails

- An error during a scan, a copy, a deletion, an export or an undo does not close the app. The window says that it
  stopped by itself, and offers the report.
  - After a scan, what it had already found stays, as after a pause.
  - After a deletion, the results leave the screen: only a new scan can say what is left.
- An error in the window itself closes the app. The next start says so once: `SleekTwin closed unexpectedly last
  time.`
- Without a window, as when the graphics card has no driver, the report opens in the usual text editor. Nobody would
  know why otherwise.
- The report has the version, the system, the time, what was going on, the error and its place in the code. When
  an error leads to others, they come after it. Only the last report is kept.
- It stays on the computer. The name of the user's folder is taken out of the paths. As the error can still contain
  the name of a file, the window asks to read the report before sharing it.
- `Copy and open GitHub` copies the report, and opens an empty page. A link that already has the text would send it
  before the user has read it.
- A photo that cannot be read is not a problem of the app: it leaves no report.
- Known limits: nothing is written when the system ends the app, as for lack of memory, or when the driver of the
  graphics card crashes. There is no log of what happened before.

## Technology

- Rust, with [GPUI](https://crates.io/crates/gpui) and [GPUI Kit](https://crates.io/crates/gpui-kit)
  for the interface.
- The look is inspired by [Arke](https://github.com/Koimsurai/Arke). Ideas only: no code is copied.
- License: GPL-3.0. Modified versions must use another name and logo, so that nobody mistakes them for
  SleekTwin.

## Versions

- **First version**: both modes, ignored files, CSV export, copy of missing files to Reference, and
  deletion.
- **Later**: similar images, and maybe macOS. `Undo` for folders and several files, with a progress bar, and a
  list of what could not be put back. When copying, propose the folder of Reference where the neighbors
  of a file already are, instead of `To sort`.
- **Not planned for now**: a mirror or sync mode.
