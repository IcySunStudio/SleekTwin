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
| 5. First release | Version and licenses in the app (done), report when the app fails (done), then the app alone, installer, icon in the Linux menu, screenshots |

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

## Dependencies

`Cargo.lock` is not edited by hand. When a `Cargo.toml` changes on a branch, the
`Update Cargo.lock` job commits the new version to that branch.

GitHub does not start the checks for a commit made by a job, so push the change to `Cargo.toml`
first, wait for that commit, then push the rest.
