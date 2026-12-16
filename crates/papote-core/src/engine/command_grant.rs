//! The core's own workspace grant from the engine's side: what **Allow once** lent the
//! command tool for a turn, **Always allow** writing the grant, Settings › This workspace
//! reading and changing it, and the panel reading a saved output.

use super::{Engine, EngineError};
use crate::command::CommandPorts;
use crate::command::grant::{CoreGrantChange, CoreGrantView};
use crate::command::output::{OutputId, SavedOutput};
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::not_found::NotFoundReason;
use crate::permission_items::{Act, Item, Kind};
use crate::plugin::permissions_view::{self, PermissionsView};
use crate::plugin::refused::Addition;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use ts_rs::TS;

/// Most lines one `conversation.output` returns.
pub const OUTPUT_PAGE_LINES: usize = 5_000;

/// What **Allow once** lent the core in one turn.
#[derive(Debug, Default)]
pub(super) struct CoreLent {
    /// Program names, with where each was found when lent.
    pub programs: Vec<(String, Option<PathBuf>)>,
    /// Network entries.
    pub hosts: Vec<String>,
}

/// The hosts a command's proxy credential allows (the grant's, then those `lent` adds) and the
/// items it refuses: the grant's Blocked ones and the workspace's `always_deny` `network`
/// items, so a `*.` entry refuses the hosts they name. Always deny wins over a grant or a
/// loan: a host it covers is left out of the allowed ones.
pub(super) fn network_reach(
    grant: &crate::command::grant::CoreGrant,
    lent: &CoreLent,
    always_deny: &[Item],
) -> (Vec<String>, Vec<Item>) {
    let mut network = grant.network.clone();
    network.extend(
        lent.hosts
            .iter()
            .filter(|h| !grant.network.contains(h))
            .cloned(),
    );
    let denied = |entry: &String| {
        Act::parse(&format!("network:{entry}"))
            .is_ok_and(|act| always_deny.iter().any(|d| d.covers(act.item())))
    };
    network.retain(|entry| !denied(entry));
    let mut blocked = grant.blocked.clone();
    for item in always_deny {
        if item.kind() == Kind::Network && !blocked.contains(item) {
            blocked.push(item.clone());
        }
    }
    (network, blocked)
}

/// Lines of a saved output, for the panel (`conversation.output`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OutputPage {
    /// The output.
    pub output: OutputId,
    /// What ran.
    pub argv: Vec<String>,
    /// The real exit code; `null` on a timeout.
    pub exit_code: Option<i32>,
    /// Lines in the whole output.
    #[ts(type = "number")]
    pub total_lines: u64,
    /// The first line given, 1-based (1 for an empty output).
    #[ts(type = "number")]
    pub from: u64,
    /// The last line given (0 for an empty output).
    #[ts(type = "number")]
    pub to: u64,
    /// Lines `from` to `to`, joined with `\n`, unnumbered.
    pub text: String,
}

impl Engine {
    pub(super) fn command_ports(&self) -> Result<Arc<CommandPorts>, EngineError> {
        self.commands
            .clone()
            .ok_or_else(|| EngineError::Conflict("commands are not available here".into()))
    }

    /// What **Allow once** lent the core for `turn`.
    pub(super) fn core_lent(&self, turn: &RunId) -> CoreLent {
        let mut out = CoreLent::default();
        for lent in self.permits().core_lent(turn) {
            match lent {
                (Addition::Program(name), path) => out.programs.push((name, path)),
                (Addition::Network(host), _) => out.hosts.push(host),
                _ => {}
            }
        }
        out
    }

    /// **Always allow** on a card the command tool raised: the program (found on `PATH`
    /// now, and recorded) or the host is added to the core's grant in `workspace`.
    pub(super) async fn allow_core_always(
        &self,
        workspace: &WorkspaceSlug,
        addition: &Addition,
    ) -> Result<(), EngineError> {
        let ports = self.command_ports()?;
        let mut grant = ports.grants.core_grant(workspace).await?;
        match addition {
            Addition::Program(name) => {
                let path = self.gateway.locate_program(name).await;
                grant
                    .add_program(name, path)
                    .map_err(EngineError::Invalid)?;
            }
            Addition::Network(host) => {
                grant.add_host(host).map_err(EngineError::Invalid)?;
            }
            other => {
                return Err(EngineError::Invalid(format!(
                    "the core's grant holds programs and hosts only, not {other:?}"
                )));
            }
        }
        ports.grants.set_core_grant(workspace, &grant).await?;
        Ok(())
    }

    /// **Never** on a card the command tool raised: `item` joins Blocked in the core's grant in
    /// `workspace`, so a command naming it is refused at once with no card.
    pub(super) async fn block_core(
        &self,
        workspace: &WorkspaceSlug,
        item: &crate::permission_items::Item,
    ) -> Result<(), EngineError> {
        let ports = self.command_ports()?;
        let mut grant = ports.grants.core_grant(workspace).await?;
        if grant.block_item(item.clone()) {
            ports.grants.set_core_grant(workspace, &grant).await?;
        }
        Ok(())
    }

    /// The core's grant in `workspace`, for Settings › This workspace.
    pub async fn core_grant(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<CoreGrantView, EngineError> {
        self.workspace(workspace).await?;
        let ports = self.command_ports()?;
        Ok(ports.grants.core_grant(workspace).await?.view())
    }

    /// The core's own Granted and Blocked lists in `workspace` as Settings › This workspace ›
    /// Permissions shows them: each item with its words and size, each program with where it
    /// runs from.
    pub async fn core_permissions(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<PermissionsView, EngineError> {
        self.workspace(workspace).await?;
        let ports = self.command_ports()?;
        let grant = ports.grants.core_grant(workspace).await?;
        let sizes = self.risk_sizes().await;
        Ok(permissions_view::of_lists(
            &grant.granted_items(),
            &grant.blocked,
            &grant.program_paths,
            &sizes,
        ))
    }

    /// Changes the core's grant in `workspace`: removals, then additions, each program added
    /// found on `PATH` now and its path recorded. An entry refused (a path for a name, a bad
    /// host) changes nothing ([`EngineError::Invalid`]).
    pub async fn change_core_grant(
        &self,
        workspace: &WorkspaceSlug,
        change: &CoreGrantChange,
    ) -> Result<CoreGrantView, EngineError> {
        self.workspace(workspace).await?;
        let ports = self.command_ports()?;
        let grant = ports.grants.core_grant(workspace).await?;
        let found = if change.add_programs.is_empty() {
            Default::default()
        } else {
            self.ports
                .plugins
                .locate_programs(&change.add_programs)
                .await
        };
        let next = grant.apply(change, &found).map_err(EngineError::Invalid)?;
        if next != grant {
            ports.grants.set_core_grant(workspace, &next).await?;
        }
        Ok(next.view())
    }

    /// Lines `from..=to` (1-based; absent: from the first, to the last) of output `id` of
    /// `conversation`, at most [`OUTPUT_PAGE_LINES`].
    pub async fn read_output(
        &self,
        conversation: &ConversationId,
        id: &OutputId,
        from: Option<u64>,
        to: Option<u64>,
    ) -> Result<OutputPage, EngineError> {
        self.conversation(conversation).await?;
        let ports = self.command_ports()?;
        let saved: SavedOutput = ports
            .outputs
            .output(conversation, id)
            .await?
            .ok_or_else(|| EngineError::not_found(NotFoundReason::UnknownOutput, id.as_str()))?;
        if saved.removed {
            return Err(EngineError::not_found(
                NotFoundReason::OutputRemoved,
                crate::command::output::removed_message(id),
            ));
        }
        let lines: Vec<&str> = saved.text.lines().collect();
        let total = lines.len() as u64;
        let from = from.unwrap_or(1).max(1);
        if total > 0 && from > total {
            return Err(EngineError::Invalid(format!(
                "range outside the output: it has {total} lines"
            )));
        }
        let to = to
            .unwrap_or(total)
            .min(total)
            .min(from.saturating_add(OUTPUT_PAGE_LINES as u64 - 1));
        let text = if total == 0 || to < from {
            String::new()
        } else {
            lines[(from - 1) as usize..to as usize].join("\n")
        };
        Ok(OutputPage {
            output: saved.id,
            argv: saved.argv,
            exit_code: saved.exit_code,
            total_lines: total,
            from,
            to: if total == 0 { 0 } else { to },
            text,
        })
    }
}
