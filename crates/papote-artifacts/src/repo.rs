//! The repository folder, its keys, and signing a change with `tough`'s editor.
//!
//! Every change goes the same way: load the repository through `tough`'s client (so the
//! metadata read is verified against `metadata/1.root.json`, following the chain of rotated
//! roots `2.root.json`, `3.root.json`… to the newest), hand the full new list of targets to the
//! editor opened on that newest root, bump the targets, snapshot and timestamp versions, sign
//! with the keys given, and only then copy the new files and write the metadata. A failed
//! signature writes nothing.
//!
//! Expiry is not enforced on load: the publisher must be able to `refresh` a repository whose
//! timestamp has lapsed. Clients do enforce it.

use crate::Error;
use crate::atomic::write_atomic;
use crate::record::{Channel, Record};
use crate::staged::stage;
use jiff::{SignedDuration, Timestamp};
use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use tough::editor::RepositoryEditor;
use tough::editor::signed::SignedRepository;
use tough::key_source::{KeySource, LocalKeySource};
use tough::schema::{Hashes, Target};
use tough::sign::Sign;
use tough::{ExpirationEnforcement, Repository, RepositoryLoader, TargetName};
use url::Url;

/// How long each role's signature lasts, in days. The timestamp and snapshot are re-signed by
/// `refresh`; the targets by every change; the root by `init` and `rotate-root`
/// ([`crate::ops_rotate`]).
pub mod expiry {
    /// The root role.
    pub const ROOT_DAYS: i64 = 3 * 365;
    /// The targets role.
    pub const TARGETS_DAYS: i64 = 365;
    /// The snapshot role.
    pub const SNAPSHOT_DAYS: i64 = 30;
    /// The timestamp role: the shortest, as it bounds how long a host can serve a frozen copy
    /// (one that hides a newer release or a yank) before every reader refuses it. A week asks
    /// the publisher to `refresh` weekly; the reader's state ([`crate::trust`]) already refuses
    /// a copy older than one it has seen.
    pub const TIMESTAMP_DAYS: i64 = 7;
}

/// The trusted root's file, the one shipped with Papote as its trust anchor.
pub const ROOT_FILE: &str = "1.root.json";

/// A repository folder.
#[derive(Debug, Clone)]
pub struct Repo {
    dir: PathBuf,
}

/// The targets after a change, and the files to copy or write into `targets/` for the new
/// ones.
#[derive(Debug, Default)]
pub struct Change {
    /// Every target, by name, as it should be.
    pub targets: BTreeMap<String, Target>,
    /// New files: the source and its target name.
    pub copies: Vec<(PathBuf, String)>,
    /// New files made here (a server image's record): the content and its target name.
    pub writes: Vec<(Vec<u8>, String)>,
}

impl Change {
    /// Every target of `repository` as it is, and no new file: where every change starts.
    pub fn keeping(repository: &Repository) -> Change {
        Change {
            targets: Repo::targets_of(repository),
            copies: Vec::new(),
            writes: Vec::new(),
        }
    }
}

/// Signing keys read from the paths given.
pub struct Keys {
    sources: Vec<Box<dyn KeySource>>,
}

impl Repo {
    /// The repository at `dir` (made absolute; it need not exist yet).
    pub fn at(dir: &Path) -> Result<Self, Error> {
        let dir = std::path::absolute(dir).map_err(Error::io(dir))?;
        Ok(Repo { dir })
    }

    /// The repository's folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `metadata/`.
    pub fn metadata_dir(&self) -> PathBuf {
        self.dir.join("metadata")
    }

    /// `targets/`.
    pub fn targets_dir(&self) -> PathBuf {
        self.dir.join("targets")
    }

    /// `metadata/1.root.json`.
    pub fn root_path(&self) -> PathBuf {
        self.metadata_dir().join(ROOT_FILE)
    }

    /// `metadata/<version>.root.json`: a root of the chain, the name `tough` reads and writes.
    pub fn root_version_path(&self, version: NonZeroU64) -> PathBuf {
        self.metadata_dir().join(format!("{version}.root.json"))
    }

    /// The file of a target.
    pub fn target_file(&self, name: &str) -> PathBuf {
        name.split('/')
            .fold(self.targets_dir(), |path, part| path.join(part))
    }

    /// `updater/<channel>/latest.json`.
    pub fn feed_file(&self, channel: Channel) -> PathBuf {
        self.dir
            .join("updater")
            .join(channel.as_str())
            .join("latest.json")
    }

    /// Loads and verifies the repository.
    pub async fn load(&self) -> Result<Repository, Error> {
        let root_path = self.root_path();
        let root = tokio::fs::read(&root_path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::Invalid(format!(
                    "{} is not a release repository (no metadata/{ROOT_FILE}); \
                     make one with `papote-publish init`.",
                    self.dir.display()
                ))
            } else {
                Error::io(&root_path)(e)
            }
        })?;
        self.load_with(&root, ExpirationEnforcement::Unsafe, None)
            .await
    }

    /// Loads and verifies the repository as a client does: from a root the reader trusts
    /// (not necessarily the folder's own `1.root.json`, which comes with the copy), with
    /// expiry enforced, and against the reader's `state` folder ([`crate::trust`]): the last
    /// timestamp and snapshot trusted are kept there, so an older copy is refused as a
    /// rollback. The folder is made when missing.
    pub async fn load_trusted(&self, root: &[u8], state: &Path) -> Result<Repository, Error> {
        let state = crate::trust::state_for(state, root);
        tokio::fs::create_dir_all(&state)
            .await
            .map_err(Error::io(&state))?;
        self.load_with(root, ExpirationEnforcement::Safe, Some(state))
            .await
    }

    async fn load_with(
        &self,
        root: &[u8],
        expiry: ExpirationEnforcement,
        state: Option<PathBuf>,
    ) -> Result<Repository, Error> {
        let mut loader = RepositoryLoader::new(
            &root,
            dir_url(&self.metadata_dir())?,
            dir_url(&self.targets_dir())?,
        )
        .expiration_enforcement(expiry);
        if let Some(state) = state {
            loader = loader.datastore(state);
        }
        loader
            .load()
            .await
            .map_err(Error::tuf("Loading the repository failed"))
    }

    /// The content of target `name`, checked against the length and SHA-256 its signed
    /// metadata gives, so a file changed on disk is never read as signed.
    pub async fn read_verified(&self, name: &str, target: &Target) -> Result<Vec<u8>, Error> {
        let path = self.target_file(name);
        let bytes = tokio::fs::read(&path).await.map_err(Error::io(&path))?;
        let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &bytes);
        if bytes.len() as u64 != target.length || sum.as_ref() != target.hashes.sha256.as_ref() {
            return Err(Error::Tuf(format!(
                "{name} does not match its signed metadata: it was changed after signing."
            )));
        }
        Ok(bytes)
    }

    /// Every target of a loaded repository, by name.
    pub fn targets_of(repository: &Repository) -> BTreeMap<String, Target> {
        repository
            .targets()
            .signed
            .targets
            .iter()
            .map(|(name, target)| (name.raw().to_string(), target.clone()))
            .collect()
    }

    /// Signs `change` over `repository` with `keys`, copies the new files (checked against
    /// their signed hashes), writes the metadata (atomically). Returns the new targets version.
    /// The roles are signed under the newest root of the chain, the one `repository` was
    /// verified to: after a rotation the first root's keys no longer sign anything.
    pub async fn commit(
        &self,
        repository: Repository,
        change: Change,
        keys: &Keys,
    ) -> Result<u64, Error> {
        let root = self.root_version_path(repository.root().signed.version);
        self.commit_under(&root, repository, change, keys).await
    }

    /// [`Repo::commit`] under the root in the file `root`, which the editor reads and the
    /// metadata written carries as `<its version>.root.json`: the newest root for a change, a
    /// new one, not yet in `metadata/`, for a rotation ([`crate::ops_rotate`]). Nothing is
    /// written when a signature fails, the new root included.
    pub(crate) async fn commit_under(
        &self,
        root: &Path,
        repository: Repository,
        change: Change,
        keys: &Keys,
    ) -> Result<u64, Error> {
        let next = |v: NonZeroU64| {
            v.checked_add(1)
                .ok_or_else(|| Error::Invalid("A metadata version overflowed.".into()))
        };
        let targets_version = next(repository.targets().signed.version)?;
        let snapshot_version = next(repository.snapshot().signed.version)?;
        let timestamp_version = next(repository.timestamp().signed.version)?;

        // Each new file is copied beside its place and checked against the hash about to be
        // signed: a source that changed since it was hashed fails the change, and nothing is
        // signed or written.
        let mut staged = Vec::with_capacity(change.copies.len());
        for (source, name) in &change.copies {
            let target = change_target(&change.targets, name)?;
            staged.push(stage(source, &self.target_file(name), name, target).await?);
        }

        let mut editor = RepositoryEditor::from_repo(root, repository)
            .await
            .map_err(Error::tuf("Opening the repository for editing failed"))?;
        editor
            .clear_targets()
            .map_err(Error::tuf("Editing the targets failed"))?;
        for (name, target) in change.targets {
            editor
                .add_target(name.as_str(), target)
                .map_err(Error::tuf("Adding a target failed"))?;
        }
        editor
            .targets_version(targets_version)
            .map_err(Error::tuf("Setting the targets version failed"))?
            .targets_expires(in_days(expiry::TARGETS_DAYS)?)
            .map_err(Error::tuf("Setting the targets expiry failed"))?
            .snapshot_version(snapshot_version)
            .snapshot_expires(in_days(expiry::SNAPSHOT_DAYS)?)
            .timestamp_version(timestamp_version)
            .timestamp_expires(in_days(expiry::TIMESTAMP_DAYS)?);
        let signed = editor.sign(&keys.sources).await.map_err(Error::tuf(
            "Signing failed (give the keys of the targets, snapshot and timestamp roles with --key)",
        ))?;

        for copy in staged {
            copy.place().await?;
        }
        for (bytes, name) in &change.writes {
            let dest = self.target_file(name);
            create_parent(&dest).await?;
            tokio::fs::write(&dest, bytes)
                .await
                .map_err(Error::io(&dest))?;
        }
        self.write_metadata(&signed).await?;
        Ok(targets_version.get())
    }

    /// Writes the signed metadata, each file replaced atomically ([`write_atomic`]): a reader
    /// of the folder (the release server, a folder source) never sees half a file. `tough`
    /// writes in place, so it writes into a scratch folder first; the files are then moved in
    /// `tough`'s order, the root first and the timestamp last, so the timestamp never names a
    /// snapshot not yet there.
    async fn write_metadata(&self, signed: &SignedRepository) -> Result<(), Error> {
        let scratch = tempfile::tempdir().map_err(Error::io(std::env::temp_dir()))?;
        signed
            .write(scratch.path())
            .await
            .map_err(Error::tuf("Writing the metadata failed"))?;
        let mut names = Vec::new();
        let mut entries = tokio::fs::read_dir(scratch.path())
            .await
            .map_err(Error::io(scratch.path()))?;
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(Error::io(scratch.path()))?
        {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
        names.sort_by_key(|name| metadata_order(name));
        let meta = self.metadata_dir();
        for name in names {
            let from = scratch.path().join(&name);
            let bytes = tokio::fs::read(&from).await.map_err(Error::io(&from))?;
            write_atomic(&meta, &name, bytes).await?;
        }
        Ok(())
    }

    /// Refuses a key kept inside the repository folder: the folder is published. Inside is
    /// judged on the real paths (`..`, links, letter case on Windows), not the text.
    pub async fn check_key_outside(&self, key: &Path) -> Result<(), Error> {
        if crate::paths::is_inside(key, &self.dir).await? {
            return Err(Error::Invalid(format!(
                "{} is inside the repository folder, which is published: keep keys elsewhere.",
                key.display()
            )));
        }
        Ok(())
    }
}

impl Keys {
    /// Reads and checks the keys at `paths` (Ed25519 or ECDSA P-256 PKCS#8 DER, or RSA PEM, as
    /// `tough` accepts). Keys inside the repository folder are refused.
    pub async fn read(repo: &Repo, paths: &[PathBuf]) -> Result<Keys, Error> {
        if paths.is_empty() {
            return Err(Error::Invalid(
                "Give the signing keys with --key <path>.".into(),
            ));
        }
        let mut sources: Vec<Box<dyn KeySource>> = Vec::new();
        for path in paths {
            let (source, _) = signing_key(repo, path).await?;
            sources.push(Box::new(source));
        }
        Ok(Keys { sources })
    }

    /// The key sources, for `tough`.
    pub fn sources(&self) -> &[Box<dyn KeySource>] {
        &self.sources
    }
}

/// Reads the key at `path`, refusing one kept inside the repository folder or that `tough`
/// cannot sign with: its source, for the editor, and its signer, for its public key.
pub async fn signing_key(
    repo: &Repo,
    path: &Path,
) -> Result<(LocalKeySource, Box<dyn Sign>), Error> {
    repo.check_key_outside(path).await?;
    let source = LocalKeySource {
        path: path.to_path_buf(),
    };
    let sign = source.as_sign().await.map_err(|e| {
        Error::Invalid(format!(
            "{} is not a key papote-publish can use ({e}). Keys are Ed25519 or ECDSA \
             P-256 in PKCS#8 DER, or RSA in PEM.",
            path.display()
        ))
    })?;
    Ok((source, sign))
}

/// Makes the folder `path` goes in, and the folders above it.
pub async fn create_parent(path: &Path) -> Result<(), Error> {
    match path.parent() {
        Some(dir) => tokio::fs::create_dir_all(dir).await.map_err(Error::io(dir)),
        None => Ok(()),
    }
}

/// A target built from a file, with Papote's record.
pub async fn target_from(path: &Path, record: &Record) -> Result<Target, Error> {
    let mut target = Target::from_path(path)
        .await
        .map_err(|e| Error::Tuf(format!("{} could not be read: {e}", path.display())))?;
    record.write(&mut target.custom);
    Ok(target)
}

/// A target made from `bytes` (a file written by papote-publish itself), with Papote's
/// record.
pub fn target_from_bytes(bytes: &[u8], record: &Record) -> Target {
    let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    let mut target = Target {
        length: bytes.len() as u64,
        hashes: Hashes {
            sha256: sum.as_ref().to_vec().into(),
            _extra: HashMap::new(),
        },
        custom: HashMap::new(),
        _extra: HashMap::new(),
    };
    record.write(&mut target.custom);
    target
}

/// Whether `name` is a valid TUF target name.
pub fn check_target_name(name: &str) -> Result<(), Error> {
    TargetName::new(name)
        .map(|_| ())
        .map_err(|e| Error::Invalid(format!("{name:?} cannot be a target name: {e}")))
}

/// Now plus `days`.
pub fn in_days(days: i64) -> Result<Timestamp, Error> {
    Timestamp::now()
        .checked_add(SignedDuration::from_hours(days * 24))
        .map_err(|e| Error::Invalid(format!("An expiry date could not be computed: {e}")))
}

/// Now, to the second, in RFC 3339.
pub fn now_rfc3339() -> String {
    Timestamp::from_second(Timestamp::now().as_second())
        .map(|t| t.to_string())
        .unwrap_or_else(|_| Timestamp::now().to_string())
}

/// Where a metadata file goes in the order of writing: what it names must be there first.
fn metadata_order(name: &str) -> u8 {
    match name {
        n if n.ends_with("root.json") => 0,
        "snapshot.json" => 2,
        "timestamp.json" => 3,
        _ => 1,
    }
}

/// The target `name` of a change, which every new file must have.
fn change_target<'a>(
    targets: &'a BTreeMap<String, Target>,
    name: &str,
) -> Result<&'a Target, Error> {
    targets
        .get(name)
        .ok_or_else(|| Error::Invalid(format!("{name} is copied but not listed as a target.")))
}

/// A folder as a `file://` URL ending in `/`, as the loader joins file names onto it.
fn dir_url(dir: &Path) -> Result<Url, Error> {
    Url::from_directory_path(dir)
        .map_err(|()| Error::Invalid(format!("{} cannot be read as a folder URL.", dir.display())))
}
