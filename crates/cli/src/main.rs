use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use sleektwin_core::{
    Answer, Options, Phase, Progress, Report, Status, Totals, check, display_path,
};

/// Can I delete this folder?
#[derive(Parser)]
#[command(name = "sleektwin-cli", version)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check that every file already exists elsewhere, whatever its name or folder
    ///
    /// Files are compared by content. Nothing is ever changed or deleted.
    #[command(
        after_help = "Exit codes: 0 = safe to delete, 1 = files are missing, 2 = error, 3 = can't tell"
    )]
    Check(CheckArgs),
}

#[derive(clap::Args)]
struct CheckArgs {
    /// The folders you would like to delete
    #[arg(required = true, value_name = "CLEANUP")]
    cleanup: Vec<PathBuf>,

    /// A folder where the files should already be. Can be repeated
    #[arg(short, long, required = true, value_name = "FOLDER")]
    reference: Vec<PathBuf>,

    /// How many files to read at the same time. Use 1 for a hard disk
    #[arg(short, long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..=256))]
    threads: Option<u16>,

    /// Show the full lists
    #[arg(short, long)]
    all: bool,
}

fn main() -> ExitCode {
    let Command::Check(args) = Args::parse().command;
    let cores = std::thread::available_parallelism().map_or(4, usize::from);
    let options = Options {
        cleanup: args.cleanup,
        reference: args.reference,
        threads: args.threads.map_or(cores.min(16), usize::from),
    };
    match with_progress(|progress| check(&options, progress)) {
        Ok(report) => {
            print(&report, args.all);
            ExitCode::from(match report.totals().answer() {
                Answer::Safe => 0,
                Answer::Keep => 1,
                Answer::CantTell | Answer::Nothing => 3,
            })
        }
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::from(2)
        }
    }
}

/// Shows the progress on one line while `work` runs, unless the output goes to a file.
fn with_progress<T>(work: impl FnOnce(&Progress) -> T) -> T {
    let progress = Progress::default();
    std::thread::scope(|scope| {
        let (done, finished) = mpsc::channel::<()>();
        if std::io::stderr().is_terminal() {
            let progress = &progress;
            scope.spawn(move || {
                let wait = Duration::from_millis(100);
                while finished.recv_timeout(wait) == Err(mpsc::RecvTimeoutError::Timeout) {
                    // Spaces erase the previous line: older Windows consoles know no other way.
                    eprint!("\r{:<78}", progress_line(progress));
                    let _ = std::io::stderr().flush();
                }
                eprint!("\r{:<78}\r", "");
            });
        }
        let result = work(&progress);
        drop(done);
        result
    })
}

fn progress_line(progress: &Progress) -> String {
    let step = match progress.phase() {
        Phase::Listing => {
            let found = progress.files_found.load(Relaxed);
            return format!("Listing files: {}", number(found));
        }
        Phase::Comparing => "Comparing files",
        Phase::Confirming => "Reading in full what looks identical",
    };
    let done = progress.files_done.load(Relaxed);
    let total = progress.files_total.load(Relaxed);
    let bytes = size(progress.bytes_done.load(Relaxed));
    let all_bytes = size(progress.bytes_total.load(Relaxed));
    format!(
        "{step}: {} of {}, {bytes} of {all_bytes}",
        number(done),
        number(total)
    )
}

fn print(report: &Report, all: bool) {
    let totals = report.totals();
    match totals.answer() {
        Answer::Safe => println!("Safe to delete: every file also exists in Reference."),
        Answer::Keep => println!("Keep: {} missing.", files(totals.missing)),
        Answer::CantTell => println!(
            "Can't tell: {} could not be compared.",
            files(totals.cant_tell)
        ),
        Answer::Nothing => println!("Nothing to check: there is no file in Cleanup."),
    }
    println!();
    println!("Cleanup    {}", contents(&totals));
    println!("Reference  {}", files(report.reference_files));

    // When everything is safe, the first line already says it.
    if totals.answer() != Answer::Safe {
        let folders = report.safe_folders().into_iter();
        section(
            "Safe to delete",
            folders.map(|(path, t)| format!("{}  ({})", display_path(path), contents(&t))),
            all,
        );
    }
    section(
        "Missing",
        report.files.iter().filter_map(|file| {
            let path = display_path(&file.path);
            match &file.status {
                Status::Missing => Some(format!("{path}  ({})", size(file.size))),
                Status::SameFile(other) => {
                    let other = display_path(other);
                    Some(format!("{path}  (this very file, not a copy: {other})"))
                }
                _ => None,
            }
        }),
        all,
    );
    section(
        "Can't tell",
        report.files.iter().filter_map(|file| match &file.status {
            Status::CantTell(why) => Some(format!("{}  ({why})", display_path(&file.path))),
            _ => None,
        }),
        all,
    );
    section(
        "Not read in Reference",
        report
            .reference_problems
            .iter()
            .map(|p| format!("{}  ({})", display_path(&p.path), p.reason)),
        all,
    );
}

fn section(title: &str, lines: impl Iterator<Item = String>, all: bool) {
    const SHOWN: usize = 20;
    let mut count = 0;
    for line in lines {
        if count == 0 {
            println!("\n{title}");
        }
        count += 1;
        if all || count <= SHOWN {
            println!("  {line}");
        }
    }
    if !all && count > SHOWN {
        println!("  and {} more, shown with --all", count - SHOWN);
    }
}

fn contents(totals: &Totals) -> String {
    format!("{}, {}", files(totals.files), size(totals.bytes))
}

fn files(count: usize) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{} file{s}", number(count as u64))
}

fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "bytes";
    for larger in ["KB", "MB", "GB", "TB"] {
        if value < 1000.0 {
            break;
        }
        value /= 1000.0;
        unit = larger;
    }
    if unit == "bytes" {
        format!("{bytes} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_sizes_are_easy_to_read() {
        assert_eq!(number(0), "0");
        assert_eq!(number(999), "999");
        assert_eq!(number(48_211), "48,211");
        assert_eq!(number(1_000_000), "1,000,000");
        assert_eq!(size(999), "999 bytes");
        assert_eq!(size(4_200_000), "4.2 MB");
        assert_eq!(files(1), "1 file");
    }
}
