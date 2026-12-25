use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// Runs a check, and returns the exit code and what was printed.
fn check(cleanup: &Path, reference: &Path) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sleektwin-cli"))
        .arg("check")
        .arg(cleanup)
        .arg("--reference")
        .arg(reference)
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

    let (code, text) = check(&phone, &photos);
    assert_eq!(code, 3, "{text}");

    fs::write(phone.join("trip/a.jpg"), "photo A").unwrap();
    fs::write(photos.join("renamed.jpg"), "photo A").unwrap();
    let (code, text) = check(&phone, &photos);
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("Safe to delete"), "{text}");

    fs::write(phone.join("b.jpg"), "only here").unwrap();
    let (code, text) = check(&phone, &photos);
    assert_eq!(code, 1, "{text}");
    assert!(text.starts_with("Keep: 1 file missing"), "{text}");
    assert!(text.contains("b.jpg  (9 bytes)"), "{text}");

    let (code, _) = check(&phone, &disk.path().join("nowhere"));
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
    let output = Command::new(env!("CARGO_BIN_EXE_sleektwin-cli"))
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
