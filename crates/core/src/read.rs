//! Reads files and computes the fingerprint (BLAKE3) of their content, several at the same time.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError};

use crate::cache::{Cache, SAVE_EVERY};
use crate::identity::{Identity, Stamp, identify};
use crate::list::Found;
use crate::{Error, Phase, Progress};

pub type Hash = [u8; 32];

/// Two files that differ usually differ in these first or last bytes.
const END: u64 = 64 * 1024;
const BUFFER: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The start and the end. For a small file, that is everything.
    Ends,
    Whole,
}

impl Part {
    /// Whether reading this part of a file of this size reads all of it.
    pub fn is_whole(self, size: u64) -> bool {
        self == Part::Whole || size <= 2 * END
    }

    pub fn bytes(self, size: u64) -> u64 {
        if self.is_whole(size) { size } else { 2 * END }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Content {
    pub hash: Hash,
    pub identity: Identity,
    /// The hash comes from the cache, the file was not read again.
    pub cached: bool,
    /// The dates would show any later change, so the hash can be kept in the cache.
    pub settled: bool,
}

/// Reads the files that are not in the cache, and returns the results in the same order. A file that
/// cannot be read, or that changes while it is read, gives the reason instead.
pub fn read_all(
    files: &[&Found],
    part: Part,
    threads: usize,
    cache: &mut Cache,
    progress: &Progress,
) -> Result<Vec<Result<Content, String>>, Error> {
    let phase = match part {
        Part::Ends => Phase::Comparing,
        Part::Whole => Phase::Confirming,
    };
    let bytes = files.iter().map(|f| part.bytes(f.size)).sum();
    progress.start(phase, files.len() as u64, bytes);

    let mut known = Vec::with_capacity(files.len());
    for file in files {
        progress.stop_if_cancelled()?;
        known.push(cache.get(&file.path, part));
    }

    // First those that were read before: it is quick, and the time left is then the one of real reading.
    // One at a time is for hard disks: follow the folders, so that the disk head moves less. Otherwise
    // start with the largest, so that a long video does not finish alone.
    let mut order: Vec<usize> = (0..files.len()).collect();
    if threads > 1 {
        order.sort_by_key(|&i| {
            let bytes = part.bytes(files[i].size);
            (known[i].is_none(), std::cmp::Reverse(bytes))
        });
    } else {
        order.sort_by_key(|&i| (known[i].is_none(), &files[i].path));
    }

    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel();
    let mut contents: Vec<_> = (0..files.len())
        .map(|_| Err("not read".to_string()))
        .collect();
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, files.len().max(1)) {
            let (sender, order, next, known) = (sender.clone(), &order, &next, &known);
            scope.spawn(move || {
                let mut buffer = vec![0; BUFFER];
                while let Some(&i) = order.get(next.fetch_add(1, Relaxed)) {
                    let content = read(files[i], part, known[i], &mut buffer, progress);
                    if progress.is_cancelled() {
                        break;
                    }
                    progress.files_done.fetch_add(1, Relaxed);
                    let _ = sender.send((i, content.map_err(|e| e.to_string())));
                }
            });
        }
        drop(sender);
        loop {
            match receiver.recv_timeout(SAVE_EVERY) {
                Ok((i, content)) => {
                    if let Ok(content) = &content
                        && !content.cached
                    {
                        cache.add(&files[i].path, part, content);
                    }
                    contents[i] = content;
                }
                // A large file is being read.
                Err(RecvTimeoutError::Timeout) => cache.save_if_due(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    // Also after a cancelled check, so that the next one goes on from there.
    cache.save();
    progress.stop_if_cancelled()?;
    Ok(contents)
}

fn read(
    found: &Found,
    part: Part,
    known: Option<(Stamp, Hash)>,
    buffer: &mut [u8],
    progress: &Progress,
) -> io::Result<Content> {
    let changed = || io::Error::other("changed during the check");
    if found.online_only {
        return Err(io::Error::other("only online, not downloaded"));
    }
    let mut file = File::open(&found.path)?;
    let identity = identify(&file)?;
    if identity.stamp.size != found.size {
        return Err(changed());
    }
    let settled = identity.stamp.is_settled();
    if let Some((stamp, hash)) = known
        && stamp == identity.stamp
    {
        let bytes = part.bytes(found.size);
        progress.bytes_cached.fetch_add(bytes, Relaxed);
        progress.bytes_done.fetch_add(bytes, Relaxed);
        return Ok(Content {
            hash,
            identity,
            cached: true,
            settled,
        });
    }

    let mut hasher = blake3::Hasher::new();
    let mut read = 0;
    let mut feed = |file: &mut File, limit: u64| -> io::Result<()> {
        let mut file = file.take(limit);
        loop {
            if progress.is_cancelled() {
                return Err(io::Error::other("cancelled"));
            }
            let n = match file.read(buffer) {
                Ok(0) => return Ok(()),
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            hasher.update(&buffer[..n]);
            read += n as u64;
            progress.bytes_done.fetch_add(n as u64, Relaxed);
        }
    };
    if part.is_whole(found.size) {
        feed(&mut file, u64::MAX)?;
    } else {
        feed(&mut file, END)?;
        file.seek(SeekFrom::Start(found.size - END))?;
        feed(&mut file, END)?;
    }

    if read != part.bytes(found.size) || identify(&file)?.stamp != identity.stamp {
        return Err(changed());
    }
    Ok(Content {
        hash: *hasher.finalize().as_bytes(),
        identity,
        cached: false,
        settled,
    })
}
