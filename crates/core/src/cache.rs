//! Remembers the fingerprint of the files already read, so that the next check only reads what changed.
//!
//! The cache only saves time. When it cannot be used, files are read again and the check goes on.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};

use crate::identity::Stamp;
use crate::read::{Content, Hash, Part};

/// To increase when the table, the fingerprint or the size of `Part::Ends` changes: the cache then
/// starts again from nothing.
const VERSION: i64 = 1;

/// How often new fingerprints are written to the disk. A crash loses no more than that.
pub const SAVE_EVERY: Duration = Duration::from_secs(1);

pub struct Cache {
    file: PathBuf,
    /// Missing when there is no cache, or when it stopped working.
    db: Option<Connection>,
    /// Not written to the disk yet.
    waiting: Vec<(Box<[u8]>, Part, Stamp, Hash)>,
    saved: Instant,
    /// Why the cache could not be used.
    pub problem: Option<String>,
}

/// Where the cache is kept, unless the user chooses otherwise.
pub fn cache_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        return Some(local.join("SleekTwin"));
    }
    let chosen = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from);
    let caches = match chosen.filter(|folder| folder.is_absolute()) {
        Some(folder) => folder,
        None => std::env::home_dir()?.join(".cache"),
    };
    Some(caches.join("sleektwin"))
}

impl Cache {
    pub fn open(folder: Option<&Path>) -> Cache {
        let mut cache = Cache {
            file: folder.unwrap_or(Path::new("")).join("cache.db"),
            db: None,
            waiting: Vec::new(),
            saved: Instant::now(),
            problem: None,
        };
        let Some(folder) = folder else {
            return cache;
        };
        if let Err(error) = create_private(folder) {
            cache.problem = Some(error.to_string());
            return cache;
        }
        let db = connect(&cache.file).or_else(|error| {
            if !is_damaged(&error) {
                return Err(error);
            }
            cache.delete();
            connect(&cache.file)
        });
        match db {
            Ok(db) => cache.db = Some(db),
            Err(error) => cache.problem = Some(error.to_string()),
        }
        cache
    }

    /// The fingerprint kept for this file. It is only right if the file still has the same stamp.
    pub fn get(&mut self, path: &Path, part: Part) -> Option<(Stamp, Hash)> {
        let query = match part {
            Part::Ends => "SELECT size, modified, changed, ends FROM files WHERE path = ?1",
            Part::Whole => "SELECT size, modified, changed, whole FROM files WHERE path = ?1",
        };
        self.with_db(|db| {
            let mut query = db.prepare_cached(query)?;
            let found = query.query_row([key(path)], |row| {
                let stamp = Stamp {
                    size: row.get::<_, i64>(0)? as u64,
                    modified: row.get(1)?,
                    changed: row.get(2)?,
                };
                let hash: Option<Hash> = row.get(3)?;
                Ok(hash.map(|hash| (stamp, hash)))
            });
            found.optional()
        })??
    }

    pub fn add(&mut self, path: &Path, part: Part, content: &Content) {
        if self.db.is_none() || !content.settled {
            return;
        }
        let stamp = content.identity.stamp;
        self.waiting
            .push((key(path).into(), part, stamp, content.hash));
        self.save_if_due();
    }

    pub fn save_if_due(&mut self) {
        if self.saved.elapsed() >= SAVE_EVERY {
            self.save();
        }
    }

    pub fn save(&mut self) {
        self.saved = Instant::now();
        let waiting = std::mem::take(&mut self.waiting);
        if waiting.is_empty() {
            return;
        }
        self.with_db(|db| {
            change(db, |changes| {
                // What is known of the other part stays right only if the file has not changed.
                let mut add = changes.prepare_cached(
                    "INSERT INTO files (path, size, modified, changed, ends, whole)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (path) DO UPDATE SET
                         ends = iif((size, modified, changed) = (?2, ?3, ?4), ifnull(?5, ends), ?5),
                         whole = iif((size, modified, changed) = (?2, ?3, ?4), ifnull(?6, whole), ?6),
                         size = ?2, modified = ?3, changed = ?4",
                )?;
                for (path, part, stamp, hash) in &waiting {
                    let ends = (*part == Part::Ends).then_some(hash);
                    let whole = (*part == Part::Whole).then_some(hash);
                    let size = stamp.size as i64;
                    add.execute(params![
                        path,
                        size,
                        stamp.modified,
                        stamp.changed,
                        ends,
                        whole
                    ])?;
                }
                Ok(())
            })
        });
    }

    /// Forgets the files of these folders that are no longer there.
    pub fn forget_all_but<'a>(
        &mut self,
        there: impl Iterator<Item = &'a Path>,
        folders: &[PathBuf],
    ) {
        if self.db.is_none() {
            return;
        }
        let there: HashSet<&[u8]> = there.map(key).collect();
        self.with_db(|db| {
            let mut gone: Vec<Vec<u8>> = Vec::new();
            for folder in folders {
                let (from, to) = inside_of(folder);
                let mut inside =
                    db.prepare_cached("SELECT path FROM files WHERE path >= ?1 AND path < ?2")?;
                let mut paths = inside.query([from, to])?;
                while let Some(row) = paths.next()? {
                    let path = row.get_ref(0)?.as_blob()?;
                    if !there.contains(path) {
                        gone.push(path.to_vec());
                    }
                }
            }
            if gone.is_empty() {
                return Ok(());
            }
            change(db, |changes| {
                let mut forget = changes.prepare("DELETE FROM files WHERE path = ?1")?;
                gone.iter()
                    .try_for_each(|path| forget.execute([path]).map(drop))
            })
        });
    }

    /// Stops using the cache at the first error, and keeps the reason.
    fn with_db<T>(
        &mut self,
        work: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
    ) -> Option<T> {
        match work(self.db.as_mut()?) {
            Ok(value) => Some(value),
            Err(error) => {
                self.db = None;
                if is_damaged(&error) {
                    self.delete();
                }
                self.problem = Some(error.to_string());
                None
            }
        }
    }

    fn delete(&self) {
        let _ = fs::remove_file(&self.file);
        let _ = fs::remove_file(self.file.with_extension("db-journal"));
    }
}

fn connect(file: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(file)?;
    // Another check may be saving at the same time.
    db.busy_timeout(Duration::from_secs(5))?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != VERSION {
        db.execute_batch(&format!(
            "BEGIN IMMEDIATE;
             DROP TABLE IF EXISTS files;
             CREATE TABLE files (
                 path     BLOB PRIMARY KEY,
                 size     INTEGER NOT NULL,
                 modified INTEGER NOT NULL,
                 changed  INTEGER NOT NULL,
                 ends     BLOB,
                 whole    BLOB
             ) WITHOUT ROWID;
             PRAGMA user_version = {VERSION};
             COMMIT;"
        ))?;
    }
    Ok(db)
}

/// Writes everything or nothing. Waits first if another check is writing.
fn change(
    db: &mut Connection,
    work: impl FnOnce(&Transaction) -> rusqlite::Result<()>,
) -> rusqlite::Result<()> {
    let changes = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    work(&changes)?;
    changes.commit()
}

fn is_damaged(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

/// The cache lists the names of personal files, so other users of the computer cannot open it.
fn create_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(folder)
}

/// Paths are kept as bytes, because a file name is not always valid text.
fn key(path: &Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

/// The first and last possible keys of the files inside a folder.
fn inside_of(folder: &Path) -> (Vec<u8>, Vec<u8>) {
    let separator = MAIN_SEPARATOR as u8;
    let mut from = key(folder).to_vec();
    if from.last() != Some(&separator) {
        from.push(separator);
    }
    let mut to = from.clone();
    *to.last_mut().unwrap() += 1;
    (from, to)
}
