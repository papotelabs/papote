//! The subcommands of `papote-publish`, one function each, so tests drive them without the
//! command line.

use crate::Error;
use crate::feed::{self, LatestJson, ListedTarget};
use crate::names::{
    TargetPath, check_segment, check_selector, installer_platform, installer_version, parse_target,
    release_target, selects,
};
use crate::paths::is_inside;
use crate::record::{Channel, Record};
use crate::repo::{
    Change, Keys, Repo, check_target_name, create_parent, expiry, in_days, now_rfc3339,
    signing_key, target_from,
};
use crate::signature::check_tauri_signature;
use crate::staged::stage;
use aws_lc_rs::rand::SystemRandom;
use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use tough::editor::RepositoryEditor;
use tough::editor::signed::SignedRole;
use tough::schema::{KeyHolder, RoleKeys, RoleType, Root, Target};

/// The key of each top-level role for `init`. One file may serve several roles.
#[derive(Debug, Clone)]
pub struct InitKeys {
    /// Signs `root.json`.
    pub root: PathBuf,
    /// Signs `targets.json`.
    pub targets: PathBuf,
    /// Signs `snapshot.json`.
    pub snapshot: PathBuf,
    /// Signs `timestamp.json`.
    pub timestamp: PathBuf,
}

/// Makes a new, empty repository in `repo`, signed with existing keys. Refuses a folder that
/// already has metadata.
pub async fn init(repo: &Repo, keys: &InitKeys) -> Result<(), Error> {
    let meta = repo.metadata_dir();
    if tokio::fs::try_exists(&meta)
        .await
        .map_err(Error::io(&meta))?
    {
        return Err(Error::Invalid(format!(
            "{} already exists: init makes a new repository only.",
            meta.display()
        )));
    }
    let (root, paths) = new_root(repo, keys, NonZeroU64::MIN).await?;
    let keys = Keys::read(repo, &paths).await?;
    let holder = KeyHolder::Root(root.clone());
    let signed_root = SignedRole::new(root, &holder, keys.sources(), &SystemRandom::new())
        .await
        .map_err(Error::tuf("Signing root.json failed"))?;
    signed_root
        .write(&meta, false)
        .await
        .map_err(Error::tuf("Writing root.json failed"))?;

    let one = NonZeroU64::MIN;
    let mut editor = RepositoryEditor::new(repo.root_path())
        .await
        .map_err(Error::tuf("Reading the new root failed"))?;
    editor
        .targets_version(one)
        .map_err(Error::tuf("Setting the targets version failed"))?
        .targets_expires(in_days(expiry::TARGETS_DAYS)?)
        .map_err(Error::tuf("Setting the targets expiry failed"))?
        .snapshot_version(one)
        .snapshot_expires(in_days(expiry::SNAPSHOT_DAYS)?)
        .timestamp_version(one)
        .timestamp_expires(in_days(expiry::TIMESTAMP_DAYS)?);
    let signed = editor
        .sign(keys.sources())
        .await
        .map_err(Error::tuf("Signing the new repository failed"))?;
    signed
        .write(&meta)
        .await
        .map_err(Error::tuf("Writing the new repository failed"))?;
    tokio::fs::create_dir_all(repo.targets_dir())
        .await
        .map_err(Error::io(repo.targets_dir()))?;
    Ok(())
}

/// An unsigned root of `version` expiring in [`expiry::ROOT_DAYS`]: each role trusts its one
/// key, at a threshold of one. The first one (`init`), or the next of a rotation
/// ([`crate::ops_rotate`]). Returns it with the distinct key files, to sign it with.
pub(crate) async fn new_root(
    repo: &Repo,
    keys: &InitKeys,
    version: NonZeroU64,
) -> Result<(Root, Vec<PathBuf>), Error> {
    let roles = [
        (RoleType::Root, &keys.root),
        (RoleType::Targets, &keys.targets),
        (RoleType::Snapshot, &keys.snapshot),
        (RoleType::Timestamp, &keys.timestamp),
    ];
    let mut root = Root {
        spec_version: "1.0.0".into(),
        // Off: target files keep their plain names (`targets/papote/<v>/<file>`), the layout
        // the wiki gives, and metadata other than the root is not version-prefixed.
        consistent_snapshot: false,
        version,
        expires: in_days(expiry::ROOT_DAYS)?,
        keys: HashMap::new(),
        roles: HashMap::new(),
        _extra: HashMap::new(),
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for (role, path) in roles {
        let (_, sign) = signing_key(repo, path).await?;
        let key = sign.tuf_key();
        let id = key
            .key_id()
            .map_err(|e| Error::Tuf(format!("A key id could not be computed: {e}")))?;
        root.keys.insert(id.clone(), key);
        root.roles.insert(
            role,
            RoleKeys {
                keyids: vec![id],
                threshold: NonZeroU64::MIN,
                _extra: HashMap::new(),
            },
        );
        if !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    Ok((root, paths))
}

/// Adds a Papote installer and its `.sig` (beside it, as the Tauri build writes it) under
/// `papote/<version>/`, on `channel`. Returns the target names added.
pub async fn add_release(
    repo: &Repo,
    keys: &Keys,
    installer: &Path,
    channel: Channel,
    notes: Option<String>,
) -> Result<Vec<String>, Error> {
    let file = file_name(installer)?;
    if installer_platform(&file).is_none() {
        return Err(Error::Invalid(format!(
            "{file} is not an installer Papote's updater can use (a Windows -setup.exe or \
             .msi, or a Linux .AppImage, as the Tauri build names them)."
        )));
    }
    let version = installer_version(&file)?;
    let mut sig = installer.as_os_str().to_owned();
    sig.push(".sig");
    let sig = PathBuf::from(sig);
    if !tokio::fs::try_exists(&sig).await.map_err(Error::io(&sig))? {
        return Err(Error::Invalid(format!(
            "{} is missing: build with TAURI_SIGNING_PRIVATE_KEY set, so the installer is \
             signed for the updater.",
            sig.display()
        )));
    }
    let sig_text = tokio::fs::read_to_string(&sig)
        .await
        .map_err(Error::io(&sig))?;
    check_tauri_signature(&sig.display().to_string(), &sig_text)?;
    let mut record = Record::new(channel);
    record.notes = notes.filter(|n| !n.trim().is_empty());
    record.published = Some(now_rfc3339());
    let names = [
        (installer.to_path_buf(), release_target(&version, &file)?),
        (sig, release_target(&version, &format!("{file}.sig"))?),
    ];
    add_files(repo, keys, &names, &record).await
}

async fn add_files(
    repo: &Repo,
    keys: &Keys,
    files: &[(PathBuf, String)],
    record: &Record,
) -> Result<Vec<String>, Error> {
    let repository = repo.load().await?;
    let mut change = Change::keeping(&repository);
    for (source, name) in files {
        insert_new(&mut change, name, target_from(source, record).await?)?;
        change.copies.push((source.clone(), name.clone()));
    }
    repo.commit(repository, change, keys).await?;
    Ok(files.iter().map(|(_, n)| n.clone()).collect())
}

/// Adds the target `name` to `change`, refused when the repository already has it: a published
/// file is immutable, so a version is withdrawn by yanking and a new one published.
pub(crate) fn insert_new(change: &mut Change, name: &str, target: Target) -> Result<(), Error> {
    check_target_name(name)?;
    if change.targets.contains_key(name) {
        return Err(Error::Invalid(format!(
            "{name} is already published; packages are immutable (yank it and publish a new \
             version)."
        )));
    }
    change.targets.insert(name.to_string(), target);
    Ok(())
}

/// Moves every target `selector` names (`papote/0.3.0`, `plugins/wiki/1.2.0`, or one file) to
/// `to`. Returns the names changed.
pub async fn promote(
    repo: &Repo,
    keys: &Keys,
    selector: &str,
    to: Channel,
) -> Result<Vec<String>, Error> {
    edit_records(repo, keys, selector, |r| r.channel = to).await
}

/// Marks every target `selector` names as yanked; the files stay.
pub async fn yank(repo: &Repo, keys: &Keys, selector: &str) -> Result<Vec<String>, Error> {
    edit_records(repo, keys, selector, |r| r.yanked = true).await
}

async fn edit_records(
    repo: &Repo,
    keys: &Keys,
    selector: &str,
    edit: impl Fn(&mut Record),
) -> Result<Vec<String>, Error> {
    check_selector(selector)?;
    let repository = repo.load().await?;
    let mut change = Change::keeping(&repository);
    let mut changed = Vec::new();
    for (name, target) in change
        .targets
        .iter_mut()
        .filter(|(n, _)| selects(selector, n))
    {
        let Some(mut record) = Record::read(&target.custom)? else {
            continue;
        };
        edit(&mut record);
        record.write(&mut target.custom);
        changed.push(name.clone());
    }
    if changed.is_empty() {
        return Err(Error::Invalid(format!(
            "No target matches {selector:?} (e.g. papote/0.3.0 or plugins/wiki/1.2.0)."
        )));
    }
    repo.commit(repository, change, keys).await?;
    Ok(changed)
}

/// Re-signs the metadata with fresh expiry dates and no change of content. Returns the new
/// targets version.
pub async fn refresh(repo: &Repo, keys: &Keys) -> Result<u64, Error> {
    let repository = repo.load().await?;
    let change = Change::keeping(&repository);
    repo.commit(repository, change, keys).await
}

/// Every target with Papote's record, from the verified metadata.
pub async fn listed(repo: &Repo) -> Result<Vec<ListedTarget>, Error> {
    let repository = repo.load().await?;
    let mut out = Vec::new();
    for (name, target) in Repo::targets_of(&repository) {
        if let Some(record) = Record::read(&target.custom)? {
            out.push(ListedTarget { name, record });
        }
    }
    Ok(out)
}

/// Writes `updater/<channel>/latest.json` for each channel, download addresses under
/// `installers` when given (`<installers>v<version>/<file>`, GitHub Releases), else under the
/// repository's public address `base`; removes the feed of a channel that offers no release.
/// Returns each channel's version. The feed holds no other address, so `base` is needed only
/// without `installers` (given with it, it is still vetted, but unused).
pub async fn write_feeds(
    repo: &Repo,
    base: Option<&str>,
    installers: Option<&str>,
) -> Result<Vec<(Channel, Option<String>)>, Error> {
    let base = base.map(feed::base_url).transpose()?;
    let downloads = match (installers, base) {
        (Some(installers), _) => feed::Downloads::Releases(feed::installers_base(installers)?),
        (None, Some(base)) => feed::Downloads::Repository(base),
        (None, None) => {
            return Err(Error::Invalid(
                "The feed needs --base-url or --installer-base: where installers are \n                 downloaded from."
                    .into(),
            ));
        }
    };
    let listed = listed(repo).await?;
    let signatures = read_signatures(repo, &listed).await?;
    let mut written = Vec::new();
    for channel in Channel::ALL {
        let latest = feed::build(channel, &listed, &downloads, |n| signatures.get(n).cloned())?;
        write_feed(&repo.feed_file(channel), latest.as_ref()).await?;
        written.push((channel, latest.map(|l| l.version)));
    }
    Ok(written)
}

/// The content of each listed `.sig`, by the name of the target it signs.
async fn read_signatures(
    repo: &Repo,
    listed: &[ListedTarget],
) -> Result<HashMap<String, String>, Error> {
    let names: Vec<&str> = listed.iter().map(|l| l.name.as_str()).collect();
    let mut signatures = HashMap::new();
    for name in &names {
        let sig = format!("{name}.sig");
        if names.contains(&sig.as_str()) {
            let path = repo.target_file(&sig);
            let text = tokio::fs::read_to_string(&path)
                .await
                .map_err(Error::io(&path))?;
            signatures.insert(name.to_string(), text);
        }
    }
    Ok(signatures)
}

/// Writes one channel's feed at `path`, or removes it when the channel offers no release.
async fn write_feed(path: &Path, latest: Option<&LatestJson>) -> Result<(), Error> {
    let Some(latest) = latest else {
        return match tokio::fs::remove_file(path).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(path)(e)),
            _ => Ok(()),
        };
    };
    let text = serde_json::to_string_pretty(latest)
        .map_err(|e| Error::Invalid(format!("The feed could not be written: {e}")))?;
    create_parent(path).await?;
    tokio::fs::write(path, text + "\n")
        .await
        .map_err(Error::io(path))
}

/// Copies an offline export to `dest`: all the metadata, and the files of the targets
/// `channel` offers (not yanked), plugins only if `plugins_only`. `dest` must be new or empty.
/// Each file is checked against the length and SHA-256 its signed metadata gives: a file
/// changed or damaged on disk after signing fails the export rather than ship. Returns the
/// target names copied.
pub async fn export(
    repo: &Repo,
    dest: &Path,
    channel: Channel,
    plugins_only: bool,
) -> Result<Vec<String>, Error> {
    let dest = Repo::at(dest)?;
    check_export_folder(repo, &dest).await?;
    let repository = repo.load().await?;
    let mut chosen: BTreeMap<String, Target> = BTreeMap::new();
    for (name, target) in Repo::targets_of(&repository) {
        let Some(record) = Record::read(&target.custom)? else {
            continue;
        };
        let plugin = matches!(parse_target(&name), Some(TargetPath::Plugin { .. }));
        if record.offered_on(channel) && (!plugins_only || plugin) {
            chosen.insert(name, target);
        }
    }

    copy_metadata(repo, &dest).await?;
    for (name, target) in &chosen {
        let (from, to) = (repo.target_file(name), dest.target_file(name));
        stage(&from, &to, name, target).await?.place().await?;
    }
    Ok(chosen.into_keys().collect())
}

/// Refuses an export folder inside the repository (it is published) or one that holds files.
/// Inside is judged on the real paths (`..`, links, letter case on Windows), not the text.
async fn check_export_folder(repo: &Repo, dest: &Repo) -> Result<(), Error> {
    if is_inside(dest.dir(), repo.dir()).await? {
        return Err(Error::Invalid(
            "The export must be outside the repository folder.".into(),
        ));
    }
    if let Ok(mut entries) = tokio::fs::read_dir(dest.dir()).await
        && entries
            .next_entry()
            .await
            .map_err(Error::io(dest.dir()))?
            .is_some()
    {
        return Err(Error::Invalid(format!(
            "{} is not empty: export into a new folder.",
            dest.dir().display()
        )));
    }
    Ok(())
}

/// Copies every `.json` of `metadata/` into the export.
async fn copy_metadata(repo: &Repo, dest: &Repo) -> Result<(), Error> {
    tokio::fs::create_dir_all(dest.metadata_dir())
        .await
        .map_err(Error::io(dest.metadata_dir()))?;
    let mut entries = tokio::fs::read_dir(repo.metadata_dir())
        .await
        .map_err(Error::io(repo.metadata_dir()))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(Error::io(repo.metadata_dir()))?
    {
        let name = entry.file_name();
        if name.to_string_lossy().ends_with(".json") {
            let to = dest.metadata_dir().join(&name);
            tokio::fs::copy(entry.path(), &to)
                .await
                .map_err(Error::io(entry.path()))?;
        }
    }
    Ok(())
}

pub(crate) fn file_name(path: &Path) -> Result<String, Error> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::Invalid(format!("{} has no usable file name.", path.display())))?;
    check_segment("The file name", name)?;
    Ok(name.to_string())
}
