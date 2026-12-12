//! The server image's record: `targets/papote-server/<version>/image.json`.
//!
//! A hosted `papote-server` runs from an OCI image in a registry (GHCR). A tag there can be
//! moved, so the operator deploys by **digest**, and the digest they may trust is the one this
//! file holds, signed through TUF like every other target. The file holds what never changes
//! about the image: where it lives, the digest of its multi-platform index, its version and its
//! platforms. What can change (`channel`, `yanked`) and the API range sit in the target's
//! `custom`, as for every target ([`crate::record`]), so `promote` and `yank` work on it
//! without rewriting a file whose hash TUF has signed.
//!
//! Everything read here comes from the command line or a file a build wrote, so every part is
//! checked strictly: a digest is `sha256:` and 64 lowercase hex digits, a reference is a
//! registry host and a lowercase repository path without tag or digest, a platform is
//! `os/arch[/variant]`.

use crate::Error;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Where server images live, under `targets/`.
pub const IMAGES: &str = "papote-server";
/// The file name of an image's record in its version folder.
pub const IMAGE_FILE: &str = "image.json";
/// The image's repository when none is given: decided 2026-11-22.
pub const DEFAULT_REFERENCE: &str = "ghcr.io/papotelabs/papote-server";

/// The largest `--from-inspect` file read: an index of a few platforms is a few KiB.
pub const MAX_INSPECT_BYTES: u64 = 1024 * 1024;

const OCI_INDEX: &str = "application/vnd.oci.image.index.v1+json";
const DOCKER_LIST: &str = "application/vnd.docker.distribution.manifest.list.v2+json";

/// A content digest, `sha256:<64 lowercase hex>`. Only SHA-256 is accepted: it is what
/// registries and buildx produce, and one form means one spelling to compare.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Digest(String);

impl Digest {
    /// Reads a digest, refusing any other spelling (upper case, spaces, another algorithm).
    pub fn parse(s: &str) -> Result<Digest, Error> {
        let ok = s.strip_prefix("sha256:").is_some_and(|hex| {
            hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        });
        if !ok {
            return Err(Error::Invalid(format!(
                "{s:?} is not an image digest: give sha256: followed by 64 lowercase hex digits, \
                 as `docker buildx imagetools inspect` prints it."
            )));
        }
        Ok(Digest(s.to_string()))
    }

    /// The digest as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Digest {
    type Error = Error;
    fn try_from(s: String) -> Result<Self, Error> {
        Digest::parse(&s)
    }
}

impl From<Digest> for String {
    fn from(d: Digest) -> String {
        d.0
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One platform of the image, with the digest of its own manifest when known.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImagePlatform {
    /// `os/arch[/variant]`, e.g. `linux/amd64`.
    pub platform: String,
    /// The platform's manifest digest inside the index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<Digest>,
}

/// The content of `image.json`. Written once; never edited, as TUF signs its hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageFile {
    /// The image's repository, without tag or digest: `ghcr.io/papotelabs/papote-server`.
    pub reference: String,
    /// The digest of the multi-platform index: what the operator deploys.
    pub digest: Digest,
    /// The server's version (semver), also the folder's name.
    pub version: String,
    /// The platforms the index holds, sorted by name.
    pub platforms: Vec<ImagePlatform>,
}

impl ImageFile {
    /// Builds the record after checking every part, platforms sorted so the same input
    /// always gives the same bytes.
    pub fn new(
        reference: &str,
        digest: Digest,
        version: &semver::Version,
        mut platforms: Vec<ImagePlatform>,
    ) -> Result<ImageFile, Error> {
        check_reference(reference)?;
        if platforms.is_empty() {
            return Err(Error::Invalid(
                "Give the image's platforms with --platform linux/amd64[=sha256:…].".into(),
            ));
        }
        platforms.sort();
        for pair in platforms.windows(2) {
            if pair[0].platform == pair[1].platform {
                return Err(Error::Invalid(format!(
                    "The platform {} is given twice.",
                    pair[0].platform
                )));
            }
        }
        for p in &platforms {
            check_platform(&p.platform)?;
        }
        Ok(ImageFile {
            reference: reference.to_string(),
            digest,
            version: version.to_string(),
            platforms,
        })
    }

    /// The reference pinned to the digest: what `docker pull` and `docker run` are given.
    pub fn pinned(&self) -> String {
        format!("{}@{}", self.reference, self.digest)
    }

    /// The file's bytes: pretty JSON ending in a newline.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut text = serde_json::to_vec_pretty(self)
            .map_err(|e| Error::Invalid(format!("image.json could not be written: {e}")))?;
        text.push(b'\n');
        Ok(text)
    }

    /// Reads a recorded file, checking it as strictly as a new one.
    pub fn from_bytes(bytes: &[u8]) -> Result<ImageFile, Error> {
        let file: ImageFile = serde_json::from_slice(bytes)
            .map_err(|e| Error::Invalid(format!("A recorded image.json is not valid: {e}")))?;
        let version = semver::Version::parse(&file.version).map_err(|e| {
            Error::Invalid(format!("A recorded image.json has a bad version ({e})."))
        })?;
        ImageFile::new(&file.reference, file.digest, &version, file.platforms)
    }
}

/// The target name of a server image's record.
pub fn image_target(version: &semver::Version) -> Result<String, Error> {
    crate::names::check_segment("The version", &version.to_string())?;
    Ok(format!("{IMAGES}/{version}/{IMAGE_FILE}"))
}

/// Reads `os/arch[/variant][=sha256:…]`, as `--platform` takes it.
pub fn parse_platform_arg(arg: &str) -> Result<ImagePlatform, Error> {
    let (platform, digest) = match arg.split_once('=') {
        Some((p, d)) => (p, Some(Digest::parse(d)?)),
        None => (arg, None),
    };
    check_platform(platform)?;
    Ok(ImagePlatform {
        platform: platform.to_string(),
        digest,
    })
}

/// Checks `os/arch[/variant]`: two or three parts of lowercase letters, digits and `_`.
pub fn check_platform(p: &str) -> Result<(), Error> {
    let parts: Vec<&str> = p.split('/').collect();
    let part_ok = |s: &&str| {
        !s.is_empty()
            && s.len() <= 32
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(part_ok) {
        return Err(Error::Invalid(format!(
            "{p:?} is not a platform: give os/arch or os/arch/variant, e.g. linux/amd64."
        )));
    }
    Ok(())
}

/// Checks an image repository reference: a registry host (with a `.` or a port, or
/// `localhost`), then lowercase path components, with no tag, digest or scheme. A tag is
/// refused rather than dropped: the record pins a digest, and a tag beside it would read as
/// if it mattered.
pub fn check_reference(r: &str) -> Result<(), Error> {
    let refuse = |why: &str| {
        Err(Error::Invalid(format!(
            "{r:?} is not an image repository ({why}); give e.g. {DEFAULT_REFERENCE}."
        )))
    };
    if r.len() > 255 {
        return refuse("longer than 255 characters");
    }
    if r.contains('@') {
        return refuse("no digest here: give it with --digest");
    }
    let mut parts = r.split('/');
    let host = parts.next().unwrap_or_default();
    let path: Vec<&str> = parts.collect();
    if path.is_empty() {
        return refuse("it names no registry host");
    }
    if !host_ok(host) {
        return refuse("the registry host is not a lowercase host name");
    }
    if path.iter().any(|c| c.contains(':')) {
        return refuse("no tag: the operator deploys by digest");
    }
    if !path.iter().all(|c| path_component_ok(c)) {
        return refuse("a path part is not lowercase letters and digits joined by . _ __ or -");
    }
    Ok(())
}

/// `localhost` or a dotted host, either with an optional `:port`.
fn host_ok(host: &str) -> bool {
    let (name, port) = match host.split_once(':') {
        Some((n, p)) => (n, Some(p)),
        None => (host, None),
    };
    let port_ok =
        port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let registry_like = name == "localhost" || name.contains('.') || port.is_some();
    registry_like && port_ok && name.split('.').all(label_ok)
}

/// The distribution spec's path component: `[a-z0-9]+((\.|_|__|-+)[a-z0-9]+)*`. It starts
/// and ends with a lowercase letter or digit, and what lies between their runs is a separator.
fn path_component_ok(c: &str) -> bool {
    let alnum = |ch: char| ch.is_ascii_lowercase() || ch.is_ascii_digit();
    let ends_ok = c.starts_with(alnum) && c.ends_with(alnum);
    ends_ok && c.split(alnum).filter(|s| !s.is_empty()).all(separator_ok)
}

/// A separator of a path component: `.`, `_`, `__` or one or more `-`.
fn separator_ok(s: &str) -> bool {
    matches!(s, "." | "_" | "__") || s.bytes().all(|b| b == b'-')
}

/// Reads the index digest and its platforms from what
/// `docker buildx imagetools inspect <ref> --format '{{json .Manifest}}'` prints. Refuses
/// anything but a multi-platform index; skips attestation manifests (platform
/// `unknown/unknown`), which are not runnable images.
pub fn from_inspect(text: &str) -> Result<(Digest, Vec<ImagePlatform>), Error> {
    let bad = |why: &str| Error::Invalid(format!("The inspect output is not usable: {why}."));
    let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
    let media = v.get("mediaType").and_then(Value::as_str).unwrap_or("");
    if media != OCI_INDEX && media != DOCKER_LIST {
        return Err(bad(
            "it is not a multi-platform index (build with --platform linux/amd64,linux/arm64)",
        ));
    }
    let digest = v
        .get("digest")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("it has no digest (use --format '{{json .Manifest}}')"))?;
    let digest = Digest::parse(digest)?;
    let manifests = v
        .get("manifests")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("it lists no manifests"))?;
    let mut platforms = Vec::new();
    for m in manifests {
        let attestation = m
            .pointer("/annotations/vnd.docker.reference.type")
            .and_then(Value::as_str)
            == Some("attestation-manifest");
        let p = m
            .get("platform")
            .ok_or_else(|| bad("a manifest has no platform"))?;
        let field = |k: &str| p.get(k).and_then(Value::as_str);
        let (Some(os), Some(arch)) = (field("os"), field("architecture")) else {
            return Err(bad("a manifest's platform has no os or architecture"));
        };
        if attestation || os == "unknown" {
            continue;
        }
        let name = match field("variant") {
            Some(variant) => format!("{os}/{arch}/{variant}"),
            None => format!("{os}/{arch}"),
        };
        check_platform(&name)?;
        let d = m
            .get("digest")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("a manifest has no digest"))?;
        platforms.push(ImagePlatform {
            platform: name,
            digest: Some(Digest::parse(d)?),
        });
    }
    if platforms.is_empty() {
        return Err(bad("it holds no runnable platform"));
    }
    Ok((digest, platforms))
}

#[cfg(test)]
#[path = "image_tests.rs"]
mod tests;
