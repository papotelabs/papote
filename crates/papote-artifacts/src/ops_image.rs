//! The server image's subcommands: `add-image` records an image's digest as a signed target,
//! `verify-image` reads it back as an operator does, from a root they trust, with expiry
//! enforced. Neither touches the network: the image is built and pushed elsewhere (CI, with
//! buildx), and the operator pulls it themselves by the digest printed here.

use crate::Error;
use crate::image::{Digest, ImageFile, ImagePlatform, image_target};
use crate::record::{ApiRange, Channel, Record};
use crate::repo::{Change, Keys, Repo, check_target_name, now_rfc3339, target_from_bytes};
use semver::Version;
use std::path::Path;
use tough::TargetName;

/// What `add-image` records.
#[derive(Debug, Clone)]
pub struct NewImage {
    /// The image's repository, without tag or digest.
    pub reference: String,
    /// The digest of the multi-platform index.
    pub digest: Digest,
    /// Its platforms, with their manifest digests when known.
    pub platforms: Vec<ImagePlatform>,
    /// The server's version (semver).
    pub version: String,
    /// The channel it is published on.
    pub channel: Channel,
    /// The client API versions the server accepts.
    pub api: ApiRange,
}

/// What `add-image` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageAdded {
    /// The target name.
    pub target: String,
    /// The record written (or found).
    pub file: ImageFile,
    /// `true` when the same record was already there: nothing was signed. A rerun of a
    /// release job is then harmless.
    pub already: bool,
}

/// Records `image` as `papote-server/<version>/image.json`. Refuses a version already recorded
/// with another digest or other details: a registry tag can move, a recorded digest must not
/// (yank it and publish a new version). The same record again changes nothing.
pub async fn add_image(repo: &Repo, keys: &Keys, image: NewImage) -> Result<ImageAdded, Error> {
    let version = Version::parse(&image.version).map_err(|e| {
        Error::Invalid(format!(
            "{:?} is not a semantic version ({e}).",
            image.version
        ))
    })?;
    let file = ImageFile::new(&image.reference, image.digest, &version, image.platforms)?;
    let name = image_target(&version)?;
    check_target_name(&name)?;
    let bytes = file.to_bytes()?;

    let repository = repo.load().await?;
    let mut change = Change::keeping(&repository);
    if let Some(existing) = change.targets.get(&name) {
        let recorded = ImageFile::from_bytes(&repo.read_verified(&name, existing).await?)?;
        let channel = Record::read(&existing.custom)?.map(|r| r.channel);
        return if recorded.digest != file.digest {
            Err(Error::Invalid(format!(
                "{name} already records {}; a recorded digest never changes. Yank \
                 papote-server/{version} and publish a new version.",
                recorded.digest
            )))
        } else if recorded != file || channel != Some(image.channel) {
            Err(Error::Invalid(format!(
                "{name} already records this digest with other details (reference, platforms \
                 or channel); records are immutable (use promote to change the channel)."
            )))
        } else {
            Ok(ImageAdded {
                target: name,
                file: recorded,
                already: true,
            })
        };
    }
    let mut record = Record::new(image.channel);
    record.api = Some(image.api);
    record.published = Some(now_rfc3339());
    change
        .targets
        .insert(name.clone(), target_from_bytes(&bytes, &record));
    change.writes.push((bytes, name.clone()));
    repo.commit(repository, change, keys).await?;
    Ok(ImageAdded {
        target: name,
        file,
        already: false,
    })
}

/// A server image's record as a client verified it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedImage {
    /// The content of `image.json`.
    pub file: ImageFile,
    /// Its record: channel, yanked, API range.
    pub record: Record,
}

/// Reads `papote-server/<version>/image.json` from the repository folder as a client does:
/// metadata verified from `trusted_root` (the root the operator keeps, not the copy's own),
/// expiry enforced, against the reader's `state` folder (a copy older than one seen before is
/// refused: [`crate::trust`]), the file checked against its signed hash, and its version
/// matching the folder's. A yanked image is returned; the caller decides (the command line
/// refuses it).
pub async fn verify_image(
    repo: &Repo,
    trusted_root: &[u8],
    state: &Path,
    version: &str,
) -> Result<VerifiedImage, Error> {
    let version = Version::parse(version)
        .map_err(|e| Error::Invalid(format!("{version:?} is not a semantic version ({e}).")))?;
    let name = image_target(&version)?;
    let repository = repo.load_trusted(trusted_root, state).await?;
    let key = TargetName::new(name.as_str())
        .map_err(|e| Error::Invalid(format!("{name:?} cannot be a target name: {e}")))?;
    let target = repository
        .targets()
        .signed
        .targets
        .get(&key)
        .ok_or_else(|| Error::Invalid(format!("No server image {version} is recorded.")))?;
    let record = Record::read(&target.custom)?
        .ok_or_else(|| Error::Invalid(format!("{name} has no channel: it is not Papote's.")))?;
    let file = ImageFile::from_bytes(&repo.read_verified(&name, target).await?)?;
    if file.version != version.to_string() {
        return Err(Error::Invalid(format!(
            "{name} records version {}, not {version}.",
            file.version
        )));
    }
    Ok(VerifiedImage { file, record })
}
