//! Copying a target file so the copy is the file its metadata signs.
//!
//! A file can change between the moment it is hashed and the moment it is copied (a build still
//! writing the installer, a sync tool, a package damaged on disk after signing). The copy is
//! therefore made beside its destination under a hidden name no one can guess, created with
//! `create_new` (it never opens a file or a link planted there), hashed while it is written,
//! and checked against the length and SHA-256 its target gives. Only a copy that matches is
//! renamed into place ([`Staged::place`]); one that does not is removed and refused.

use crate::Error;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tough::schema::Target;

/// Bytes read at a time: an installer is hashed as it streams, never held whole.
const CHUNK: usize = 64 * 1024;

/// A checked copy waiting beside its destination. Dropped without being placed, it is removed.
#[derive(Debug)]
pub(crate) struct Staged {
    tmp: PathBuf,
    dest: PathBuf,
    placed: bool,
}

impl Staged {
    /// Renames the copy over its destination: a reader of the folder sees the old file or the
    /// new one, never half of it.
    pub(crate) async fn place(mut self) -> Result<(), Error> {
        tokio::fs::rename(&self.tmp, &self.dest)
            .await
            .map_err(Error::io(&self.dest))?;
        self.placed = true;
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.placed {
            // Best effort, and quick: one unlink of a file this run made.
            let _ = std::fs::remove_file(&self.tmp);
        }
    }
}

/// Copies `source` beside `dest` and checks the copy against `target`'s length and SHA-256,
/// refusing it (and removing it) when it differs. `name` is the target's name, for the message.
pub(crate) async fn stage(
    source: &Path,
    dest: &Path,
    name: &str,
    target: &Target,
) -> Result<Staged, Error> {
    let (source, dest, name) = (source.to_owned(), dest.to_owned(), name.to_owned());
    let (length, sha256) = (target.length, target.hashes.sha256.to_vec());
    tokio::task::spawn_blocking(move || stage_blocking(&source, dest, &name, length, &sha256))
        .await
        .map_err(|e| Error::Invalid(format!("Copying a target was interrupted: {e}")))?
}

fn stage_blocking(
    source: &Path,
    dest: PathBuf,
    name: &str,
    length: u64,
    sha256: &[u8],
) -> Result<Staged, Error> {
    let dir = dest
        .parent()
        .ok_or_else(|| Error::Invalid(format!("{} has no folder.", dest.display())))?;
    std::fs::create_dir_all(dir).map_err(Error::io(dir))?;
    let file_name = dest
        .file_name()
        .ok_or_else(|| Error::Invalid(format!("{} has no file name.", dest.display())))?
        .to_string_lossy();
    let tmp = dir.join(format!(".{file_name}.{}.tmp", random_suffix()?));
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(Error::io(&tmp))?;
    // From here on the copy is removed with `staged` if anything fails.
    let staged = Staged {
        tmp: tmp.clone(),
        dest,
        placed: false,
    };
    let mut input = std::fs::File::open(source).map_err(Error::io(source))?;
    let mut digest = aws_lc_rs::digest::Context::new(&aws_lc_rs::digest::SHA256);
    let mut copied = 0u64;
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = input.read(&mut buf).map_err(Error::io(source))?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(Error::io(&tmp))?;
        copied += n as u64;
    }
    out.sync_all().map_err(Error::io(&tmp))?;
    drop(out);
    if copied != length || digest.finish().as_ref() != sha256 {
        return Err(Error::Tuf(format!(
            "{name} does not match its signed metadata: {} changed after it was hashed.",
            source.display()
        )));
    }
    Ok(staged)
}

/// Sixteen hex digits from the system's random source.
pub(crate) fn random_suffix() -> Result<String, Error> {
    let mut bytes = [0u8; 8];
    aws_lc_rs::rand::fill(&mut bytes)
        .map_err(|_| Error::Invalid("The system's random source failed.".into()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Channel, Record};
    use crate::repo::target_from_bytes;

    fn record() -> Record {
        Record::new(Channel::Stable)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[tokio::test]
    async fn a_matching_copy_is_placed_and_leaves_nothing_beside() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        std::fs::write(&source, b"signed bytes").unwrap();
        let target = target_from_bytes(b"signed bytes", &record());
        let dest = dir.path().join("out").join("pkg.zip");
        let staged = stage(&source, &dest, "pkg.zip", &target).await.unwrap();
        assert!(!dest.exists());
        staged.place().await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"signed bytes");
        assert_eq!(names(&dir.path().join("out")), ["pkg.zip"]);
    }

    #[tokio::test]
    async fn a_source_that_changed_is_refused_and_its_copy_removed() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        std::fs::write(&source, b"changed bytes").unwrap();
        let target = target_from_bytes(b"signed bytes", &record());
        let out = dir.path().join("out");
        let err = stage(&source, &out.join("pkg.zip"), "pkg.zip", &target)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("does not match"), "{err}");
        assert!(names(&out).is_empty());
    }

    #[tokio::test]
    async fn a_copy_dropped_unplaced_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        std::fs::write(&source, b"signed bytes").unwrap();
        let target = target_from_bytes(b"signed bytes", &record());
        let out = dir.path().join("out");
        drop(stage(&source, &out.join("pkg.zip"), "pkg.zip", &target).await);
        assert!(names(&out).is_empty());
    }
}
