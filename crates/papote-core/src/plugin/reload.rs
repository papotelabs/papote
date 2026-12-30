//! **Reload** of a plugin from its folder (wiki: Updates and distribution › Local folders;
//! Plugin runtime › As built: Reload).
//!
//! A plugin read from a local folder is rebuilt in place by its author; the server's catalogue
//! read its `plugin.json` once, at start. `plugin.reload` reads it again, puts it in force in
//! every workspace the plugin is added to (its processes restarted from a new dev copy) and
//! tells every window, which reloads the plugin's open views (`plugin.reloaded`).
//!
//! **Permissions.** A reload never widens a grant. What the new manifest asks for beyond a
//! workspace's grant is listed in the answer ([`ungranted`]); the plugin runs under its grant
//! as recorded until the person confirms them there (`plugin.grantNew`, [`grant_more`]), as an
//! update would ask only for what is new. Nothing is taken from a grant either: a manifest that
//! asks for less still runs under what the person granted. A copy the grant was not given to
//! (another folder, another install, a backend the plugin was added without) does not run under
//! it at all: that workspace is answered in [`PluginReload::held_back`].

use super::names::PluginId;
use super::permissions::{Permissions, ProgramPermissions, SecretDecl, ToolHome, parse_program};
use super::request_view::RequestView;
use crate::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// The server notification sent to every window once a plugin is reloaded.
pub const PLUGIN_RELOADED: &str = "plugin.reloaded";

/// `plugin.reloaded` params: the plugin whose manifest, views and processes were read and
/// started again. The shell forgets the plugin's cached view sources and reloads its open
/// views, in every workspace; its store page reads `plugin.details` again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PluginReloadedParams")]
pub struct PluginReloaded {
    /// The plugin's id.
    pub plugin: PluginId,
}

/// What the new manifest asks for in one workspace beyond the grant recorded there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UngrantedPermissions {
    /// A workspace the plugin is added to.
    pub workspace: WorkspaceSlug,
    /// Only what is new, never empty: confirmed with `plugin.grantNew` as it is here.
    pub permissions: Permissions,
    /// The new items, each in words with its size and a checkbox on the update card
    /// ([`crate::plugin::request_view`]); ticked but for the `optional` ones. Computed by the
    /// core from `permissions`, so [`PluginGrant`](super::added::PluginGrant) is never widened
    /// by it. Always sent; optional in TypeScript only so older callers type.
    #[serde(default)]
    #[ts(as = "Option<Vec<RequestView>>", optional)]
    pub requests: Vec<RequestView>,
}

/// `plugin.reload`'s answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PluginReloadResult")]
pub struct PluginReload {
    /// The plugin's id as its manifest says now (a folder refused before, keyed
    /// `folder:<name>`, is named by its id once its manifest reads).
    pub plugin: PluginId,
    /// Its version as its manifest says now.
    pub version: String,
    /// The workspaces whose grant lacks some of what the manifest asks for now, in the
    /// order of the workspaces; empty when every grant covers it. A workspace where the plugin
    /// is held back is not among them: nothing more is granted there.
    pub ungranted: Vec<UngrantedPermissions>,
    /// The workspaces where the plugin is added but does not run as it reads now, in the order
    /// of the workspaces, each with why and what to do: its grant there was given to another
    /// copy ([`super::grant_place::held_back_reason`]), or to a plugin without this backend or
    /// of another kind ([`super::added::BackendChanged`]). Empty when it runs everywhere it is
    /// added. Always sent; optional in TypeScript only so older callers type.
    #[serde(default)]
    #[ts(as = "Option<Vec<HeldBackIn>>", optional)]
    pub held_back: Vec<HeldBackIn>,
}

/// One workspace where a reloaded, updated or folder-read plugin is held back
/// ([`PluginReload::held_back`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HeldBackIn {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// Why it does not run there and what to do, in plain words.
    pub reason: String,
}

/// What `asked` (a manifest's `permissions`) holds that `granted` (a grant's) does not:
/// entries compared as written, programs by name (a changed version requirement is not a new
/// permission; a name granted only under `detect` and asked under `always` is), secrets by id.
pub fn ungranted(asked: &Permissions, granted: &Permissions) -> Permissions {
    fn missing(asked: &[String], granted: &[String]) -> Vec<String> {
        asked
            .iter()
            .filter(|a| !granted.contains(a))
            .cloned()
            .collect()
    }
    fn new_programs(asked: &[String], granted: &[String]) -> Vec<String> {
        asked
            .iter()
            .filter(|p| !granted.contains(&program_name(p)))
            .cloned()
            .collect()
    }
    let always: Vec<String> = granted
        .programs
        .always
        .iter()
        .map(|p| program_name(p))
        .collect();
    let mut any = always.clone();
    any.extend(granted.programs.detect.iter().map(|p| program_name(p)));
    let mut out = Permissions::default();
    out.files.read = missing(&asked.files.read, &granted.files.read);
    out.files.write = missing(&asked.files.write, &granted.files.write);
    out.files.cache = missing(&asked.files.cache, &granted.files.cache);
    out.programs.always = new_programs(&asked.programs.always, &always);
    out.programs.detect = new_programs(&asked.programs.detect, &any);
    // A tool folder is new when its program was not given it, even if the program was granted.
    let mut homes: BTreeMap<String, Vec<ToolHome>> = BTreeMap::new();
    for (program, tools) in asked.programs.homes.iter().flatten() {
        let have = granted.programs.homes_of(program);
        let new: Vec<ToolHome> = tools
            .iter()
            .copied()
            .filter(|t| !have.contains(t))
            .collect();
        if !new.is_empty() {
            homes.insert(program.clone(), new);
        }
    }
    out.programs.homes = (!homes.is_empty()).then_some(homes);
    out.network = missing(&asked.network, &granted.network);
    out.embed = missing(&asked.embed, &granted.embed);
    out.secrets = (asked.secrets.iter())
        .filter(|s| !granted.secrets.iter().any(|g| g.id == s.id))
        .cloned()
        .collect::<Vec<SecretDecl>>();
    out.host = (asked.host.iter())
        .filter(|h| !granted.host.contains(h))
        .copied()
        .collect();
    out
}

/// A program entry's name (`git` of `git>=2.40`); an entry that does not read is its own name.
fn program_name(entry: &str) -> String {
    parse_program(entry).map_or_else(|_| entry.to_owned(), |p| p.name)
}

/// Whether `p` asks for nothing.
pub fn is_empty(p: &Permissions) -> bool {
    *p == Permissions::default()
}

/// Adds `more` (an [`ungranted`] the person confirmed) to `granted`, each entry once; a
/// program asked under `always` that was granted under `detect` is moved to `always`.
pub fn grant_more(granted: &mut Permissions, more: &Permissions) {
    add_new(&mut granted.files.read, &more.files.read);
    add_new(&mut granted.files.write, &more.files.write);
    add_new(&mut granted.files.cache, &more.files.cache);
    grant_programs(&mut granted.programs, &more.programs);
    add_new(&mut granted.network, &more.network);
    add_new(&mut granted.embed, &more.embed);
    for secret in &more.secrets {
        if !granted.secrets.iter().any(|s| s.id == secret.id) {
            granted.secrets.push(secret.clone());
        }
    }
    add_new(&mut granted.host, &more.host);
}

/// [`grant_more`] of the programs: one asked under `always` leaves `detect`, and each tool
/// home is added to its program's.
fn grant_programs(granted: &mut ProgramPermissions, more: &ProgramPermissions) {
    let moved: Vec<String> = more.always.iter().map(|p| program_name(p)).collect();
    granted.detect.retain(|p| !moved.contains(&program_name(p)));
    add_new(&mut granted.always, &more.always);
    add_new(&mut granted.detect, &more.detect);
    for (program, tools) in more.homes.iter().flatten() {
        let homes = granted.homes.get_or_insert_with(BTreeMap::new);
        add_new(homes.entry(program.clone()).or_default(), tools);
    }
}

/// Adds each entry of `more` that `list` lacks, in order.
fn add_new<T: PartialEq + Clone>(list: &mut Vec<T>, more: &[T]) {
    for entry in more {
        if !list.contains(entry) {
            list.push(entry.clone());
        }
    }
}

#[cfg(test)]
#[path = "reload_tests.rs"]
mod tests;
