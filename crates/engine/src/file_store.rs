//! A directory of files named by the SHA-256 of their content.
//!
//! Identical attachments share one file, and a file's name proves what it holds. A
//! file only becomes visible under its final name once it is complete and durable:
//!
//! 1. the bytes are written to a temporary file in `tmp/` while being hashed,
//! 2. the temporary file is flushed to disk (`fsync`),
//! 3. it is renamed to `objects/<first two hex digits>/<hash>`, and
//! 4. the directory is flushed, after which the caller records the file in the
//!    database.
//!
//! A crash before step 3 leaves only a temporary file, which [`FileStore::open`]
//! deletes. A crash after step 3 and before the database row leaves a file nothing
//! refers to, which [`FileStore::sweep`] deletes. Neither is ever visible as an
//! attachment. All calls block: run them on a blocking thread.
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

const OBJECTS: &str = "objects";
const TEMPORARY: &str = "tmp";
/// Bytes read and written at a time, so a large file never sits in memory.
const CHUNK: usize = 64 * 1024;

/// A file in the store: its content hash (64 lower-case hex digits) and size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredFile {
    pub(crate) hash: String,
    pub(crate) size: u64,
}

/// Why a file could not be stored or read.
#[derive(Debug)]
pub(crate) enum FileError {
    /// The content is larger than the limit given.
    TooLarge,
    /// The disk refused (full, read-only, missing) or the source could not be read.
    /// The cause is dropped: it may name a path.
    Io,
}

impl From<io::Error> for FileError {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}

/// What a sweep removed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Swept {
    /// Files in the store that no database row refers to.
    pub(crate) orphans: u32,
}

pub(crate) struct FileStore {
    root: PathBuf,
}

impl FileStore {
    /// Opens the store at `root`, creating it, and removes what interrupted writes
    /// left in `tmp/`.
    pub(crate) fn open(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root.join(OBJECTS))?;
        let temporary = root.join(TEMPORARY);
        fs::create_dir_all(&temporary)?;
        sync_directory(root)?;
        if let Some(parent) = root
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            sync_directory(parent)?;
        }
        for entry in fs::read_dir(&temporary)? {
            let entry = entry?;
            // Best effort: a leftover that cannot be deleted is only disk space,
            // and it is never visible as an attachment.
            let _ = fs::remove_file(entry.path());
        }
        Ok(Self {
            root: root.to_path_buf(),
        })
    }

    /// Where the file with `hash` lives, whether or not it exists.
    pub(crate) fn path_of(&self, hash: &str) -> PathBuf {
        self.root
            .join(OBJECTS)
            .join(hash.get(..2).unwrap_or("__"))
            .join(hash)
    }

    /// Stores what `source` yields, at most `limit` bytes. A file with the same
    /// content is kept as it is and shared.
    pub(crate) fn publish(
        &self,
        mut source: impl Read,
        limit: u64,
    ) -> Result<StoredFile, FileError> {
        let (temporary, path) = self.create_temporary()?;
        let outcome = self.write_and_publish(&mut source, limit, temporary, &path);
        if outcome.is_err() {
            let _ = fs::remove_file(&path);
        }
        outcome
    }

    fn write_and_publish(
        &self,
        source: &mut impl Read,
        limit: u64,
        mut temporary: File,
        path: &Path,
    ) -> Result<StoredFile, FileError> {
        let size = stream(source, &mut temporary, limit)?;
        // The bytes are durable before the file gets its final name.
        temporary.sync_all()?;
        drop(temporary);
        let hash = size.hash.clone();
        let target = self.path_of(&hash);
        let directory = target
            .parent()
            .ok_or_else(|| io::Error::other("no parent"))?;
        fs::create_dir_all(directory)?;
        if self.open_verified(&hash, size.bytes).is_some() {
            fs::remove_file(path)?;
        } else {
            fs::rename(path, &target)?;
        }
        sync_directory(directory)?;
        sync_directory(&self.root.join(OBJECTS))?;
        Ok(StoredFile {
            hash,
            size: size.bytes,
        })
    }

    fn create_temporary(&self) -> io::Result<(File, PathBuf)> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "{}-{}.part",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = self.root.join(TEMPORARY).join(name);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok((file, path))
    }

    /// Opens a stored file for reading.
    pub(crate) fn open_file(&self, hash: &str) -> io::Result<File> {
        File::open(self.path_of(hash))
    }

    pub(crate) fn open_verified(&self, hash: &str, size: u64) -> Option<File> {
        let mut file = self.open_file(hash).ok()?;
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() || metadata.len() != size {
            return None;
        }
        let verified = stream(&mut file, &mut io::sink(), size).ok()?;
        if verified.bytes != size || verified.hash != hash {
            return None;
        }
        file.rewind().ok()?;
        Some(file)
    }

    /// Whether the file exists with exactly `size` bytes. A file with another size
    /// is damaged and counts as missing.
    pub(crate) fn is_intact(&self, hash: &str, size: u64) -> bool {
        fs::metadata(self.path_of(hash)).is_ok_and(|meta| meta.is_file() && meta.len() == size)
    }

    /// Deletes a file. A file that is already gone is a success.
    pub(crate) fn remove(&self, hash: &str) -> io::Result<()> {
        match fs::remove_file(self.path_of(hash)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Deletes every file whose hash is not in `known`, and temporary files.
    pub(crate) fn sweep(&self, known: &HashSet<String>) -> io::Result<Swept> {
        let mut swept = Swept::default();
        for directory in fs::read_dir(self.root.join(OBJECTS))? {
            let directory = directory?;
            if !directory.file_type()?.is_dir() {
                continue;
            }
            for entry in fs::read_dir(directory.path())? {
                let entry = entry?;
                let name = entry.file_name();
                let hash = name.to_str().unwrap_or_default();
                if !known.contains(hash) && fs::remove_file(entry.path()).is_ok() {
                    swept.orphans += 1;
                }
            }
        }
        for entry in fs::read_dir(self.root.join(TEMPORARY))? {
            let _ = fs::remove_file(entry?.path());
        }
        Ok(swept)
    }

    /// The hashes of every file in the store, for tests and diagnostics.
    #[cfg(test)]
    pub(crate) fn hashes(&self) -> io::Result<HashSet<String>> {
        let mut hashes = HashSet::new();
        for directory in fs::read_dir(self.root.join(OBJECTS))? {
            for entry in fs::read_dir(directory?.path())? {
                if let Some(name) = entry?.file_name().to_str() {
                    hashes.insert(name.to_owned());
                }
            }
        }
        Ok(hashes)
    }
}

/// What copying a stream produced.
struct Streamed {
    hash: String,
    bytes: u64,
}

/// Copies `source` to `sink` in chunks, hashing as it goes, and fails when more than
/// `limit` bytes arrive.
fn stream(
    source: &mut impl Read,
    sink: &mut impl Write,
    limit: u64,
) -> Result<Streamed, FileError> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; CHUNK];
    let mut bytes = 0_u64;
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        bytes = bytes.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        if bytes > limit {
            return Err(FileError::TooLarge);
        }
        hasher.update(&buffer[..read]);
        sink.write_all(&buffer[..read])?;
    }
    sink.flush()?;
    Ok(Streamed {
        hash: hex(&hasher.finalize()),
        bytes,
    })
}

/// Verifies content after a caller has read a protected file into memory.
pub(crate) fn has_content_hash(bytes: &[u8], expected: &str) -> bool {
    hex(&Sha256::digest(bytes)) == expected
}

fn hex(digest: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// Flushes a directory so a rename in it survives a crash. Windows does not
/// support opening a directory through std's ordinary file handle.
fn sync_directory(directory: &Path) -> io::Result<()> {
    match File::open(directory) {
        Ok(handle) => handle.sync_all().or_else(|error| {
            if error.kind() == io::ErrorKind::InvalidInput {
                Ok(())
            } else {
                Err(error)
            }
        }),
        Err(error) if cfg!(windows) && error.kind() == io::ErrorKind::PermissionDenied => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use super::*;

    /// A uniquely named directory removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "hotkey-files-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn the_hash_is_the_known_sha256_of_the_content() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let stored = store.publish(&b"abc"[..], 100).expect("publish");
        assert_eq!(stored.hash, ABC);
        assert_eq!(stored.size, 3);
        let mut content = Vec::new();
        store
            .open_file(ABC)
            .expect("open")
            .read_to_end(&mut content)
            .expect("read");
        assert_eq!(content, b"abc");
    }

    #[test]
    fn identical_content_is_one_file_and_nothing_is_left_in_tmp() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let first = store.publish(&b"abc"[..], 100).expect("first");
        let second = store.publish(&b"abc"[..], 100).expect("second");
        assert_eq!(first, second);
        assert_eq!(store.hashes().expect("hashes").len(), 1);
        assert_eq!(
            fs::read_dir(scratch.0.join(TEMPORARY))
                .expect("tmp")
                .count(),
            0
        );
    }

    #[test]
    fn publishing_repairs_same_size_corruption() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let stored = store.publish(&b"abc"[..], 100).expect("publish");
        fs::write(store.path_of(&stored.hash), b"xyz").expect("corrupt");

        assert!(store.open_verified(&stored.hash, stored.size).is_none());
        assert_eq!(store.publish(&b"abc"[..], 100).expect("repair"), stored);

        let mut bytes = Vec::new();
        store
            .open_verified(&stored.hash, stored.size)
            .expect("verified file")
            .read_to_end(&mut bytes)
            .expect("read");
        assert_eq!(bytes, b"abc");
    }

    #[test]
    fn a_large_file_streams_in_chunks_and_hashes_every_byte() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let content: Vec<u8> = (0..3 * CHUNK + 17).map(|n| (n % 251) as u8).collect();
        let stored = store.publish(&content[..], u64::MAX).expect("publish");
        let mut expected = Sha256::new();
        expected.update(&content);
        assert_eq!(stored.hash, hex(&expected.finalize()));
        assert_eq!(stored.size, content.len() as u64);
        assert!(store.is_intact(&stored.hash, stored.size));
    }

    #[test]
    fn content_over_the_limit_is_refused_and_leaves_nothing() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let outcome = store.publish(&vec![1_u8; 1000][..], 999);
        assert!(matches!(outcome, Err(FileError::TooLarge)));
        assert!(store.hashes().expect("hashes").is_empty());
        assert_eq!(
            fs::read_dir(scratch.0.join(TEMPORARY))
                .expect("tmp")
                .count(),
            0
        );
    }

    /// A source that fails after some bytes, like a disk or a connection that
    /// gives out halfway through.
    struct FailsAfter(usize);

    impl Read for FailsAfter {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0 == 0 {
                return Err(io::Error::other("source failed"));
            }
            let count = self.0.min(buffer.len()).min(10);
            buffer[..count].fill(7);
            self.0 -= count;
            Ok(count)
        }
    }

    #[test]
    fn an_interrupted_write_leaves_no_visible_file() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let outcome = store.publish(FailsAfter(35), u64::MAX);
        assert!(matches!(outcome, Err(FileError::Io)));
        assert!(store.hashes().expect("hashes").is_empty());
        assert_eq!(
            fs::read_dir(scratch.0.join(TEMPORARY))
                .expect("tmp")
                .count(),
            0
        );
    }

    /// A sink that runs out of room, like a full disk.
    struct Full(usize);

    impl Write for Full {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            if buffer.len() > self.0 {
                return Err(io::Error::from(io::ErrorKind::StorageFull));
            }
            self.0 -= buffer.len();
            Ok(buffer.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_full_disk_is_an_error_not_a_short_file() {
        let outcome = stream(&mut &vec![9_u8; 5000][..], &mut Full(1000), u64::MAX);
        assert!(matches!(outcome, Err(FileError::Io)));
    }

    #[test]
    fn opening_removes_what_an_interrupted_write_left_in_tmp() {
        let scratch = Scratch::new();
        FileStore::open(&scratch.0).expect("open");
        fs::write(scratch.0.join(TEMPORARY).join("1-1.part"), b"half").expect("leftover");
        FileStore::open(&scratch.0).expect("reopen");
        assert_eq!(
            fs::read_dir(scratch.0.join(TEMPORARY))
                .expect("tmp")
                .count(),
            0
        );
    }

    #[test]
    fn a_sweep_keeps_known_files_and_removes_orphans() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let kept = store.publish(&b"abc"[..], 100).expect("kept");
        let orphan = store.publish(&b"orphan"[..], 100).expect("orphan");
        let known: HashSet<String> = std::iter::once(kept.hash.clone()).collect();

        let swept = store.sweep(&known).expect("sweep");

        assert_eq!(swept, Swept { orphans: 1 });
        assert!(store.is_intact(&kept.hash, kept.size));
        assert!(!store.is_intact(&orphan.hash, orphan.size));
    }

    #[test]
    fn a_file_with_the_wrong_size_is_not_intact_and_removal_is_idempotent() {
        let scratch = Scratch::new();
        let store = FileStore::open(&scratch.0).expect("open");
        let stored = store.publish(&b"abc"[..], 100).expect("publish");
        assert!(!store.is_intact(&stored.hash, stored.size + 1));
        store.remove(&stored.hash).expect("remove");
        store.remove(&stored.hash).expect("remove again");
        assert!(!store.is_intact(&stored.hash, stored.size));
    }
}
