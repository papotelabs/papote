//! `papote.add_plugin_source` and `papote.reload_plugin_source`: the Assistant adds a plugin
//! folder of the workspace (by default its own power plugin, `.papote/plugin`) as a local folder
//! source of the Marketplace, as Settings › Marketplace › Add a source does, then reads it again
//! after it changed the plugin, as the source's **Reload** does. Schemas, checks, the gate card
//! and the result texts; the engine reads the disk and the sources through
//! [`crate::plugin::folder_sources::FolderSources`] and applies them
//! (`engine/add_plugin_source.rs`).
//!
//! Adding is held on the core's confirmation gate at every approval level but one that never
//! asks (*Never ask*, where it is added at once): a local folder's plugins can then be added to
//! any workspace, and a power plugin runs as the person. The card is built from what the engine read (the folder, its
//! `plugin.json`), never from the agent's words but the source's name. Reloading shows no card:
//! nothing new is granted, what a manifest asks for beyond its grants is only reported, each
//! item with the agent's next step ([`crate::permission_outcome`]).

use crate::card_text::{code_span, cut};
use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::ids::WorkspaceSlug;
use crate::permission_outcome::{Gap, gaps_text};
use crate::plugin::folder_sources::FolderRead;
use crate::plugin::granted_roots::is_network_path;
use crate::plugin::manifest::Manifest;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::HostOs;
use crate::plugin::sources::{check_name, is_reserved_label};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Component, Path};

/// Dotted name of the add tool.
pub const ADD_PLUGIN_SOURCE: &str = "papote.add_plugin_source";

/// Dotted name of the reload tool.
pub const RELOAD_PLUGIN_SOURCE: &str = "papote.reload_plugin_source";

/// The folder both tools read when no `path` or `source` is given: the workspace's own plugin,
/// relative to its folder.
pub const DEFAULT_FOLDER: &str = ".papote/plugin";

/// Description of `papote.add_plugin_source`.
pub const ADD_PLUGIN_SOURCE_DESCRIPTION: &str = "Add a plugin folder of this workspace as a \
local Marketplace source, so papote__search_plugins finds its plugin and papote__propose_plugin \
can add it. `path`: a folder inside the workspace's folder, relative to it (default \
`.papote/plugin`); it must hold a valid plugin.json. Never a URL or a repository: the person adds \
those in Settings › Marketplace. The person confirms on a card first (not on a level that never \
asks, where it is added at once); a decline is an error with their reason. Answers the source's id and the plugin it offers: propose that plugin's \
id next. After you change or rebuild the plugin, read it again with \
papote__reload_plugin_source.";

/// Description of `papote.reload_plugin_source`.
pub const RELOAD_PLUGIN_SOURCE_DESCRIPTION: &str = "Read a local folder source of this \
workspace again after you changed or rebuilt its plugin, as the source's Reload button does. \
`source`: the source id papote__add_plugin_source answered (default: the source reading the \
workspace's `.papote/plugin`). Answers each plugin read with its version, and each item it now \
asks for beyond its grant in this workspace with your next step: what \
papote__request_permission would do with it at your approval level (add it at once, or ask the \
person on a card), or that only the person can add it (your level refuses, or they blocked \
it). Nothing is granted by the reload itself: until an item is granted the plugin runs without \
it. Your approval level judges the reload: small for a sandboxed plugin, large for one with a \
native backend, which then asks the person on a card at every level that asks at all.";

/// Most characters of the folder on the card's one-line `action`, so it stays within
/// [`crate::confirm::ACTION_MAX`] with the words around it.
const FOLDER_ON_CARD_MAX: usize = 70;

/// What the card says of a power plugin: the words of the add card's sandbox line
/// (`shell/src/state/sandboxLines.ts`).
pub const POWER_LINE: &str = "**Power plugin**: runs on your computer as you, with no Papote \
sandbox. It can read, change and send anything you can; the permissions listed are not \
enforced.";

/// The `inputSchema` of `papote.add_plugin_source`.
pub fn add_plugin_source_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "path": { "type": "string", "minLength": 1,
                "description": "The plugin's folder, inside the workspace's folder, relative to \
    it. Default `.papote/plugin`." },
            "name": { "type": "string", "minLength": 1,
                "description": "The source's name in Settings › Marketplace. Default: the \
    plugin's name from its plugin.json." }
        }
    })
}

/// The `inputSchema` of `papote.reload_plugin_source`.
pub fn reload_plugin_source_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "source": { "type": "string", "minLength": 1,
                "description": "The source's id, as papote__add_plugin_source answered it. \
    Default: the source reading the workspace's `.papote/plugin`." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddInput {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReloadInput {
    #[serde(default)]
    source: Option<String>,
}

/// A `papote.add_plugin_source` call, checked as written (the disk is read by the engine).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddPluginSourceCall {
    /// The folder as given, trimmed: relative to the workspace's folder, or absolute; never a
    /// URL or a network path.
    pub path: String,
    /// The source's name as given, trimmed; `None`: from the plugin.
    pub name: Option<String>,
}

/// Parses and checks a `papote.add_plugin_source` call. Errors are the result text for the
/// model: a URL, a network (UNC) or verbatim path, a NUL.
pub fn parse_add_plugin_source(input: &Value) -> Result<AddPluginSourceCall, String> {
    let i: AddInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let path = i.path.as_deref().map(str::trim).unwrap_or(DEFAULT_FOLDER);
    let path = if path.is_empty() {
        DEFAULT_FOLDER
    } else {
        path
    };
    if path.contains("://") {
        return Err(format!(
            "invalid params: path: {path} is an address, not a folder. This tool adds a folder \
             of this workspace; a repository or a URL is added by the person in Settings › \
             Marketplace › Add a source."
        ));
    }
    if is_network_path(path) {
        return Err(format!(
            r"invalid params: path: {path} is a network (UNC) or \\?\ path, which is never read. Give a folder inside the workspace's folder."
        ));
    }
    if path.contains('\0') {
        return Err("invalid params: path: it holds a NUL character".into());
    }
    let name = i
        .name
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty());
    Ok(AddPluginSourceCall {
        path: path.to_owned(),
        name,
    })
}

/// Parses a `papote.reload_plugin_source` call: the source id given, trimmed, or `None` for the
/// workspace's `.papote/plugin`.
pub fn parse_reload_plugin_source(input: &Value) -> Result<Option<String>, String> {
    let i: ReloadInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    Ok(i.source
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty()))
}

/// Whether `folder` is `root` or lies inside it, folder by folder (both canonical), regardless
/// of letter case on Windows.
pub fn inside(folder: &Path, root: &Path) -> bool {
    crate::plugin::root_paths::within(folder, root, HostOs::current())
}

/// `folder` relative to `root`, which holds it ([`inside`]), with `/` between folders; `.` for
/// `root` itself.
pub fn relative(folder: &Path, root: &Path) -> String {
    let parts: Vec<String> = folder
        .components()
        .skip(root.components().count())
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    match parts.is_empty() {
        true => ".".into(),
        false => parts.join("/"),
    }
}

/// Whether two folder addresses name the same folder as a source compares them: trimmed,
/// without trailing separators, case folded.
pub fn same_folder(a: &str, b: &str) -> bool {
    let same = crate::plugin::sources_edit::same_address;
    same(a) == same(b)
}

/// Why `name` cannot name a source; `None` when it can.
fn name_fault(name: &str) -> Option<String> {
    if let Err(e) = check_name(name) {
        return Some(e);
    }
    is_reserved_label(name).then(|| format!("{name:?} is reserved to Papote"))
}

/// The source's name: `given`, else the plugin's name, else the folder's own name. A `given`
/// name that does not fit is refused with why; a default that does not fit falls back to the
/// next.
pub fn source_name(
    given: Option<&str>,
    manifest: &Manifest,
    folder: &Path,
) -> Result<String, String> {
    if let Some(name) = given {
        return match name_fault(name) {
            None => Ok(name.to_owned()),
            Some(why) => Err(format!(
                "invalid params: name: {why}. Give another name, or none to use the plugin's."
            )),
        };
    }
    let folder_name = folder.file_name().map(|n| n.to_string_lossy().into_owned());
    [Some(manifest.name.trim().to_owned()), folder_name]
        .into_iter()
        .flatten()
        .find(|n| name_fault(n).is_none())
        .ok_or_else(|| {
            "neither the plugin's name nor the folder's can name a source: give a `name`".into()
        })
}

/// What the gate card says, read by the engine when it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddPlan {
    /// The folder, absolute and canonical, as the source will read it.
    pub folder: String,
    /// The folder relative to the workspace's folder (`.papote/plugin`).
    pub relative: String,
    /// The source's name.
    pub name: String,
    /// The plugin's id, from its `plugin.json`.
    pub plugin: PluginId,
    /// The plugin's name, from its `plugin.json`.
    pub plugin_name: String,
    /// The plugin's version, from its `plugin.json`.
    pub version: String,
    /// The plugin is a power plugin: it runs as the person, with no sandbox.
    pub power: bool,
}

/// The gate card's data: `action` names the folder, `details` (Markdown) the folder, the plugin
/// and what adding a source does and does not do.
pub fn confirmation(plan: &AddPlan) -> ConfirmationData {
    let mut details = format!(
        "Papote will read the plugins of the folder {} in place, as a local Marketplace \
         source named {}. Its plugins show as \"local\".\n\nIt holds the plugin {} ({}), \
         version {}.",
        code_span(&plan.folder),
        code_span(&cut(&plan.name, FOLDER_ON_CARD_MAX)),
        code_span(&cut(&plan.plugin_name, FOLDER_ON_CARD_MAX)),
        code_span(plan.plugin.as_str()),
        code_span(&cut(&plan.version, FOLDER_ON_CARD_MAX)),
    );
    if plan.power {
        details.push_str("\n\n");
        details.push_str(POWER_LINE);
    }
    details.push_str(
        "\n\nAdding the source does not add the plugin to any workspace: that is a separate \
         card, with its permissions.",
    );
    ConfirmationData {
        source: ConfirmSource::Gate,
        action: format!(
            "Add the folder {} as a plugin source",
            cut(&plan.relative, FOLDER_ON_CARD_MAX)
        ),
        details,
        why: ConfirmWhy::GrantsReach,
        tool: Some(ADD_PLUGIN_SOURCE.into()),
        host: None,
        first_use: false,
        plugin: None,
        target: None,
        warnings: Vec::new(),
        type_to_confirm: None,
        choices: Vec::new(),
        plans: None,
        account_card: false,
    }
}

/// The refusal when the conversation's workspace has no folder.
pub const NO_FOLDER: &str = "This workspace has no folder on this computer, so it has no plugin \
folder to add. Nothing was changed.";

/// The refusal when nothing is at `folder`.
pub fn missing(folder: &str) -> String {
    format!(
        "There is no folder {folder}. Write the plugin there first (its plugin.json at least), \
         then call this again."
    )
}

/// The refusal when `folder` is a file.
pub fn not_a_folder(folder: &str) -> String {
    format!(
        "{folder} is a file, not a folder: give the plugin's folder, which holds its plugin.json."
    )
}

/// The refusal when `folder` lies outside the workspace's folder `root` (once links and `..`
/// are resolved).
pub fn outside(folder: &str, root: &str) -> String {
    format!(
        "{folder} is not inside this workspace's folder {root}. Only a folder of this workspace \
         can be added; the person adds any other in Settings › Marketplace › Add a source."
    )
}

/// The refusal when `folder` has no `plugin.json`.
pub fn no_manifest(folder: &str) -> String {
    format!("There is no plugin.json in {folder}. Write it, then call this again.")
}

/// The refusal when `plugin.json` does not read: `error` says why.
pub fn bad_manifest(error: &str) -> String {
    format!("plugin.json is not a valid manifest: {error}. Fix it, then call this again.")
}

/// The refusal when the source `id` already reads the folder.
pub fn already_a_source(id: &str) -> String {
    format!(
        "The folder is already the source {id}; use papote__reload_plugin_source {{ \"source\": \
         \"{id}\" }} to read it again."
    )
}

/// The refusal when a plugin with the id `plugin` is already there (installed, or read from
/// another source): a folder source could not take that id without inheriting the plugin's
/// grants in every workspace.
pub fn id_taken(plugin: &str) -> String {
    format!(
        "A plugin with the id {plugin} is already installed or offered by another source, so \
         this folder cannot be added as a source: its plugin.json would take over that plugin's \
         permissions. Give its plugin.json another id, then call this again."
    )
}

/// The result of the source `id` added for `plan`, whose first read is `read`; an error when
/// the plan's plugin was not read (refused, or another plugin found).
pub fn added(id: &str, plan: &AddPlan, read: &FolderRead) -> (String, bool) {
    let mut text = format!(
        "Added the source {id} (\"{}\") reading {}.",
        plan.name, plan.folder
    );
    let offered = read.plugins.iter().find(|p| p.plugin == plan.plugin);
    match offered {
        Some(p) => text.push_str(&format!(
            " It offers: {} {}. Propose it now with papote__propose_plugin {{ \"id\": \"{}\" }}; \
             papote__search_plugins finds it from now on.",
            p.plugin, p.version, p.plugin
        )),
        None => text.push_str(&format!(
            " But its plugin {} was not read, so it is not offered.",
            plan.plugin
        )),
    }
    push_refused(&mut text, &read.refused);
    if offered.is_none() {
        text.push_str(&format!(
            " Fix the plugin, then read it again with papote__reload_plugin_source {{ \
             \"source\": \"{id}\" }}."
        ));
    }
    (text, offered.is_none())
}

/// The result of the source `id` read again from a conversation of the workspace `here`: each
/// plugin with its version, then what it asks for beyond its grants; an error when a plugin
/// folder was refused.
///
/// `gaps` holds, by plugin id, the items a plugin asks for that its grant in `here` lacks, each
/// with what `papote.request_permission` would come to at the conversation's level
/// ([`crate::permission_outcome`]): the result says that next step item by item, so the agent
/// asks rather than send the person to the plugin's settings. What only the person's page can
/// confirm there (an optional item, a tool folder) and what is missing in other workspaces,
/// which no call from this one can grant, are said as such.
pub fn reloaded(
    id: &str,
    read: &FolderRead,
    here: &WorkspaceSlug,
    gaps: &BTreeMap<String, Vec<Gap>>,
) -> (String, bool) {
    let mut text = match read.plugins.as_slice() {
        [] => format!("Read the source {id} again: no plugin was read."),
        plugins => {
            let list: Vec<String> = plugins
                .iter()
                .map(|p| format!("{} {}", p.plugin, p.version))
                .collect();
            format!("Read the source {id} again: {}.", list.join(", "))
        }
    };
    for p in &read.plugins {
        let plugin = p.plugin.as_str();
        let listed = gaps.get(plugin).and_then(|g| gaps_text(plugin, g));
        if let Some(lines) = &listed {
            text.push('\n');
            text.push_str(lines);
        } else if p.ungranted.iter().any(|u| u.workspace == *here) {
            text.push_str(&format!(
                "\n{plugin} asks for more than it is granted in this workspace (an optional \
                 item, or a tool folder of a program): the person confirms that in the \
                 plugin's settings; until then it runs with what was granted."
            ));
        }
        let elsewhere: Vec<String> = p
            .ungranted
            .iter()
            .filter(|u| u.workspace != *here)
            .map(|u| u.workspace.to_string())
            .collect();
        if !elsewhere.is_empty() {
            text.push_str(&format!(
                "\n{plugin} asks for more than it is granted in {}: nothing you call here \
                 grants it there; a conversation of that workspace asks for it, or the person \
                 confirms it in the plugin's settings there.",
                match elsewhere.as_slice() {
                    [one] => format!("the workspace {one}"),
                    many => format!("the workspaces {}", many.join(", ")),
                }
            ));
        }
    }
    push_refused(&mut text, &read.refused);
    (text, !read.refused.is_empty())
}

/// `refused` plugin folders, with why, after `text`.
fn push_refused(text: &mut String, refused: &[String]) {
    if refused.is_empty() {
        return;
    }
    text.push_str(" Refused:");
    for why in refused {
        text.push_str(&format!("\n- {why}"));
    }
}

/// The refusal when no source reads the workspace's `.papote/plugin` (`folder`).
pub fn no_default_source(folder: &str) -> String {
    format!(
        "No source reads {folder}. Add it first with papote__add_plugin_source, or give the \
         `source` to read."
    )
}

/// The refusal for a source id no source has.
pub fn unknown_source(id: &str) -> String {
    format!("There is no source {id}. Give the id papote__add_plugin_source answered.")
}

/// The refusal for a source that is not a local folder.
pub fn not_local(id: &str) -> String {
    format!(
        "The source {id} is not a local folder: only a local folder of this workspace is read \
         again here."
    )
}

/// The refusal for a local folder source that is off.
pub fn source_off(id: &str) -> String {
    format!(
        "The source {id} is off, so its plugins are not loaded. Ask the person to turn it on in \
         Settings › Marketplace."
    )
}

#[cfg(test)]
#[path = "add_plugin_source_tests.rs"]
mod tests;
