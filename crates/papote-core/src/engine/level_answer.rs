//! What the program and host cards of `papote.run_trimmed` write (spec: Approval levels per
//! workspace › Cards). Papote keeps no grant of its own, so their answers change the workspace's
//! levels instead:
//!
//! - **Always allow** adds an allow row (the item, any size) at index 0 of the rules of the level
//!   the conversation runs on, in its workspace only: above the level's other rules, below the
//!   locked rows and Always deny. A glob item (`network:http://127.0.0.1:*`) goes just below
//!   the last Deny rule that may overlap it instead, so a narrower Deny keeps winning. Nothing
//!   is added when the same row is there already.
//! - **Never** adds the item to the workspace's Always deny list, once.
//!
//! The gate's card of a command offers these as picks (`allow-once`, `always-allow`, `never`);
//! the `permission-refused` card raised after a run for a host does through its own buttons
//! ([`super::refused`]). Both take the security settings' lock, as Settings does.

use super::command::{PICK_ALLOW_ONCE, PICK_ALWAYS_ALLOW, PICK_NEVER};
use super::{Engine, EngineError};
use crate::approval_levels::{LevelScope, resolve};
use crate::confirm::{
    ConfirmChoice, ConfirmDecision, ConfirmationData, ConfirmationOutcome, outcome_of,
};
use crate::conversation::Conversation;
use crate::ids::WorkspaceSlug;
use crate::permission_items::{Item, Rule, SizeCondition, State};

/// The allow row **Always allow** puts first.
fn allow_row(item: Item) -> Rule {
    Rule {
        item,
        size: SizeCondition::Any,
        state: State::Allow,
        once_a_turn: false,
    }
}

impl Engine {
    /// **Always allow** `item` for `conv`: an allow row at the top of the level it runs on, in
    /// its workspace. Answers the level's name.
    ///
    /// # Errors
    /// [`EngineError::Conflict`] for a conversation in no workspace; the level's own checks
    /// ([`EngineError::Invalid`] past its most rules).
    pub(super) async fn allow_in_level(
        &self,
        conv: &Conversation,
        item: Item,
    ) -> Result<String, EngineError> {
        let ws = conv.workspace.as_ref().ok_or_else(|| {
            EngineError::Conflict("this conversation has no workspace to allow it in".into())
        })?;
        let scope = LevelScope::Workspace(ws.clone());
        let _edit = self.edit_security().await;
        let stored = self.levels.levels(&scope).await?;
        let mut level = resolve(&conv.choice().approval_mode, &stored);
        // A glob goes just below the last Deny row that may overlap it, so a narrower Deny
        // (rules are first-match) still wins; any other item goes first.
        let at = if item.is_glob() {
            level
                .rules
                .iter()
                .rposition(|r| r.state == State::Deny && r.item.may_overlap(&item))
                .map_or(0, |i| i + 1)
        } else {
            0
        };
        let row = allow_row(item);
        if level.rules.get(at) != Some(&row) {
            level.rules.insert(at, row);
            self.save_level_held(&scope, level.clone()).await?;
        }
        Ok(level.name)
    }

    /// **Never** for `item` in `workspace`: it joins the workspace's Always deny list, once.
    pub(super) async fn deny_always(
        &self,
        workspace: &WorkspaceSlug,
        item: Item,
    ) -> Result<(), EngineError> {
        let scope = LevelScope::Workspace(workspace.clone());
        let _edit = self.edit_security().await;
        let mut items = self.levels.always_deny(&scope).await?;
        if !items.contains(&item) {
            items.push(item);
            self.save_always_deny_held(&scope, items).await?;
        }
        Ok(())
    }

    /// The outcome of an answer to a gate's card of a command, which lists the three picks:
    /// **Allow once** runs the call, **Always allow** writes the allow row then runs it,
    /// **Never** writes Always deny and refuses it (a decline that names the pick); **Decline**
    /// (Cancel) is a decline with the person's reason.
    ///
    /// A pick sent with **Decline** is ignored, as on a plugin's card.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for a pick the card does not list, a Confirm without one, or
    /// **Always allow** as a button (it is a pick here).
    pub(super) async fn answer_command_gate(
        &self,
        conv: &Conversation,
        data: &ConfirmationData,
        choice: ConfirmChoice,
        reason: Option<&str>,
        pick: Option<&str>,
    ) -> Result<ConfirmationOutcome, EngineError> {
        let invalid = |why: &str| Err(EngineError::Invalid(why.to_owned()));
        let pick = match (choice, pick) {
            (ConfirmChoice::Decline, _) => {
                return outcome_of(choice, reason).map_err(EngineError::Invalid);
            }
            (ConfirmChoice::Confirm, Some(pick)) if data.choices.iter().any(|c| c.id == pick) => {
                pick
            }
            (ConfirmChoice::Confirm, Some(other)) => {
                return invalid(&format!("{other:?} is not one of the card's choices"));
            }
            (ConfirmChoice::Confirm, None) => return invalid("pick one of the card's choices"),
            (ConfirmChoice::AlwaysAllow, _) => {
                return invalid("this card's Always allow is one of its choices: pick it");
            }
        };
        let item = || {
            data.target
                .as_deref()
                .and_then(|t| Item::parse(t).ok())
                .ok_or_else(|| EngineError::Invalid("this card names no item".into()))
        };
        let decision = match pick {
            PICK_ALLOW_ONCE => ConfirmDecision::Confirmed,
            PICK_ALWAYS_ALLOW => {
                self.allow_in_level(conv, item()?).await?;
                ConfirmDecision::AlwaysAllowed
            }
            PICK_NEVER => {
                let ws = conv.workspace.as_ref().ok_or_else(|| {
                    EngineError::Conflict("this conversation has no workspace to deny it in".into())
                })?;
                self.deny_always(ws, item()?).await?;
                ConfirmDecision::Declined
            }
            other => return invalid(&format!("{other:?} is not one of the card's choices")),
        };
        Ok(ConfirmationOutcome {
            decision,
            reason: None,
            pick: Some(pick.to_owned()),
        })
    }
}
