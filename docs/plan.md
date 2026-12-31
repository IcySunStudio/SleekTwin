# Plan

## Steps up to the first version

Each step is made of small pull requests. The order puts the engine first, and deletion last.

| Step | Pull requests |
|---|---|
| 0. Project (done) | Documentation, empty window, automatic checks |
| 1. Engine, with a command line (done) | Comparison, then the cache, then ignored files. Nothing can be deleted |
| 2. Missing files window (done) | Choosing folders and results, then preview of images, then answers that appear during the scan |
| 3. Duplicates (done) | Duplicates window, then the window for what is always ignored |
| 4. Actions (done) | CSV export (done), copy of missing files (done), deletion with checkboxes (done), deletion of one row at a time (done), automatic selection in Duplicates (done), drives without a Recycle Bin (done), warning for synced folders (done) |
| 5. First release (done) | Version and licenses in the app, report when the app fails, then the installer, the `.deb`, the notice of a new version, the button that prepares a version, and the pictures |

## How changes are made

- What changes on screen is first agreed on the mockup.
- One pull request per subject, and one per fix. Documentation and mockup changes come with the code they
  describe.
- The title and description are in English and say what it does, how to try it, and what is not
  included. They must make sense without reading the code.
- Checks must pass on Windows and Linux before merging. Pull requests are squashed.
- Every rule in [decisions.md](decisions.md) that protects files comes with tests. Deletion comes
  last and gets the most.
- When a decision changes, `decisions.md` changes in the same pull request.

## Publishing a version

1. If the number of the version in `Cargo.toml` is already published, change it in a pull request, and merge it.
2. Wait for the checks of `main`. They make the four files, and try them.
3. On GitHub, open **Actions**, then **Release**, and press **Run workflow**. It takes these four files and prepares a
   draft, that nobody else sees.
4. Open the draft on the page of the versions. Read the text, shorten the list of changes, and press **Publish
   release**. The apps that are already installed show it when they open, a day later at most.

The files of the checks are kept for 30 days. After that, run the checks of `main` again before step 3.

## Dependencies

`Cargo.lock` is not edited by hand. When a `Cargo.toml` changes on a branch, the
`Update Cargo.lock` job commits the new version to that branch.

GitHub does not start the checks for a commit made by a job, so push the change to `Cargo.toml`
first, wait for that commit, then push the rest.
