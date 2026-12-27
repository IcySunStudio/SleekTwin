use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// The command, with a cache that is not the one of the user who runs the tests.
fn sleektwin(cache: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sleektwin-cli"));
    command
        .env("LOCALAPPDATA", cache)
        .env("XDG_CACHE_HOME", cache);
    command
}

/// Runs a check, and returns the exit code and what was printed.
fn check(cleanup: &Path, reference: &Path, options: &[&str]) -> (i32, String) {
    let output = sleektwin(&cleanup.with_file_name("cache"))
        .arg("check")
        .arg(cleanup)
        .arg("--reference")
        .arg(reference)
        .args(options)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code().unwrap(), text)
}

#[test]
fn the_exit_code_gives_the_answer() {
    let disk = tempfile::tempdir().unwrap();
    let (phone, photos) = (disk.path().join("phone"), disk.path().join("photos"));
    fs::create_dir_all(phone.join("trip")).unwrap();
    fs::create_dir_all(&photos).unwrap();

    let (code, text) = check(&phone, &photos, &[]);
    assert_eq!(code, 3, "{text}");

    fs::write(phone.join("trip/a.jpg"), "photo A").unwrap();
    fs::write(photos.join("renamed.jpg"), "photo A").unwrap();
    let (code, text) = check(&phone, &photos, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("Safe to delete"), "{text}");

    fs::write(phone.join("b.jpg"), "only here").unwrap();
    let (code, text) = check(&phone, &photos, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.starts_with("Keep: 1 file missing"), "{text}");
    assert!(text.contains("b.jpg  (9 bytes)"), "{text}");

    let (code, _) = check(&phone, &disk.path().join("nowhere"), &[]);
    assert_eq!(code, 2);
}

#[test]
fn the_answer_survives_when_the_output_is_cut() {
    let disk = tempfile::tempdir().unwrap();
    let (phone, photos) = (disk.path().join("phone"), disk.path().join("photos"));
    fs::create_dir(&phone).unwrap();
    fs::create_dir(&photos).unwrap();
    fs::write(phone.join("a.jpg"), "only here").unwrap();

    // Closed before anything is printed, as `head` does once it has enough lines.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = sleektwin(&disk.path().join("cache"))
        .arg("check")
        .arg(&phone)
        .arg("--reference")
        .arg(&photos)
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert_eq!(errors, "");
}

#[test]
fn the_cache_is_used_unless_refused() {
    let disk = tempfile::tempdir().unwrap();
    let (phone, photos) = (disk.path().join("phone"), disk.path().join("photos"));
    for folder in [&phone, &photos] {
        fs::create_dir(folder).unwrap();
        fs::write(folder.join("a.jpg"), "photo").unwrap();
    }
    // A file that has just changed is never kept in the cache.
    std::thread::sleep(std::time::Duration::from_millis(3200));

    let (_, text) = check(&phone, &photos, &["--no-cache"]);
    assert!(text.contains("Read       10 bytes\n"), "{text}");
    assert!(!disk.path().join("cache").exists());

    check(&phone, &photos, &[]);
    let (code, text) = check(&phone, &photos, &[]);
    assert_eq!(code, 0);
    let known = "Read       0 bytes, and 10 bytes already known from an earlier check\n";
    assert!(text.contains(known), "{text}");

    let (_, text) = check(&phone, &photos, &["--no-cache"]);
    assert!(text.contains("Read       10 bytes\n"), "{text}");
}

#[test]
fn the_answer_says_what_was_ignored() {
    let disk = tempfile::tempdir().unwrap();
    let (phone, photos) = (disk.path().join("phone"), disk.path().join("photos"));
    for folder in [&phone, &photos] {
        fs::create_dir(folder).unwrap();
        fs::write(folder.join("a.jpg"), "photo").unwrap();
    }
    fs::write(phone.join("Thumbs.db"), "thumbnails").unwrap();
    fs::write(phone.join("b.tmp"), "draft").unwrap();
    let (code, _) = check(&phone, &photos, &[]);
    assert_eq!(code, 1);

    let (code, text) = check(&phone, &photos, &["--ignore", "*.tmp", "--ignore", "typo"]);
    assert_eq!(code, 0);
    for line in [
        "Safe to delete, except for 1 ignored file (not checked).\n",
        "Cleanup    1 file, 5 bytes, 1 ignored, 1 system leftover\n",
        "  Thumbs.db  (1 file, 10 bytes, made by Windows)\n",
        "  *.tmp  (1 file, 5 bytes)\n",
        "  typo  (0 files, 0 bytes)\n",
    ] {
        assert!(text.contains(line), "{line}{text}");
    }

    let (code, _) = check(&phone, &photos, &["--ignore", "*"]);
    assert_eq!(code, 2);
}

#[test]
fn the_answer_says_to_keep_a_reference_inside_cleanup() {
    let disk = tempfile::tempdir().unwrap();
    let (drive, photos) = (disk.path().join("drive"), disk.path().join("drive/photos"));
    fs::create_dir_all(&photos).unwrap();
    fs::write(drive.join("a.jpg"), "photo").unwrap();
    fs::write(photos.join("a.jpg"), "photo").unwrap();
    let (code, _) = check(&drive, &photos, &[]);
    assert_eq!(code, 2);

    let (code, text) = check(&drive, &photos, &["--ignore", "photos"]);
    assert_eq!(code, 0);
    let start = "Safe to delete, except for 1 ignored file (not checked).\nKeep ";
    assert!(text.starts_with(start), "{text}");
    assert!(text.contains("photos: it is your Reference.\n"), "{text}");

    let (_, text) = check(&photos, &drive, &[]);
    assert!(!text.contains("your Reference"), "{text}");
}

#[test]
fn system_folders_are_only_checked_when_asked() {
    let disk = tempfile::tempdir().unwrap();
    // Every drive has one.
    let system = match cfg!(windows) {
        true => "System Volume Information",
        false => "lost+found",
    };
    let [cleanup, reference] = ["cleanup", "reference"].map(|name| disk.path().join(name));
    fs::create_dir_all(cleanup.join(system)).unwrap();
    fs::create_dir(&reference).unwrap();
    fs::write(cleanup.join("a.jpg"), "photo").unwrap();
    fs::write(reference.join("a.jpg"), "photo").unwrap();
    fs::write(cleanup.join(system).join("b.jpg"), "only here").unwrap();
    let (code, text) = check(&cleanup, &reference, &["--no-cache"]);
    let start = "Safe to delete, except for 1 system folder (not checked).\n";
    assert!(code == 0 && text.starts_with(start), "{text}");
    let (code, text) = check(&cleanup, &reference, &["--no-cache", "--system"]);
    assert!(
        code == 1 && text.starts_with("Keep: 1 file missing."),
        "{text}"
    );
}
