//! Absolute folder settings: `"format": "path"` with `"pathScope": "absolute"` and
//! `"pathAccess": "read" | "write"` (wiki: Plugin manifest › 8. Settings). A plugin that works on
//! a folder outside the workspace (a "repositories folder") names it so; the person picks it on
//! the settings page.
//!
//! Three rules make it safe:
//! - **Never from the settings file.** The value is this computer's (a path on the person's
//!   disk), so it lives in Papote's own store ([`super::local`]), never in the workspace folder a
//!   clone brings: a repository cannot point a plugin at a folder.
//! - **Never without its grant.** Saving it needs the plugin's Granted list to hold
//!   `files.read:<folder>` or `files.write:<folder>` ([`grant_item`], [`grant_state`]); the save
//!   is refused until the person accepts that item on a card, and `files.write` outside the
//!   workspace is large.
//! - **Never too wide.** The folder must exist ([`FolderProbe`], the adapter's disk check) and
//!   must not be a drive or file system root, the home folder or a folder around it, or reach
//!   Papote's app data ([`judge`]).
//!
//! Only the person sets it: through `plugin.settings.set` from the shell. No agent tool writes
//! plugin settings, and the core's own save of `allowedHosts` ([`super::service::SettingsService::set`])
//! refuses such a key.

use super::path_format::{MAX_PATH, PATH_FORMAT, PathMode};
use super::schema::{SettingSchema, SettingType};
use crate::permission_items::{Act, Decision, Item};
use crate::plugin::added::PluginGrant;
use crate::plugin::granted_roots::is_network_path;
use crate::plugin::permissions::HostOs;
use crate::plugin::root_paths::{reaches_app_data, within};
use crate::plugin::unusable::{HostHome, HostPlace};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

/// Where a `path` setting's value lies (`pathScope`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PathScope {
    /// Relative to the workspace folder, kept in the settings file (the default).
    #[default]
    Workspace,
    /// An absolute folder of this computer, kept in Papote's own store and granted on a card.
    Absolute,
}

/// What a plugin may do in an absolute folder setting's folder (`pathAccess`): the grant item
/// saving it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PathAccess {
    /// `files.read:<folder>`.
    Read,
    /// `files.write:<folder>` (large outside the workspace).
    Write,
}

impl PathAccess {
    /// The item kind's name, `files.read` or `files.write`.
    pub fn kind_name(self) -> &'static str {
        match self {
            PathAccess::Read => "files.read",
            PathAccess::Write => "files.write",
        }
    }
}

/// Whether `schema` is an absolute folder setting.
pub fn is_absolute(schema: &SettingSchema) -> bool {
    schema.path_scope == Some(PathScope::Absolute)
}

/// The keywords of `pathScope` and `pathAccess`: only with `"format": "path"`; `pathAccess` only
/// with `"pathScope": "absolute"`, which needs it, a `string` (one folder, one grant, so never
/// a list or an item of one), `"pathMode": "folder"`, and no `default`, `enum`, `oneOf`,
/// `pattern`, `pathExtensions` or `sensitive`: the person picks the folder, and the grant card
/// is its guard.
pub(super) fn check_keywords(schema: &SettingSchema, item: bool) -> Result<(), String> {
    let is_path = schema.format.as_deref() == Some(PATH_FORMAT);
    if !is_path {
        if schema.path_scope.is_some() || schema.path_access.is_some() {
            return Err("`pathScope` and `pathAccess` need `\"format\": \"path\"`".into());
        }
        return Ok(());
    }
    if !is_absolute(schema) {
        if schema.path_access.is_some() {
            return Err("`pathAccess` needs `\"pathScope\": \"absolute\"`".into());
        }
        return Ok(());
    }
    if item || schema.kind != SettingType::String {
        return Err(
            "`\"pathScope\": \"absolute\"` is for one `\"type\": \"string\"`: one folder, one grant"
                .into(),
        );
    }
    if schema.path_mode != Some(PathMode::Folder) {
        return Err("`\"pathScope\": \"absolute\"` needs `\"pathMode\": \"folder\"`".into());
    }
    if schema.path_access.is_none() {
        return Err(
            "`\"pathScope\": \"absolute\"` needs `\"pathAccess\"`: \"read\" or \"write\"".into(),
        );
    }
    let extra = schema.default.is_some()
        || schema.allowed.is_some()
        || schema.one_of.is_some()
        || schema.pattern.is_some()
        || schema.path_extensions.is_some()
        || schema.sensitive;
    if extra {
        return Err(
            "an absolute folder takes no `default`, `enum`, `oneOf`, `pattern`, \
             `pathExtensions` or `sensitive`: the person picks it, and its grant card guards it"
                .into(),
        );
    }
    Ok(())
}

/// Whether `path` reads as an absolute folder of `os`, lexically: at most [`MAX_PATH`] bytes, no
/// control character, not a network path, absolute (`C:\…` or `C:/…` on Windows, `/…`
/// elsewhere), no `..` segment and no `*` (a grant item would read it as a glob).
pub fn check_absolute(path: &str, os: HostOs) -> Result<(), String> {
    if path.len() > MAX_PATH {
        return Err(format!("a path over {MAX_PATH} bytes"));
    }
    if path.chars().any(char::is_control) {
        return Err("a path with a control character".into());
    }
    if is_network_path(path) {
        return Err(format!(
            r"{path:?} is a \\?\ or network (UNC) path, which is not accepted"
        ));
    }
    let absolute = match os {
        HostOs::Windows => {
            let b = path.as_bytes();
            b.len() >= 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && matches!(b[2], b'\\' | b'/')
        }
        HostOs::Unix => path.starts_with('/'),
    };
    if !absolute {
        return Err(format!("{path:?} is not an absolute path"));
    }
    if path.split(['/', '\\']).any(|s| s == "..") {
        return Err(format!("{path:?} has a '..' segment"));
    }
    if path.contains('*') {
        return Err(format!(
            "{path:?} has a '*', which a grant would read as a pattern"
        ));
    }
    Ok(())
}

/// Refuses a folder too wide to give a plugin: a drive or the file system's root, the home
/// folder or a folder around it, or one that reaches Papote's app data (the start's own rule,
/// [`reaches_app_data`]: is, contains or lies inside it). `folder` is the folder as the disk
/// resolved it ([`FolderProbe::folder`]), so a link cannot dress up a root.
pub fn judge(folder: &Path, place: &HostPlace) -> Result<(), String> {
    let shown = folder.display();
    if folder.parent().is_none() {
        return Err(format!(
            "{shown} is a drive or the file system's root, too wide to give a plugin: pick a \
             folder inside it"
        ));
    }
    if let HostHome::At(home) = &place.home
        && within(home, folder, place.os)
    {
        return Err(format!(
            "{shown} is your home folder or holds it, too wide to give a plugin: pick a folder \
             inside it"
        ));
    }
    if let Some(app_data) = &place.app_data
        && reaches_app_data(folder, app_data, &[], place.os)
    {
        return Err(format!(
            "{shown} reaches Papote's own data folder, which no plugin is given"
        ));
    }
    Ok(())
}

/// The item saving `folder` needs: `files.read:<folder>` or `files.write:<folder>`, its
/// separators made `/` and, on Windows, lower case (as every file item is).
pub fn grant_item(access: PathAccess, folder: &str, os: HostOs) -> Result<Item, String> {
    let text = format!("{}:{}", access.kind_name(), folder.replace('\\', "/"));
    let item = Item::parse_for(&text, os).map_err(|e| e.to_string())?;
    if item.is_glob() {
        return Err(format!("{text} would be a pattern, not one folder"));
    }
    Ok(item)
}

/// What `grant` says of an absolute folder setting whose item is `item` ([`grant_item`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantState {
    /// A granted file root that is a value, not a glob (the runner opens only those) covers it:
    /// for `read`, a `files.read` or a `files.write` one; for `write`, a `files.write` one.
    Granted,
    /// The Blocked list covers it: the person said **Never**.
    Blocked,
    /// Neither: saving it needs the person to grant `item`.
    NotListed,
}

/// Whether `grant` already lets the plugin reach `item`'s folder ([`GrantState`]).
pub fn grant_state(grant: &PluginGrant, item: &Item) -> GrantState {
    if let Ok(act) = Act::new(item.clone())
        && grant.decide(&act) == Decision::Blocked
    {
        return GrantState::Blocked;
    }
    let as_write = Item::parse(&format!("files.write:{}", item.target())).ok();
    let covered = grant.granted_items().iter().any(|g| {
        !g.is_glob() && (g.covers(item) || as_write.as_ref().is_some_and(|w| g.covers(w)))
    });
    if covered {
        GrantState::Granted
    } else {
        GrantState::NotListed
    }
}

/// The disk check of a folder setting, in the adapter (the core reads no disk).
#[async_trait]
pub trait FolderProbe: Send + Sync {
    /// `path` resolved (links followed) to the folder it names, in the form to show (on Windows
    /// without a `\\?\` prefix), or why not: it does not exist, cannot be read or is not a
    /// folder. Called after [`check_absolute`], so never with a network path.
    async fn folder(&self, path: &str) -> Result<String, String>;
}
