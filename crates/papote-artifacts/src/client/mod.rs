//! The reader of a plugin source (wiki: Updates and distribution › Fetching, states and what
//! the person sees): loads a TUF repository over https or from a folder, verifies it against
//! the root the person (or the build) trusts, and builds its [`index`]. Used by
//! `papote-server`; nothing here decides when to check or what the person sees.
//!
//! **Per source on disk** (`plugin-sources/<id>/`, given as `state_dir`):
//! `tuf-state/<root8>/`, `tough`'s datastore of the last metadata trusted (so an older copy is
//! refused as a rollback), and [`index::INDEX_FILE`], rewritten whole after each success.
//!
//! **Expiry** (row 203 D5): an https source is read on the TUF clock, every role's expiry
//! enforced. A folder (an offline export, a copy on a share) is not: its timestamp and snapshot
//! would lapse a week after it was made, so only its root and targets expiry are enforced, and
//! the rollback protection stays (it does not depend on expiry in `tough`).

pub mod download;
pub mod index;
pub mod logo;
pub mod probe;
pub mod problem;
pub mod transport;

use crate::record::Channel;
use crate::repo::expiry::TIMESTAMP_DAYS;
use index::{INDEX_FILE, INDEX_FORMAT, SourceIndex, hex};
use jiff::{SignedDuration, Timestamp};
use problem::SourceError;
use std::path::{Path, PathBuf};
use tough::schema::{RoleType, Root, Signed};
use tough::{ExpirationEnforcement, FilesystemTransport, Repository, RepositoryLoader};
use transport::HttpsTransport;
use url::Url;

/// The folder of `tough`'s datastore, in a source's state folder.
pub const TUF_STATE_FOLDER: &str = "tuf-state";

/// Where a source's repository is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Address {
    /// Served over https: `<url>/metadata/`, `<url>/targets/`.
    Https(Url),
    /// A folder on this machine or a share: `<folder>/metadata/`, `<folder>/targets/`.
    Folder(PathBuf),
}

impl Address {
    /// The repository at `url`. Only https (or, for a test transport, loopback http) is ever
    /// read: the transport refuses the rest.
    pub fn url(url: &str) -> Result<Address, SourceError> {
        let mut parsed = Url::parse(url.trim()).map_err(|e| {
            SourceError::Unreachable(format!("the address {url:?} is not a URL ({e})"))
        })?;
        if !parsed.path().ends_with('/') {
            let path = format!("{}/", parsed.path());
            parsed.set_path(&path);
        }
        Ok(Address::Https(parsed))
    }

    fn bases(&self) -> Result<(Url, Url), SourceError> {
        let bad = |what: &str| SourceError::Unreachable(format!("{what} cannot be read"));
        match self {
            Address::Https(url) => {
                let join = |part: &str| url.join(part).map_err(|_| bad(url.as_str()));
                Ok((join("metadata/")?, join("targets/")?))
            }
            Address::Folder(dir) => {
                let shown = dir.display().to_string();
                let url =
                    |sub: &str| Url::from_directory_path(dir.join(sub)).map_err(|()| bad(&shown));
                Ok((url("metadata")?, url("targets")?))
            }
        }
    }
}

/// What a check reads: one source.
#[derive(Debug, Clone, Copy)]
pub struct SourceRequest<'a> {
    /// Where its repository is.
    pub address: &'a Address,
    /// The `root.json` trusted for it: the build's for the Papote catalogue, else the one the
    /// person confirmed (`plugin-sources/<id>/root.json`).
    pub root: &'a [u8],
    /// `plugin-sources/<id>/`: its TUF state and index are kept there.
    pub state_dir: &'a Path,
    /// The channel followed.
    pub channel: Channel,
}

/// Reads sources. One per server: its https transport shares its connections.
#[derive(Debug, Clone)]
pub struct SourceClient {
    https: HttpsTransport,
}

impl SourceClient {
    /// A client reading https sources through `https`.
    pub fn new(https: HttpsTransport) -> Self {
        Self { https }
    }

    /// Loads and verifies the source, builds its index and writes it to
    /// `<state_dir>/index.json`. On failure nothing is written but `tough`'s own state (which
    /// only ever moves forward), and the error says which of the three problems it is.
    pub async fn refresh(&self, req: SourceRequest<'_>) -> Result<SourceIndex, SourceError> {
        let opened = self.open(req).await?;
        let made_on = opened.folder.then(|| made_on(&opened.repository)).flatten();
        let index = SourceIndex {
            format: INDEX_FORMAT,
            checked: Timestamp::now().to_string(),
            channel: req.channel,
            root_fingerprint: opened.root_fingerprint,
            made_on: made_on.map(|t| t.to_string()),
            plugins: opened.plugins,
        };
        write_index(req.state_dir, &index).await?;
        Ok(index)
    }

    /// Loads the repository, against the source's datastore when `kept`, else a throwaway
    /// one with expiry not enforced (only to read when it lapsed).
    async fn load(&self, req: SourceRequest<'_>, kept: bool) -> Result<Repository, SourceError> {
        let (metadata, targets) = req.address.bases()?;
        let mut loader = RepositoryLoader::new(&req.root, metadata, targets);
        loader = match req.address {
            Address::Https(_) => loader.transport(self.https.clone()),
            Address::Folder(_) => loader.transport(FilesystemTransport),
        };
        let enforce = kept && matches!(req.address, Address::Https(_));
        loader = loader.expiration_enforcement(match enforce {
            true => ExpirationEnforcement::Safe,
            false => ExpirationEnforcement::Unsafe,
        });
        if kept {
            let state = crate::trust::state_for(&req.state_dir.join(TUF_STATE_FOLDER), req.root);
            tokio::fs::create_dir_all(&state).await.map_err(|e| {
                SourceError::Unreachable(format!(
                    "this computer's copy of it: {}: {e}",
                    state.display()
                ))
            })?;
            loader = loader.datastore(state);
        }
        loader.load().await.map_err(|e| SourceError::from_tuf(&e))
    }

    /// When the first of the source's roles lapsed, read without enforcing expiry and without
    /// touching its state; `None` when that cannot be read either.
    async fn expired_on(&self, req: SourceRequest<'_>) -> Option<Timestamp> {
        let repository = self.load(req, false).await.ok()?;
        let now = Timestamp::now();
        expiries(&repository)
            .into_iter()
            .map(|(_, at)| at)
            .filter(|at| *at <= now)
            .min()
    }
}

/// The expiry of each role of a loaded repository.
fn expiries(r: &Repository) -> [(RoleType, Timestamp); 4] {
    [
        (RoleType::Root, r.root().signed.expires),
        (RoleType::Timestamp, r.timestamp().signed.expires),
        (RoleType::Snapshot, r.snapshot().signed.expires),
        (RoleType::Targets, r.targets().signed.expires),
    ]
}

/// A folder's root and targets must still be within their expiry (its timestamp and snapshot
/// need not).
fn check_lasting(r: &Repository) -> Result<(), SourceError> {
    let now = Timestamp::now();
    let lapsed = expiries(r)
        .into_iter()
        .filter(|(role, at)| matches!(role, RoleType::Root | RoleType::Targets) && *at <= now)
        .min_by_key(|(_, at)| *at);
    match lapsed {
        Some((role, on)) => Err(SourceError::Expired {
            message: format!("{role} metadata is expired"),
            on: Some(on),
        }),
        None => Ok(()),
    }
}

/// When a copy was made: its timestamp's expiry less the week `papote-publish` signs it for.
fn made_on(r: &Repository) -> Option<Timestamp> {
    r.timestamp()
        .signed
        .expires
        .checked_sub(SignedDuration::from_hours(TIMESTAMP_DAYS * 24))
        .ok()
}

/// The fingerprint of a root: the SHA-256 of its `targets` role's key ids (`tough`'s
/// `Key::key_id`, recomputed from the keys, not read from the file), as hex, sorted and joined,
/// shown as hex in groups of four. It names the key, so a new root version that keeps the key
/// keeps the fingerprint.
pub fn fingerprint(root: &Root) -> Result<String, String> {
    let mut ids = Vec::new();
    for key in root.keys(RoleType::Targets) {
        let id = key
            .key_id()
            .map_err(|e| format!("a key of the root cannot be read: {e}"))?;
        ids.push(hex(id.as_ref()));
    }
    if ids.is_empty() {
        return Err("the root names no targets key".into());
    }
    ids.sort();
    let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, ids.concat().as_bytes());
    let digits = hex(sum.as_ref());
    let groups: Vec<&str> = digits
        .as_bytes()
        .chunks(4)
        .filter_map(|c| std::str::from_utf8(c).ok())
        .collect();
    Ok(groups.join(" "))
}

/// The fingerprint of the `root.json` text `bytes`, read but not verified (it is the root
/// trusted, or one shown for the person to confirm).
pub fn root_fingerprint(bytes: &[u8]) -> Result<String, String> {
    let root: Signed<Root> =
        serde_json::from_slice(bytes).map_err(|e| format!("not a TUF root.json: {e}"))?;
    fingerprint(&root.signed)
}

/// The index last written for a source, if any and of this format.
pub async fn read_index(state_dir: &Path) -> Option<SourceIndex> {
    let bytes = tokio::fs::read(state_dir.join(INDEX_FILE)).await.ok()?;
    serde_json::from_slice::<SourceIndex>(&bytes)
        .ok()
        .filter(|i| i.format == INDEX_FORMAT)
}

/// Writes the index whole beside it, then renames it over, so a reader never sees half.
async fn write_index(state_dir: &Path, index: &SourceIndex) -> Result<(), SourceError> {
    let local = |e: std::io::Error| {
        SourceError::Unreachable(format!(
            "this computer's copy of it: {}: {e}",
            state_dir.display()
        ))
    };
    let text = serde_json::to_vec_pretty(index).map_err(|e| local(std::io::Error::other(e)))?;
    tokio::fs::create_dir_all(state_dir).await.map_err(local)?;
    let tmp = state_dir.join(format!("{INDEX_FILE}.tmp"));
    tokio::fs::write(&tmp, text).await.map_err(local)?;
    tokio::fs::rename(&tmp, state_dir.join(INDEX_FILE))
        .await
        .map_err(local)
}
