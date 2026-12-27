use std::io::{self, BufWriter, ErrorKind, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use sleektwin_core::text::{files, number, several, size};
use sleektwin_core::{
    Answer, FileResult, Options, Phase, Progress, Report, Rule, Status, Totals, cache_folder,
    check, display_path,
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
        after_help = "Exit codes: 0 = safe to delete, apart from ignored files, 1 = files are missing, 2 = error, 3 = can't tell"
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

    /// Leave out a name, a path or a pattern. Can be repeated
    ///
    /// Put patterns in quotes: --ignore "*.tmp". Thumbs.db, desktop.ini and .DS_Store are always
    /// ignored, and so are the folders of the system.
    #[arg(short, long, value_name = "RULE", value_parser = Rule::new)]
    ignore: Vec<Rule>,

    /// Check the folders of the system and of the programs too
    #[arg(long)]
    system: bool,

    /// How many files to read at the same time. Use 1 for a hard disk
    #[arg(short, long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..=256))]
    threads: Option<u16>,

    /// Read every file again, even if it has not changed since the last check
    #[arg(long)]
    no_cache: bool,

    /// Show the full lists
    #[arg(short, long)]
    all: bool,
}

fn main() -> ExitCode {
    let Command::Check(args) = Args::parse().command;
    let cores = std::thread::available_parallelism().map_or(4, usize::from);
    let system = if args.system {
        Vec::new()
    } else {
        Rule::system()
    };
    let options = Options {
        cleanup: args.cleanup,
        reference: args.reference,
        ignore: [Rule::leftovers(), args.ignore, system].concat(),
        threads: args.threads.map_or(cores.min(16), usize::from),
        duplicates: false,
        skip_hidden: false,
        cache: cache_folder().filter(|_| !args.no_cache),
    };
    match with_progress(|progress| check(&options, progress)) {
        Ok(report) => {
            if let Some(why) = &report.cache_problem {
                eprintln!("Warning: the cache cannot be used, files will be read again: {why}");
            }
            let mut out = BufWriter::new(io::stdout().lock());
            match print(&mut out, &report, args.all).and_then(|()| out.flush()) {
                // The reader has seen enough, for example `head`: the exit code still gives the answer.
                Err(error) if error.kind() != ErrorKind::BrokenPipe => {
                    eprintln!("Error: {error}");
                    return ExitCode::from(2);
                }
                _ => {}
            }
            ExitCode::from(match report.totals().answer() {
                Answer::Safe => 0,
                Answer::Keep => 1,
                Answer::CantTell | Answer::Unread | Answer::Nothing => 3,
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
        if io::stderr().is_terminal() {
            let progress = &progress;
            scope.spawn(move || {
                let wait = Duration::from_millis(100);
                while finished.recv_timeout(wait) == Err(mpsc::RecvTimeoutError::Timeout) {
                    // Spaces erase the previous line: older Windows consoles know no other way.
                    eprint!("\r{:<78}", progress_line(progress));
                    let _ = io::stderr().flush();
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

fn print(out: &mut impl Write, report: &Report, all: bool) -> io::Result<()> {
    let totals = report.totals();
    match totals.answer() {
        Answer::Safe if totals.is_partial() => {
            let mut parts = Vec::new();
            if totals.ignored > 0 {
                parts.push(several(totals.ignored, "ignored file"));
            }
            if totals.system > 0 {
                parts.push(several(totals.system, "system folder"));
            }
            let parts = parts.join(" and ");
            writeln!(out, "Safe to delete, except for {parts} (not checked).")
        }
        Answer::Safe if totals.files == 0 => {
            writeln!(out, "Safe to delete: there are only system leftovers.")
        }
        Answer::Safe if totals.leftovers > 0 => writeln!(
            out,
            "Safe to delete: every file also exists in Reference, apart from {}.",
            several(totals.leftovers, "system leftover")
        ),
        Answer::Safe => writeln!(out, "Safe to delete: every file also exists in Reference."),
        Answer::Keep => writeln!(out, "Keep: {} missing.", files(totals.missing)),
        Answer::CantTell => writeln!(
            out,
            "Can't tell: {} could not be compared.",
            files(totals.cant_tell)
        ),
        // Not after a whole check.
        Answer::Unread => writeln!(out, "Can't tell: {} not read.", files(totals.unread)),
        Answer::Nothing if totals.system > 0 => writeln!(
            out,
            "Can't tell: the folders of the system are not checked. Use --system to check them."
        ),
        Answer::Nothing if totals.ignored > 0 => {
            writeln!(
                out,
                "Can't tell: you chose to ignore everything in Cleanup."
            )
        }
        Answer::Nothing => writeln!(out, "Nothing to check: there is no file in Cleanup."),
    }?;
    for folder in report.reference_in_cleanup() {
        writeln!(out, "Keep {}: it is your Reference.", display_path(folder))?;
    }
    writeln!(out)?;
    writeln!(out, "Cleanup    {}", contents(&totals))?;
    writeln!(out, "Reference  {}", files(report.reference_files()))?;
    writeln!(out, "Read       {}", read(report))?;

    // When everything is safe, the first line already says it.
    if totals.answer() != Answer::Safe {
        let folders = report.safe_folders().into_iter();
        section(
            out,
            "Safe to delete",
            folders.map(|(path, t)| format!("{}  ({})", display_path(path), contents(&t))),
            all,
        )?;
    }
    section(
        out,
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
    )?;
    section(
        out,
        "Can't tell",
        report.files.iter().filter_map(|file| match &file.status {
            Status::CantTell(why) => Some(format!("{}  ({why})", display_path(&file.path))),
            _ => None,
        }),
        all,
    )?;
    section(
        out,
        "Not read in Reference",
        report
            .reference_problems
            .iter()
            .map(|p| format!("{}  ({})", display_path(&p.path), p.reason)),
        all,
    )?;
    let system = report.files.iter().filter_map(|file| match file.status {
        Status::System(_) => Some(display_path(&file.path)),
        _ => None,
    });
    if all {
        let of_rule = |file: &FileResult, rule: usize| {
            let rule = report.rules[rule].text();
            format!("{}  ({rule})", display_path(&file.path))
        };
        let leftovers = report.files.iter().filter_map(|file| match file.status {
            Status::Leftover(rule) => Some(of_rule(file, rule)),
            _ => None,
        });
        section(out, LEFTOVERS, leftovers, all)?;
        let ignored = report.files.iter().filter_map(|file| match file.status {
            Status::Ignored(rule) => Some(of_rule(file, rule)),
            _ => None,
        });
        section(out, IGNORED, ignored, all)?;
        return section(out, SYSTEM, system, all);
    }
    let rules = report.ignored().into_iter();
    let rules = rules.filter(|(rule, ..)| !rule.is_system());
    let (leftovers, ignored): (Vec<_>, Vec<_>) =
        rules.partition(|(rule, ..)| rule.made_by().is_some());
    let leftovers = leftovers.into_iter().filter(|(_, count, _)| *count > 0);
    let leftovers = leftovers.map(|(rule, count, bytes)| {
        let system = rule.made_by().unwrap_or_default();
        let (rule, count, bytes) = (rule.text(), files(count), size(bytes));
        format!("{rule}  ({count}, {bytes}, made by {system})")
    });
    section(out, LEFTOVERS, leftovers, all)?;
    // A rule that matches nothing is probably a typing mistake, so it is shown too.
    let ignored = ignored.into_iter().map(|(rule, count, bytes)| {
        format!("{}  ({}, {})", rule.text(), files(count), size(bytes))
    });
    section(out, IGNORED, ignored, all)?;
    section(out, SYSTEM, system, all)
}

const LEFTOVERS: &str = "System leftovers, they go with their folder";
const IGNORED: &str = "Ignored by you, not checked";
const SYSTEM: &str = "System folders, not checked";

fn section(
    out: &mut impl Write,
    title: &str,
    lines: impl Iterator<Item = String>,
    all: bool,
) -> io::Result<()> {
    const SHOWN: usize = 20;
    let mut count = 0;
    for line in lines {
        if count == 0 {
            writeln!(out, "\n{title}")?;
        }
        count += 1;
        if all || count <= SHOWN {
            writeln!(out, "  {line}")?;
        }
    }
    if !all && count > SHOWN {
        writeln!(
            out,
            "  and {} more, shown with --all",
            number((count - SHOWN) as u64)
        )?;
    }
    Ok(())
}

fn contents(totals: &Totals) -> String {
    let leftovers = several(totals.leftovers, "system leftover");
    if totals.files == 0 && !totals.is_partial() && totals.leftovers > 0 {
        return format!("only {leftovers}");
    }
    let mut parts = vec![files(totals.files), size(totals.bytes)];
    if totals.ignored > 0 {
        parts.push(format!("{} ignored", number(totals.ignored as u64)));
    }
    if totals.leftovers > 0 {
        parts.push(leftovers);
    }
    if totals.system > 0 {
        parts.push(several(totals.system, "system folder"));
    }
    parts.join(", ")
}

fn read(report: &Report) -> String {
    let now = size(report.bytes_read);
    match report.bytes_cached {
        0 => now,
        cached => format!(
            "{now}, and {} already known from an earlier check",
            size(cached)
        ),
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
