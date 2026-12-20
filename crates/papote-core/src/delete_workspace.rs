//! `papote.delete_workspace`: the Assistant deletes another workspace for the person, as
//! `workspace.delete` does, its folder moved to the Recycle Bin only when asked. Schema, checks,
//! the gate card and the result texts; the engine reads the state and applies them
//! (`engine/delete_workspace.rs`).
//!
//! The call is held on the core's confirmation gate at every approval level but one that never
//! asks (*Never ask*, where it runs at once; a Deny still refuses it): deleting a workspace is
//! hard to undo, and the card is built from the engine's state (its name, its conversations,
//! its folder), never from the agent's words.

use crate::card_text::{code_span, cut};
use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::ids::WorkspaceSlug;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const DELETE_WORKSPACE: &str = "papote.delete_workspace";

/// Description of `papote.delete_workspace`.
pub const DELETE_WORKSPACE_DESCRIPTION: &str = "Delete one of the person's workspaces. Call it \
ONLY when the person explicitly asked to delete that workspace; never to tidy up on your own. \
Its conversations move to \"No workspace\", kept whole. Its folder on this computer is kept \
unless `deleteFolder` is true: set it only when the person asked for the folder to go too, and \
it is then moved to the Recycle Bin. The person confirms on a card first (not on a level that \
never asks); a decline is an error with their reason. It cannot delete the workspace this conversation is in.";

/// Most characters of the workspace's name on the card's one-line `action`, so it stays within
/// [`crate::confirm::ACTION_MAX`] with the words around it.
const NAME_ON_CARD_MAX: usize = 90;

/// Most working folders listed by path on the card; past it, a count.
const WORKING_FOLDERS_LISTED: usize = 10;

/// The `inputSchema` of `papote.delete_workspace`.
pub fn delete_workspace_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["workspace"],
        "properties": {
            "workspace": { "type": "string", "minLength": 1,
                "description": "The slug of the workspace to delete (as in its address /w/<slug>)." },
            "deleteFolder": { "type": "boolean", "default": false,
                "description": "Also move the workspace's folder to the Recycle Bin. Only when \
    the person asked for the folder to be deleted too." }
        }
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DeleteInput {
    workspace: String,
    #[serde(default)]
    delete_folder: bool,
}

/// A `papote.delete_workspace` call, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteWorkspaceCall {
    /// The workspace to delete.
    pub workspace: WorkspaceSlug,
    /// Whether its folder goes to the Recycle Bin.
    pub delete_folder: bool,
}

/// Parses and checks a call. Errors are the result text for the model.
pub fn parse_delete_workspace(input: &Value) -> Result<DeleteWorkspaceCall, String> {
    let i: DeleteInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let workspace = WorkspaceSlug::parse(i.workspace.trim())
        .map_err(|e| format!("invalid params: workspace: {e}"))?;
    Ok(DeleteWorkspaceCall {
        workspace,
        delete_folder: i.delete_folder,
    })
}

/// What the gate card says of the workspace, read from the engine's state when it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionPlan {
    /// The workspace's name.
    pub name: String,
    /// How many conversations move to "No workspace".
    pub conversations: usize,
    /// Its folder, if it has one.
    pub folder: Option<String>,
    /// The working folders of its conversations, absolute, inside `folder`.
    pub working_folders: Vec<String>,
    /// Whether the call asks for the folder to go to the Recycle Bin.
    pub delete_folder: bool,
}

/// `n conversation(s) move(s)`.
fn conversations_move(n: usize) -> String {
    match n {
        1 => "1 conversation moves".into(),
        n => format!("{n} conversations move"),
    }
}

/// The gate card's data: `action` names the workspace, `details` (Markdown) says what moves and
/// what happens to the folder.
pub fn confirmation(plan: &DeletionPlan) -> ConfirmationData {
    let mut details = format!(
        "{} to \"No workspace\", with their messages.",
        conversations_move(plan.conversations)
    );
    match (&plan.folder, plan.delete_folder) {
        (Some(folder), true) => {
            details.push_str(&format!(
                "\n\nIts folder {} goes to the Recycle Bin, with everything in it, and can be \
                 restored from there.",
                code_span(folder)
            ));
            if !plan.working_folders.is_empty() {
                details.push_str("\n\nWorking folders inside it:\n");
                for wf in plan.working_folders.iter().take(WORKING_FOLDERS_LISTED) {
                    details.push_str(&format!("\n- {}", code_span(wf)));
                }
                let more = plan
                    .working_folders
                    .len()
                    .saturating_sub(WORKING_FOLDERS_LISTED);
                if more > 0 {
                    details.push_str(&format!("\n- and {more} more"));
                }
            }
        }
        (Some(folder), false) => details.push_str(&format!(
            "\n\nIts folder {} is kept on this computer.",
            code_span(folder)
        )),
        (None, _) => details.push_str("\n\nIt has no folder on this computer."),
    }
    ConfirmationData {
        source: ConfirmSource::Gate,
        action: format!(
            "Delete the workspace \"{}\"",
            cut(&plan.name, NAME_ON_CARD_MAX)
        ),
        details,
        why: ConfirmWhy::HardToUndo,
        tool: Some(DELETE_WORKSPACE.into()),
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

/// The result of a deletion; `trashed` is the folder moved to the Recycle Bin, if any.
pub fn deleted(name: &str, conversations: usize, trashed: Option<&str>) -> String {
    let moved = match conversations {
        1 => "1 conversation moved".to_owned(),
        n => format!("{n} conversations moved"),
    };
    let mut text = format!("Deleted the workspace \"{name}\"; {moved} to No workspace.");
    if let Some(folder) = trashed {
        text.push_str(&format!(
            " Its folder {folder} was moved to the Recycle Bin."
        ));
    }
    text
}

/// The error result for the calling conversation's own workspace.
pub fn own_workspace(name: &str) -> String {
    format!(
        "This conversation is in the workspace \"{name}\", so it cannot delete it. Tell the \
         person to delete it themselves with the Delete… item of the workspace's menu."
    )
}

/// The error result for a slug no workspace has.
pub fn unknown_workspace(slug: &WorkspaceSlug) -> String {
    format!("There is no workspace with the slug {slug}. Nothing was deleted.")
}

/// The error result while turns run or wait in the workspace: their titles.
pub fn running(name: &str, titles: &[String]) -> String {
    let list: Vec<String> = titles.iter().map(|t| format!("\"{t}\"")).collect();
    format!(
        "The workspace \"{name}\" was not deleted: a turn is in progress or waiting for the \
         person in {}. Ask the person to stop or answer it first.",
        list.join(", ")
    )
}

/// The error result while a plugin is being added or removed in the workspace.
pub fn plugin_change(name: &str) -> String {
    format!(
        "The workspace \"{name}\" was not deleted: a plugin is being added or removed there. \
         Try again once that is done."
    )
}

/// The refusal when the folder to move to the Recycle Bin is, or holds, the folder of other
/// workspaces (`others`, their names): the trash would take their files too.
pub fn holds_other_workspaces(name: &str, others: &[String]) -> String {
    let list: Vec<String> = others.iter().map(|t| format!("\"{t}\"")).collect();
    let whose = match list.as_slice() {
        [one] => format!("the workspace {one}"),
        many => format!("the workspaces {}", many.join(", ")),
    };
    format!(
        "The workspace \"{name}\" was not deleted: its folder is or holds the folder of \
         {whose}, which the Recycle Bin would take too. Nothing was changed. Delete it \
         without its folder, or delete those workspaces first."
    )
}

/// The error result when the Recycle Bin refused the folder: nothing was changed.
pub fn not_trashed(name: &str, message: &str) -> String {
    format!(
        "The workspace \"{name}\" was not deleted: its folder could not be moved to the \
         Recycle Bin: {message}. Nothing was changed. Ask the person whether to delete the \
         workspace without its folder."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(folder: Option<&str>, delete_folder: bool) -> DeletionPlan {
        DeletionPlan {
            name: "Site".into(),
            conversations: 3,
            folder: folder.map(str::to_owned),
            working_folders: vec!["/p/site/.wt/a".into()],
            delete_folder,
        }
    }

    #[test]
    fn parse_takes_a_slug_and_defaults_the_folder_to_kept() {
        let call = parse_delete_workspace(&json!({ "workspace": "site" })).unwrap();
        assert_eq!(call.workspace.as_str(), "site");
        assert!(!call.delete_folder);
        let call =
            parse_delete_workspace(&json!({ "workspace": "site", "deleteFolder": true })).unwrap();
        assert!(call.delete_folder);
        assert!(parse_delete_workspace(&json!({})).is_err());
        assert!(parse_delete_workspace(&json!({ "workspace": "Not A Slug" })).is_err());
        assert!(parse_delete_workspace(&json!({ "workspace": "site", "force": true })).is_err());
    }

    #[test]
    fn the_card_names_the_workspace_and_what_happens_to_the_folder() {
        let data = confirmation(&plan(Some("/p/site"), true));
        assert_eq!(data.action, "Delete the workspace \"Site\"");
        assert_eq!(data.why, ConfirmWhy::HardToUndo);
        assert_eq!(data.source, ConfirmSource::Gate);
        assert_eq!(data.tool.as_deref(), Some(DELETE_WORKSPACE));
        assert!(
            data.details
                .starts_with("3 conversations move to \"No workspace\"")
        );
        assert!(
            data.details
                .contains("Its folder ` /p/site ` goes to the Recycle Bin")
        );
        assert!(
            data.details.contains("- ` /p/site/.wt/a `"),
            "{}",
            data.details
        );

        let kept = confirmation(&plan(Some("/p/site"), false)).details;
        assert!(kept.contains("is kept on this computer"), "{kept}");
        assert!(!kept.contains(".wt/a"), "{kept}");
        let none = confirmation(&plan(None, true)).details;
        assert!(none.contains("no folder"), "{none}");
    }

    #[test]
    fn a_long_name_is_cut_on_the_action_and_backticks_stay_in_the_span() {
        let mut p = plan(Some("/p/a`b"), true);
        p.name = "x".repeat(200);
        let data = confirmation(&p);
        assert!(data.action.chars().count() <= crate::confirm::ACTION_MAX);
        assert!(data.details.contains("`` /p/a`b ``"), "{}", data.details);
    }

    #[test]
    fn the_result_counts_the_conversations_and_names_the_trashed_folder() {
        assert_eq!(
            deleted("Site", 1, None),
            "Deleted the workspace \"Site\"; 1 conversation moved to No workspace."
        );
        assert_eq!(
            deleted("Site", 2, Some("/p/site")),
            "Deleted the workspace \"Site\"; 2 conversations moved to No workspace. Its folder \
             /p/site was moved to the Recycle Bin."
        );
    }
}
