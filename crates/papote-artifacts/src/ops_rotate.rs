//! Planned rotation of the root key, the old one at hand (wiki: Updates and distribution ›
//! Keys: rotation and loss): `metadata/<N+1>.root.json` lists the new keys and is signed by
//! the current root's root key and by the new one, then targets, snapshot and timestamp are
//! re-signed with the keys it lists.
//!
//! A client trusts `1.root.json` and follows the chain: it reads `<N+1>.root.json` while there
//! is one, and takes it only when a threshold of the previous root's root keys and of its own
//! signed it (TUF 5.3). So both signatures are checked here before anything is written, as the
//! client would check them. The same command renews a root before it expires (same keys, a new
//! version) and replaces a lost or leaked targets, snapshot or timestamp key (a new key for that
//! role, the root key unchanged).

use crate::Error;
use crate::ops::{InitKeys, new_root};
use crate::repo::{Change, Keys, Repo, signing_key};
use aws_lc_rs::rand::SystemRandom;
use jiff::Timestamp;
use std::path::Path;
use tough::editor::signed::SignedRole;
use tough::key_source::{KeySource, LocalKeySource};
use tough::schema::{KeyHolder, RoleType, Root, Signed};
use tough::sign::Sign;

/// What a rotation wrote.
#[derive(Debug, Clone)]
pub struct Rotated {
    /// The new root's version: it is `metadata/<version>.root.json`.
    pub root_version: u64,
    /// When the new root expires.
    pub root_expires: Timestamp,
    /// The targets version signed under it.
    pub targets_version: u64,
}

/// Writes the next root of `repo`, listing the keys of `keys` (one per role, as `init` does)
/// and signed by `old_root_key` (a root key of the current root) and `keys.root`, then
/// re-signs targets, snapshot and timestamp with the keys it lists, every version bumped and
/// every expiry fresh. The repository is loaded and verified first, its chain followed; any key
/// inside the repository folder is refused, and so is an old root key the current root does
/// not list for its root role. Nothing is written unless every signature was made.
pub async fn rotate_root(
    repo: &Repo,
    old_root_key: &Path,
    keys: &InitKeys,
) -> Result<Rotated, Error> {
    let repository = repo.load().await?;
    let old = repository.root().signed.clone();
    let (old_source, old_sign) = signing_key(repo, old_root_key).await?;
    check_root_key(&old, old_sign.as_ref(), old_root_key)?;
    let version = old
        .version
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("The root's version overflowed.".into()))?;

    let (mut root, paths) = new_root(repo, keys, version).await?;
    root.spec_version.clone_from(&old.spec_version);
    root.consistent_snapshot = old.consistent_snapshot;
    let root_expires = root.expires;
    let (new_source, _) = signing_key(repo, &keys.root).await?;
    let signed = sign_by_both(&old, root, old_source, new_source).await?;
    let bytes = serde_json::to_vec_pretty(&signed)
        .map_err(|e| Error::Tuf(format!("The new root could not be written: {e}")))?;

    // The editor reads the new root from a file: it goes in a scratch folder, and reaches
    // `metadata/` only with the roles signed under it.
    let scratch = tempfile::tempdir().map_err(Error::io(std::env::temp_dir()))?;
    let path = scratch.path().join(format!("{version}.root.json"));
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(Error::io(&path))?;
    let signing = Keys::read(repo, &paths).await?;
    let change = Change::keeping(&repository);
    let targets_version = repo
        .commit_under(&path, repository, change, &signing)
        .await?;
    Ok(Rotated {
        root_version: version.get(),
        root_expires,
        targets_version,
    })
}

/// Refuses a key that is not a root key of `root`: the new root would not chain from it.
fn check_root_key(root: &Root, sign: &dyn Sign, path: &Path) -> Result<(), Error> {
    let listed = root.key_id(sign).is_some_and(|id| {
        root.roles
            .get(&RoleType::Root)
            .is_some_and(|role| role.keyids.contains(&id))
    });
    if listed {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "{} is not the root key of this repository's current root (metadata/{}.root.json): \
         give the key that signed it with --old-root-key.",
        path.display(),
        root.version
    )))
}

/// `root` signed by `old_key` (counted against `old`'s root role) and `new_key` (against its
/// own), one signature each, or one when the key is the same. Checked as a client checks a
/// new root before it is returned.
async fn sign_by_both(
    old: &Root,
    root: Root,
    old_key: LocalKeySource,
    new_key: LocalKeySource,
) -> Result<Signed<Root>, Error> {
    let rng = SystemRandom::new();
    let by_old = sign_root(&root, old, old_key, &rng).await?;
    let mut signed = sign_root(&root, &root, new_key, &rng).await?;
    for signature in by_old.signatures {
        if !signed.signatures.iter().any(|s| s.keyid == signature.keyid) {
            signed.signatures.push(signature);
        }
    }
    old.verify_role(&signed).map_err(|e| {
        Error::Tuf(format!(
            "The new root is not signed as the current root requires: {e}"
        ))
    })?;
    root.verify_role(&signed).map_err(|e| {
        Error::Tuf(format!(
            "The new root is not signed as its own root role requires: {e}"
        ))
    })?;
    Ok(signed)
}

/// `root` signed with `key`, which `holder` must list for the root role.
async fn sign_root(
    root: &Root,
    holder: &Root,
    key: LocalKeySource,
    rng: &SystemRandom,
) -> Result<Signed<Root>, Error> {
    let keys: Vec<Box<dyn KeySource>> = vec![Box::new(key)];
    let signed = SignedRole::new(root.clone(), &KeyHolder::Root(holder.clone()), &keys, rng)
        .await
        .map_err(Error::tuf("Signing the new root failed"))?;
    Ok(signed.signed().clone())
}
