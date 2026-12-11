//! The partial refreshes: re-signing `timestamp.json` alone, or `snapshot.json` and
//! `timestamp.json`, with the keys of those roles only. They let a scheduled job on the
//! release server keep the repository fresh without the targets key (which signs plugins and
//! server images) or the root key being there; the full [`crate::ops::refresh`] stays the
//! publisher's own, run from where the targets key is kept.
//!
//! `tough`'s editor always rebuilds and re-signs targets, snapshot and timestamp, so it cannot
//! do this: the roles are signed here one by one with `SignedRole`, from the metadata as loaded
//! and verified, and every other file under `metadata/` is left byte-identical. That matters:
//! the timestamp names the snapshot by its hash and length, and the snapshot the targets by
//! version, so an untouched file stays valid under the new signature.

use crate::Error;
use crate::atomic::write_atomic;
use crate::repo::{Repo, expiry, in_days, signing_key};
use aws_lc_rs::rand::SystemRandom;
use jiff::Timestamp;
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::path::PathBuf;
use tough::Repository;
use tough::editor::signed::SignedRole;
use tough::key_source::KeySource;
use tough::schema::{Hashes, KeyHolder, Metafile, Role, RoleType, Root};

/// How far down a partial refresh re-signs. Each level re-signs the timestamp, as it must name
/// the snapshot it vouches for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// `timestamp.json` alone: the timestamp key only.
    Timestamp,
    /// `snapshot.json` and `timestamp.json`: the snapshot and timestamp keys.
    Snapshot,
}

impl Level {
    /// The roles this level signs, whose keys are the only ones accepted.
    fn roles(self) -> &'static [RoleType] {
        match self {
            Level::Timestamp => &[RoleType::Timestamp],
            Level::Snapshot => &[RoleType::Snapshot, RoleType::Timestamp],
        }
    }

    /// The `--only` value, for messages.
    fn name(self) -> &'static str {
        match self {
            Level::Timestamp => "timestamp",
            Level::Snapshot => "snapshot",
        }
    }
}

/// What a partial refresh signed.
#[derive(Debug, Clone)]
pub struct Refreshed {
    /// The snapshot version the new timestamp names (bumped by a snapshot refresh only).
    pub snapshot_version: u64,
    /// The new timestamp version.
    pub timestamp_version: u64,
    /// When the new timestamp expires.
    pub timestamp_expires: Timestamp,
    /// A role this refresh did not re-sign that expires before the new timestamp does: from
    /// then on clients refuse the repository whatever the timestamp says, so the log should
    /// say which refresh is due.
    pub lapses_first: Option<(RoleType, Timestamp)>,
}

/// Re-signs the metadata down to `level` with fresh expiry dates and bumped versions, with
/// the keys at `paths` only. The repository is loaded and verified against
/// `metadata/1.root.json` as for every change, the chain of rotated roots followed; a key
/// inside the repository folder, or one that is not a key of the roles `level` signs under the
/// newest root, is refused; and a role it would leave expired
/// (snapshot, targets, root) fails with the refresh that is needed instead.
pub async fn refresh_partial(
    repo: &Repo,
    level: Level,
    paths: &[PathBuf],
) -> Result<Refreshed, Error> {
    let repository = repo.load().await?;
    let root = repository.root().signed.clone();
    let keys = role_keys(repo, &root, level, paths).await?;
    let now = Timestamp::now();
    check_not_expired(&repository, level, now)?;

    let holder = KeyHolder::Root(root);
    let rng = SystemRandom::new();
    let mut timestamp = repository.timestamp().signed.clone();
    timestamp.version = next(timestamp.version)?;
    timestamp.expires = in_days(expiry::TIMESTAMP_DAYS)?;

    let mut snapshot = repository.snapshot().signed.clone();
    let signed_snapshot = if level == Level::Snapshot {
        snapshot.version = next(snapshot.version)?;
        snapshot.expires = in_days(expiry::SNAPSHOT_DAYS)?;
        let signed = SignedRole::new(snapshot.clone(), &holder, &keys, &rng)
            .await
            .map_err(sign_error(level, RoleType::Snapshot))?;
        timestamp
            .meta
            .insert("snapshot.json".to_owned(), metafile(&signed));
        Some(signed)
    } else {
        None
    };
    let signed_timestamp = SignedRole::new(timestamp.clone(), &holder, &keys, &rng)
        .await
        .map_err(sign_error(level, RoleType::Timestamp))?;

    // The snapshot first: the new timestamp names it, the old one never does once replaced.
    let meta = repo.metadata_dir();
    // Each file is replaced atomically: the server serves this folder while the job runs.
    if let Some(signed) = &signed_snapshot {
        write_atomic(&meta, "snapshot.json", signed.buffer().clone()).await?;
    }
    write_atomic(&meta, "timestamp.json", signed_timestamp.buffer().clone()).await?;

    let targets_expires = repository.targets().signed.expires;
    let lapses_first = [
        (RoleType::Snapshot, snapshot.expires),
        (RoleType::Targets, targets_expires),
    ]
    .into_iter()
    .filter(|(_, expires)| *expires < timestamp.expires)
    .min_by_key(|(_, expires)| *expires);
    Ok(Refreshed {
        snapshot_version: snapshot.version.get(),
        timestamp_version: timestamp.version.get(),
        timestamp_expires: timestamp.expires,
        lapses_first,
    })
}

/// Reads the keys at `paths`, refusing one inside the repository folder, one the root does not
/// list, or one that holds none of the roles `level` signs: a server job given the targets
/// key by mistake should fail, not carry it.
async fn role_keys(
    repo: &Repo,
    root: &Root,
    level: Level,
    paths: &[PathBuf],
) -> Result<Vec<Box<dyn KeySource>>, Error> {
    if paths.is_empty() {
        return Err(Error::Invalid(format!(
            "Give the {} with --key <path>.",
            keys_wanted(level)
        )));
    }
    let mut sources: Vec<Box<dyn KeySource>> = Vec::new();
    for path in paths {
        let (source, sign) = signing_key(repo, path).await?;
        let Some(id) = root.key_id(sign.as_ref()) else {
            return Err(Error::Invalid(format!(
                "{} is not a key of this repository (its root lists no such key).",
                path.display()
            )));
        };
        let holds = |role: &RoleType| {
            root.roles
                .get(role)
                .is_some_and(|keys| keys.keyids.contains(&id))
        };
        if !level.roles().iter().any(holds) {
            let roles: Vec<String> = [RoleType::Root, RoleType::Targets, RoleType::Snapshot]
                .iter()
                .filter(|r| holds(r))
                .map(|r| r.to_string())
                .collect();
            return Err(Error::Invalid(format!(
                "{} is the {} key, not {}: `refresh --only {}` signs with the {} only.",
                path.display(),
                roles.join(" and "),
                level_roles_text(level),
                level.name(),
                keys_wanted(level),
            )));
        }
        sources.push(Box::new(source));
    }
    Ok(sources)
}

/// Fails when a role this level does not re-sign has expired: clients would refuse the
/// repository whatever the new timestamp says, so the message names the refresh needed.
fn check_not_expired(repository: &Repository, level: Level, now: Timestamp) -> Result<(), Error> {
    let root = repository.root().signed.expires;
    if root < now {
        return Err(Error::Invalid(format!(
            "root.json expired on {root}: no refresh mends that; the repository needs a new \
             root: run `papote-publish rotate-root` with the root key (see Keys: rotation and \
             loss)."
        )));
    }
    let targets = repository.targets().signed.expires;
    if targets < now {
        return Err(Error::Invalid(format!(
            "targets.json expired on {targets}: a {} refresh cannot mend that. Run the full \
             `papote-publish refresh` with the targets, snapshot and timestamp keys.",
            level.name()
        )));
    }
    let snapshot = repository.snapshot().signed.expires;
    if level == Level::Timestamp && snapshot < now {
        return Err(Error::Invalid(format!(
            "snapshot.json expired on {snapshot}: a timestamp refresh cannot mend that. Run \
             `papote-publish refresh --only snapshot` with the snapshot and timestamp keys, or \
             the full `papote-publish refresh`."
        )));
    }
    Ok(())
}

/// The timestamp's entry for a newly signed snapshot, as `tough`'s editor writes it.
fn metafile<R: Role>(signed: &SignedRole<R>) -> Metafile {
    Metafile {
        hashes: Some(Hashes {
            sha256: signed.sha256().to_vec().into(),
            _extra: HashMap::new(),
        }),
        length: Some(*signed.length()),
        version: signed.signed().signed.version(),
        _extra: HashMap::new(),
    }
}

/// The next metadata version.
fn next(version: NonZeroU64) -> Result<NonZeroU64, Error> {
    version
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("A metadata version overflowed.".into()))
}

/// A signing failure of `role`: most often its key was not given.
fn sign_error(level: Level, role: RoleType) -> impl FnOnce(tough::error::Error) -> Error {
    move |e| {
        Error::Tuf(format!(
            "Signing {role}.json failed (give the {} with --key): {e}",
            keys_wanted(level)
        ))
    }
}

/// The keys a level needs, for messages.
fn keys_wanted(level: Level) -> &'static str {
    match level {
        Level::Timestamp => "timestamp key",
        Level::Snapshot => "snapshot and timestamp keys",
    }
}

/// The roles a level signs, for messages.
fn level_roles_text(level: Level) -> &'static str {
    match level {
        Level::Timestamp => "the timestamp key",
        Level::Snapshot => "a snapshot or timestamp key",
    }
}
