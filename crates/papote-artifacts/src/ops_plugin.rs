//! `add-plugin`: publishes a plugin package, which is **the install zip** (wiki: Updates and
//! distribution › Publishing). The zip is read by the installer's own reader
//! (`papote_plugin_host::installed::Incoming`), so publishing refuses exactly what installing
//! would: `plugin.json` at the root or in the one top folder, only the files it names, each
//! present, a Finder zip's `__MACOSX/` and `.DS_Store` ignored, the manifest checked as at load.
//!
//! The id, the version, the `papote` range and the card come from that `plugin.json`, so the
//! card a listing shows cannot drift from the package. `--id`, `--version` and `--papote` stay
//! as checks: given, they must equal the manifest's. `--publisher` replaces the manifest's
//! publisher name and `--reviewed` marks the plugin reviewed by Papote; both are signed in the
//! record (wiki: Remote marketplace › Trust and the "Reviewed by Papote" mark).
//!
//! ```text
//! targets/plugins/<id>/<version>/<package>.zip   the record, with the card
//! targets/plugins/<id>/<version>/logo.<ext>      the manifest's logo, when it has a valid one
//! ```

use crate::Error;
use crate::names::plugin_target;
use crate::ops::{file_name, insert_new};
use crate::record::{Card, Channel, Record};
use crate::repo::{Change, Keys, Repo, now_rfc3339, target_from, target_from_bytes};
use papote_core::plugin::Asset;
use papote_core::plugin::install_package::InstallFromMode;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::store_page::{MAX_PUBLISHER_NAME, check_line};
use papote_plugin_host::installed::Incoming;
use semver::Version;
use std::path::{Path, PathBuf};

/// What the command line asks the package to be. Each `None` is not checked: the manifest alone
/// decides.
#[derive(Debug, Clone, Default)]
pub struct PluginChecks {
    /// The plugin id the publisher means to publish.
    pub id: Option<String>,
    /// Its version, as `plugin.json` writes it.
    pub version: Option<String>,
    /// Its `papote` range, as `plugin.json` writes it.
    pub papote: Option<String>,
    /// The publisher's name the card shows, instead of the manifest's: the catalogue list's
    /// name for an outside plugin, so it cannot claim to be Papote's. Checked like the card's
    /// other lines (one line, at most [`MAX_PUBLISHER_NAME`] characters); a refusal publishes
    /// nothing. `None` keeps the manifest's.
    pub publisher: Option<String>,
    /// Papote's team reviewed this plugin: signed as `reviewed: true` in the record.
    pub reviewed: bool,
}

/// What `add-plugin` read from the package, before signing anything.
#[derive(Debug)]
struct Read {
    manifest: Manifest,
    logo: Option<Asset>,
}

/// Publishes the plugin zip `package` on `channel`: the zip under `plugins/<id>/<version>/`, its
/// id, version and range from its `plugin.json`, the card and `published` in its record, and
/// its logo beside it. `security` marks a patch or security fix. Nothing is written when the
/// zip, a check or the signing fails. Returns the target names added.
pub async fn add_plugin(
    repo: &Repo,
    keys: &Keys,
    package: &Path,
    channel: Channel,
    checks: &PluginChecks,
    security: bool,
) -> Result<Vec<String>, Error> {
    let file = file_name(package)?;
    if !file.to_ascii_lowercase().ends_with(".zip") {
        return Err(Error::Invalid(format!(
            "{file} is not a .zip: a plugin package is the zip Install from zip takes."
        )));
    }
    let Read { manifest, logo } = read_zip(package).await?;
    check(&manifest, checks)?;
    let publisher = checks
        .publisher
        .as_deref()
        .map(check_publisher)
        .transpose()?;
    let id = manifest.id.as_str();
    let version = Version::parse(&manifest.version).map_err(|e| {
        Error::Invalid(format!(
            "plugin.json's version {:?} is not a semantic version ({e}).",
            manifest.version
        ))
    })?;

    let mut record = Record::new(channel);
    record.published = Some(now_rfc3339());
    record.security = security;
    // The logo's own record carries no card: promote and yank move it with its version folder,
    // and the card is read from the zip's record only.
    let logo_record = record.clone();
    let logo = match logo {
        Some(asset) => Some((plugin_target(id, &version, logo_file(&asset)?)?, asset)),
        None => None,
    };
    record.papote = manifest.papote.clone();
    record.card = card(&manifest, logo.as_ref().map(|(name, _)| name.clone()))?;
    if let Some(name) = publisher {
        record.card.publisher = Some(name);
    }
    record.card.reviewed = checks.reviewed;

    let zip_name = plugin_target(id, &version, &file)?;
    let repository = repo.load().await?;
    let mut change = Change::keeping(&repository);
    insert_new(&mut change, &zip_name, target_from(package, &record).await?)?;
    change
        .copies
        .push((package.to_path_buf(), zip_name.clone()));
    let mut added = vec![zip_name];
    if let Some((name, asset)) = logo {
        insert_new(
            &mut change,
            &name,
            target_from_bytes(&asset.bytes, &logo_record),
        )?;
        change.writes.push((asset.bytes, name.clone()));
        added.push(name);
    }
    repo.commit(repository, change, keys).await?;
    Ok(added)
}

/// Reads the zip as the installer does, into a temporary folder removed before this returns.
async fn read_zip(package: &Path) -> Result<Read, Error> {
    let package: PathBuf = package.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&package).map_err(Error::io(&package))?;
        if !meta.is_file() {
            return Err(Error::Invalid(format!(
                "{} is not a file: a plugin package is a zip.",
                package.display()
            )));
        }
        let scratch = tempfile::tempdir().map_err(Error::io(std::env::temp_dir()))?;
        let read = Incoming::new(scratch.path())
            .read(&package, InstallFromMode::Copy)
            .map_err(|refusal| {
                Error::Invalid(format!(
                    "{} is not a plugin Papote can install: {refusal}.",
                    package.display()
                ))
            })?;
        // The package's logo was checked by the installer's reader (a declared .svg or .png
        // whose first bytes agree); one it dropped is published without a logo. The rest of
        // the package (its temporary candidate) is removed here, off the async threads.
        Ok(Read {
            manifest: read.manifest,
            logo: read.logo,
        })
    })
    .await
    .map_err(|e| Error::Invalid(format!("Reading the package stopped: {e}")))?
}

/// Refuses a manifest that disagrees with what the command line asked for.
fn check(manifest: &Manifest, checks: &PluginChecks) -> Result<(), Error> {
    let mismatch = |what: &str, asked: &str, found: Option<&str>| {
        Error::Invalid(format!(
            "--{what} is {asked:?} but the package's plugin.json says {}; nothing was published.",
            found.map_or_else(|| "none".to_string(), |f| format!("{f:?}"))
        ))
    };
    let pairs = [
        ("id", &checks.id, Some(manifest.id.as_str())),
        ("version", &checks.version, Some(manifest.version.as_str())),
        ("papote", &checks.papote, manifest.papote.as_deref()),
    ];
    for (what, asked, found) in pairs {
        if let Some(asked) = asked
            && Some(asked.as_str()) != found
        {
            return Err(mismatch(what, asked, found));
        }
    }
    Ok(())
}

/// The `--publisher` name as the card keeps it: one line, within [`MAX_PUBLISHER_NAME`].
fn check_publisher(name: &str) -> Result<String, Error> {
    check_line(name, MAX_PUBLISHER_NAME).map_err(|why| {
        Error::Invalid(format!(
            "--publisher {name:?} {why}; nothing was published."
        ))
    })?;
    Ok(name.to_string())
}

/// The logo's file name in the version folder, by its checked content type.
fn logo_file(asset: &Asset) -> Result<&'static str, Error> {
    match asset.mime {
        "image/svg+xml" => Ok("logo.svg"),
        "image/png" => Ok("logo.png"),
        "image/webp" => Ok("logo.webp"),
        "image/jpeg" => Ok("logo.jpg"),
        other => Err(Error::Invalid(format!(
            "The package's logo is of a kind Papote does not publish ({other})."
        ))),
    }
}

/// The card fields of `manifest`; empty text is left out. A mark that cannot be written as
/// text fails the publication: the input is the publisher's own manifest, and a card silently
/// without its mark would ship.
fn card(manifest: &Manifest, logo: Option<String>) -> Result<Card, Error> {
    let text = |s: &str| (!s.trim().is_empty()).then(|| s.to_string());
    Ok(Card {
        name: text(&manifest.name),
        description: text(&manifest.description),
        category: manifest.category.as_deref().and_then(text),
        publisher: manifest
            .store
            .publisher
            .as_ref()
            .and_then(|p| text(&p.name)),
        keywords: manifest.store.keywords.clone(),
        logo,
        icon: manifest.icon.as_deref().and_then(text),
        // Text: the points are floats, which the signed metadata's canonical JSON refuses.
        mark: manifest
            .mark
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| Error::Invalid(format!("The package's mark cannot be published: {e}")))?,
        experimental: manifest.experimental,
        // Set by the caller (`--reviewed`), never by the author's manifest.
        reviewed: false,
    })
}
