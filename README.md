<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/sleektwin-wordmark-dark.svg">
    <img src="assets/brand/sleektwin-wordmark-light.svg" alt="SleekTwin" width="320">
  </picture>
</h1>

**Can I delete this folder?**

You sorted the photos of an old phone backup, and renamed some of them. Is everything really there?
SleekTwin compares the content of the files, then tells you what is safe to delete and what exists
nowhere else.

**It answers for whole folders, then for each file.** One "safe to delete" can settle a folder of 2,000
photos, even if they are now spread over ten others.

It also finds duplicates: files and folders that exist more than once.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/missing-dark.png">
  <img src="docs/images/missing-light.png" alt="Two folders of a phone. One of them has a photo that exists nowhere else.">
</picture>

## Download

From the [page of the versions](https://github.com/IcySunStudio/SleekTwin/releases):

| Your system | File |
|---|---|
| Windows 10 or 11 | `…-windows-setup.exe` |
| Ubuntu 22.04 or newer, Zorin, Mint, Debian 12 or newer | `…-linux.deb` |
| Windows, without installing | `…-windows.zip`, with the [command line](#command-line) |
| Other Linux systems | `…-linux.tar.gz`: open `bin/sleektwin` |

**Windows says that it does not know this app**, because it is not signed. Choose *More info*, then *Run
anyway*.

To have the archive in the menu of your Linux system: `sudo cp -r bin share /usr/local/`

SleekTwin asks GitHub once a day at most whether there is a newer version. It says nothing about you or
your files, downloads nothing, and you can turn it off with the `i` button at the top right.

## What it does

- **Missing files**: tell you, for each folder and each file, what is safe to delete and what exists
  nowhere else.
- **Duplicates**: show every copy of a file, always keep at least one, and show identical folders as a
  single result.
- **Several folders at once** on each side, on any drive your computer can see.
- **No guessing**: a file is only called safe to delete once its whole content has been compared.
- **Copy of missing files**: they go to the folder of your choice, and each copy is read again to be sure
  that it is identical. Nothing is ever replaced.
- **Careful deletion**: files go to the Recycle Bin, or to a folder on drives that have none, after a last check that
  a copy stays.
- **CSV export**: the list on screen, for a spreadsheet.

It runs on Windows and Linux.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/duplicates-dark.png">
  <img src="docs/images/duplicates-light.png" alt="Duplicates: 166 identical files, and two identical folders. The copies in Reference are always kept.">
</picture>

## Why another one?

There are many good tools for duplicates and for comparing folders. We looked for one that says "this
folder is safe to delete" when its files were renamed, or sorted into several other folders. As far as
we know, none of these does:

| Tool | Systems | Open source | Why it was not enough |
|---|---|---|---|
| [FallenDupes](https://github.com/Fallemo/FallenDupes) | Windows, macOS | No | The closest: compares two folders by content. Not open source, so hard to trust when deleting files |
| [Twinsweep](https://github.com/AARROWdev/twinsweep) | Windows | Yes | Finds the files of a folder that exist elsewhere, and deletes carefully. One folder at a time, and does not list the files that have no copy |
| [KeepOne](https://github.com/selvent12/KeepOne) | Windows | Yes | Protects chosen folders. Shows what exists twice, not what is missing |
| [dupeGuru](https://github.com/arsenetar/dupeguru) | Windows, Linux, macOS | Yes | Finds identical folders. Shows what exists twice, not what is missing |
| [Krokiet / Czkawka](https://github.com/qarmin/czkawka) | Windows, Linux, macOS | Yes | Protects reference folders. Shows what exists twice, not what is missing |
| [AllDup](https://alldup.de/en/) | Windows | No | Can list the files that have no duplicate, but the results are files, not folders |
| [TreeSize](https://www.jam-software.com/treesize) | Windows | No | Finds identical folders and files without duplicates, in separate searches. A folder whose files are scattered is not recognized |
| [Beyond Compare](https://www.scootersoftware.com) | Windows, Linux, macOS | No | Can ignore the folder structure, but then pairs files by name: a renamed file is not found |
| [Double Commander](https://doublecmd.sourceforge.io) | Windows, Linux, macOS | Yes | A file manager. Its search for duplicates gives groups of files, not folders |
| [rmlint](https://github.com/sahib/rmlint) | Linux, macOS | Yes | Finds identical folders, whatever the file names, and unique files. Command line only |
| [hashdeep](https://github.com/jessek/hashdeep) | Windows, Linux, macOS | Yes | Can list the files that are missing from a known set. Command line only, and no answer by folder |

*Checked on December 25, 2026, from the documentation of each tool. If something is wrong or has
changed, please open an issue.*

## Command line

```sh
sleektwin-cli check "Phone backup" --reference "Photos"
```

It lists the folders that are safe to delete, then the files that exist nowhere else. It only reads
files, and never changes or deletes one. `--reference` can be repeated, and `--help` shows the other
options.

`--ignore "*.tmp"` leaves out a name, a path or a pattern. The answer says how many files were ignored. The
folders of the system and of the programs are skipped, unless you add `--system`.

The next check is much faster, because files that have not changed are not read again. `--no-cache`
reads everything again.

## Documentation

- [Decisions](docs/decisions.md): how SleekTwin should behave, and why.
- [Plan](docs/plan.md): the steps up to the first version, how changes are made, and how to publish a version.
- [Mockup](docs/mockup): the design of the interface.

## Build from source

You need [Rust](https://rustup.rs). The right version is installed on the first build.

On Debian or Ubuntu, install these libraries first:

```sh
sudo apt install build-essential pkg-config libfontconfig-dev libwayland-dev libxkbcommon-x11-dev libx11-xcb-dev libxcb1-dev
```

Then:

```sh
cargo run --release --bin sleektwin        # the app
cargo run --release --bin sleektwin-cli -- --help
```

## License

**In short:** you can use, change and share SleekTwin. If you share a modified version, publish its
source code under the same license, and give it another name and logo.

Full text: [GPL-3.0](LICENSE), with [one condition](NOTICE) about the name and logo.
