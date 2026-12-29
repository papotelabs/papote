//! The result texts of `papote.add_plugin_source` and `papote.reload_plugin_source` once the
//! folder was read: what it offers, what a plugin asks for beyond its grants, the folders
//! refused, and where a plugin is **held back**: its grant there was given to another copy, or
//! to the plugin without the backend it has now, so it does not run there until it is removed
//! and added again. A child of [`super`].

use super::AddPlan;
use crate::ids::WorkspaceSlug;
use crate::permission_outcome::{Gap, gaps_text};
use crate::plugin::folder_sources::FolderRead;
use crate::plugin::reload::PluginReload;
use std::collections::BTreeMap;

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
    for p in &read.plugins {
        push_held_back(&mut text, p, None);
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
/// plugin with its version, then what it asks for beyond its grants, and where it is held
/// back; an error when a plugin folder was refused.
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
        push_held_back(&mut text, p, Some(here));
    }
    push_refused(&mut text, &read.refused);
    (text, !read.refused.is_empty())
}

/// Each workspace where `p` is held back, with why and what to do, after `text`. `here` is the
/// conversation's workspace, when it has one.
pub(super) fn push_held_back(text: &mut String, p: &PluginReload, here: Option<&WorkspaceSlug>) {
    let plugin = p.plugin.as_str();
    for held in &p.held_back {
        let reason = &held.reason;
        if here == Some(&held.workspace) {
            text.push_str(&format!(
                "\n{plugin} does not run in this workspace: {reason}. Until then nothing of it \
                 runs here: no tools, views or process."
            ));
        } else {
            text.push_str(&format!(
                "\n{plugin} does not run in the workspace {}: {reason}. Nothing you call here \
                 changes that: the person removes it there and adds it again.",
                held.workspace
            ));
        }
    }
}

/// `refused` plugin folders, with why, after `text`.
pub(super) fn push_refused(text: &mut String, refused: &[String]) {
    if refused.is_empty() {
        return;
    }
    text.push_str(" Refused:");
    for why in refused {
        text.push_str(&format!("\n- {why}"));
    }
}
