# SleekTwin

**Can I delete this folder?**

SleekTwin will answer that question. Give it a folder you would like to delete, such as an old phone
backup, and the folders where your files are sorted. It checks that every file already exists there,
by content, whatever its name or location.

It will also find duplicates: files and folders that exist more than once.

> [!NOTE]
> SleekTwin is at the very beginning: the app opens an empty window, and there is no release yet.

## What the first version will do

- **Missing files**: tell you, folder by folder, what is safe to delete and what exists nowhere else.
- **Duplicates**: show every copy of a file or folder, and always keep at least one.
- **Several folders at once** on each side, on any drive your computer can see.
- **No guessing**: a file is only called safe to delete once its whole content has been compared.
- **Careful deletion**: files go to the Recycle Bin, after a last check.

It runs on Windows and Linux.

## Documentation

- [Decisions](docs/decisions.md): how SleekTwin should behave, and why.
- [Plan](docs/plan.md): the steps up to the first version, and how changes are made.
- [Mockup](docs/mockup): the design of the interface.

## Build from source

You need [Rust](https://rustup.rs). The right version is installed on the first build.

On Debian or Ubuntu, install these libraries first:

```sh
sudo apt install build-essential pkg-config libfontconfig-dev libwayland-dev libxkbcommon-x11-dev libx11-xcb-dev libxcb1-dev
```

Then:

```sh
cargo run --release
```

## License

[GPL-3.0](LICENSE)
