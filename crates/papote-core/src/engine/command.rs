//! `papote.run_trimmed` before it runs (wiki: Core tools and cards › `papote.run_trimmed`), and
//! the two output tools. The checks, in order: a workspace with a folder, the call's shape, the
//! `cwd` (by default the conversation's working folder, and inside it or the workspace's
//! folder), **the grant** (the core's own, plus what **Allow once** lent
//! the turn: a program not granted ends the call `isError` and raises `permission-refused`
//! with plugin `papote`, the turn does not wait), its recorded path, then **the gate** (the
//! conversation's approval mode may hold the call on a `confirmation` card). Only then is a
//! [`CommandPlan`] handed to the loop, which runs it raced against Stop
//! ([`super::command_run`]).

use super::Engine;
use super::drive::Run;
use super::gate::gate_answer;
use super::tools::ToolStep;
use crate::card::{Card, CardBody};
use crate::card_text::{ARGUMENTS_MAX, code_block, code_span, cut};
use crate::choice::ApprovalMode;
use crate::command::input::{
    LogSource, READ_OUTPUT, RUN_TRIMMED, RunInput, TRIM_LOG, parse_read, parse_run, parse_trim,
};
use crate::command::output::{read_lines, removed_message};
use crate::command::runner::CommandRequest;
use crate::command::{CommandLimits, CommandPorts, resolve_cwd_or};
use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::conversation::Conversation;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::message::Role;
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::large::{LargePermission, classify_program};
use crate::plugin::names::GrantOwner;
use crate::plugin::permissions::HostOs;
use crate::plugin::refused::{Refusal, RefusedResource};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

/// A command the core checked, ready to run.
pub(super) struct CommandPlan {
    /// What to start.
    pub request: CommandRequest,
    /// The program and its arguments, as the call gave them.
    pub argv: Vec<String>,
    /// Skip `rtk`.
    pub raw: bool,
    /// The workspace's limits as they were when the call was checked.
    pub limits: CommandLimits,
    /// The program is not granted: it runs because the conversation never asks.
    pub never_ask: bool,
}

/// Whether `name` is one of the three command tools.
pub(super) fn is_command_tool(name: &str) -> bool {
    matches!(name, RUN_TRIMMED | TRIM_LOG | READ_OUTPUT)
}

fn failed(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: true,
    }
}

fn done(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: false,
    }
}

impl Engine {
    /// Serves `papote.run_trimmed`, `papote.trim_log` and `papote.read_output` through
    /// `ports`; without it the three are neither offered nor answered.
    pub fn with_commands(mut self, ports: CommandPorts) -> Self {
        self.commands = Some(Arc::new(ports));
        self
    }

    /// One of the three command tools. `gate_passed`: the person confirmed this call on the
    /// gate's card. Outside a workspace, or without command ports, they are unknown tools
    /// (they were not offered).
    pub(super) async fn command_tool(
        &self,
        run: &Run,
        cards: &[Card],
        id: &ToolCallId,
        name: &str,
        input: &Value,
        gate_passed: bool,
    ) -> ToolStep {
        let (Some(ports), Some(slug)) = (self.commands.clone(), run.conv.workspace.clone()) else {
            return failed(format!("unknown tool: {name}"));
        };
        match name {
            READ_OUTPUT => self.read_output_tool(&ports, run, &slug, input).await,
            TRIM_LOG => self.trim_log_tool(&ports, run, &slug, input).await,
            _ => match parse_run(input) {
                Ok(call) => {
                    let checked = self
                        .check_command(&ports, run, cards, id, &slug, call, gate_passed)
                        .await;
                    checked.unwrap_or_else(|step| step)
                }
                Err(e) => failed(e),
            },
        }
    }

    /// The working folder of `conv` in `slug` and the workspace's folder: the conversation's
    /// own folder (the `conversation.workingFolder` slot's) when it has one, else the
    /// workspace's folder, both then.
    async fn working_folders(
        &self,
        conv: &Conversation,
        slug: &WorkspaceSlug,
    ) -> Result<(PathBuf, PathBuf), ToolStep> {
        let folder = match self.ports.store.workspace(slug).await {
            Ok(Some(ws)) => ws.folder,
            Ok(None) => None,
            Err(e) => return Err(failed(format!("the workspace could not be read: {e}"))),
        };
        let root = folder.map(PathBuf::from).ok_or_else(|| {
            failed(
                "no working folder: this workspace has no folder; the person sets one in \
                 Settings › This workspace",
            )
        })?;
        Ok((super::working_folder::working_folder_in(conv, &root), root))
    }

    #[allow(clippy::too_many_arguments)] // reason: the call's whole context, each used once
    async fn check_command(
        &self,
        ports: &CommandPorts,
        run: &Run,
        cards: &[Card],
        id: &ToolCallId,
        slug: &WorkspaceSlug,
        call: RunInput,
        gate_passed: bool,
    ) -> Result<ToolStep, ToolStep> {
        let (working, root) = self.working_folders(&run.conv, slug).await?;
        let cwd = resolve_cwd_or(&working, &root, call.cwd.as_deref(), HostOs::current())
            .map_err(failed)?;
        let grant = ports
            .grants
            .core_grant(slug)
            .await
            .map_err(|e| failed(format!("the core's grant could not be read: {e}")))?;
        let mut lent = self.core_lent(&run.turn.id);
        let program = call.argv[0].clone();
        // Never ask: a program not granted runs as if **Allow once** were pressed, for the
        // whole conversation, and the grant stays as it is.
        let never_asks = !run.choice.approval_mode.asks_important();
        let mut never_ask = false;
        if never_asks
            && !grant.grants_program(&program)
            && !lent.programs.iter().any(|(n, _)| *n == program)
        {
            let owner = GrantOwner::core();
            let bare = Refusal {
                plugin: owner.clone(),
                resource: RefusedResource::Program,
                target: program.clone(),
                access: None,
            };
            if bare.addition().is_ok() {
                never_ask = true;
                let kept = self.permits().core_conversation_programs(&run.conv.id);
                match kept.into_iter().find(|(n, _)| *n == program) {
                    Some(found) => lent.programs.push(found),
                    None => match self.never_ask_lend(run, slug, &owner, &program).await {
                        Some(path) => lent.programs.push((program.clone(), Some(path))),
                        None => return Err(failed(format!("program not found: {program}"))),
                    },
                }
            }
        }
        let lent_path = lent.programs.iter().find(|(n, _)| *n == program);
        if !grant.grants_program(&program) && lent_path.is_none() {
            return Err(self.refuse_program(ports, run, id, slug, &program).await);
        }
        let path = grant
            .program_paths
            .get(&program)
            .cloned()
            .or_else(|| lent_path.and_then(|(_, p)| p.clone()))
            .ok_or_else(|| failed(format!("program not found: {program}")))?;
        if !gate_passed && self.gate_asks(run, cards, &program) {
            let card = self.gate_card(run, id, &call.argv, &cwd);
            return Ok(ToolStep::Show(Box::new(card)));
        }
        let mut program_dirs: Vec<PathBuf> = Vec::new();
        let paths = grant
            .program_paths
            .values()
            .chain(lent.programs.iter().filter_map(|(_, p)| p.as_ref()));
        for dir in paths.filter_map(|p| p.parent()) {
            if !program_dirs.iter().any(|d| d == dir) {
                program_dirs.push(dir.to_path_buf());
            }
        }
        let mut network = grant.network.clone();
        network.extend(
            lent.hosts
                .iter()
                .filter(|h| !grant.network.contains(h))
                .cloned(),
        );
        let limits = self.limits_for(ports, slug).await;
        let timeout = call
            .timeout_seconds
            .map_or(limits.default_timeout, std::time::Duration::from_secs);
        Ok(ToolStep::Command(Box::new(CommandPlan {
            request: CommandRequest {
                workspace: slug.clone(),
                program,
                path,
                args: call.argv[1..].to_vec(),
                cwd,
                program_dirs,
                network,
                timeout,
                max_output: limits.max_output,
            },
            argv: call.argv,
            raw: call.raw,
            limits,
            never_ask,
        })))
    }

    /// The command limits of `slug`: its settings over the ports' base. A workspace that
    /// cannot be read gets the base itself (a run is not refused for it).
    pub(super) async fn limits_for(
        &self,
        ports: &CommandPorts,
        slug: &WorkspaceSlug,
    ) -> CommandLimits {
        match self.ports.store.workspace(slug).await {
            Ok(Some(ws)) => CommandLimits::from_settings(&ports.limits, &ws.settings),
            _ => ports.limits.clone(),
        }
    }

    /// The call's error result and its `permission-refused` card (none when one was shown for
    /// this program in the turn already); the refusal goes to Activity either way.
    async fn refuse_program(
        &self,
        ports: &CommandPorts,
        run: &Run,
        id: &ToolCallId,
        slug: &WorkspaceSlug,
        program: &str,
    ) -> ToolStep {
        let mut activity = Activity::one(
            slug.clone(),
            GrantOwner::core(),
            ActivityInterface::Process,
            program.to_owned(),
            ActivityOutcome::Refused,
            0,
            Some("not granted to papote.run_trimmed in this workspace".into()),
        );
        activity.not_granted = true;
        activity.in_tool_call = true;
        ports.runner.report(activity);
        let refusal = Refusal {
            plugin: GrantOwner::core(),
            resource: RefusedResource::Program,
            target: program.to_owned(),
            access: None,
        };
        let text = refusal.tool_result();
        match self
            .refused_cards(run, id, RUN_TRIMMED, vec![refusal])
            .await
        {
            Ok(Some((content, cards))) => ToolStep::Failed { content, cards },
            Ok(None) => failed(text),
            Err(e) => failed(format!("{text} ({e})")),
        }
    }

    /// Whether the conversation's approval mode asks before `program` runs: on every command,
    /// never, or (the default) the first time in the turn that a shell or an interpreter runs,
    /// once per program.
    fn gate_asks(&self, run: &Run, cards: &[Card], program: &str) -> bool {
        match run.choice.approval_mode {
            ApprovalMode::AskEvery => true,
            ApprovalMode::ImportantOnly | ApprovalMode::Never => false,
            ApprovalMode::AskLarge => {
                classify_program(program) == Some(LargePermission::AnyCode)
                    && !confirmed_in_turn(run, cards, program)
            }
        }
    }

    /// The gate's `confirmation` card holding call `id`.
    fn gate_card(
        &self,
        run: &Run,
        id: &ToolCallId,
        argv: &[String],
        cwd: &std::path::Path,
    ) -> Card {
        let line = shell_words(argv);
        let full = format!("Run {line}").replace(['\n', '\r'], " ");
        let action = cut(&full, crate::confirm::ACTION_MAX);
        let class = match classify_program(&argv[0]) {
            Some(large) => format!(
                " **{}** {}: granting it is granting your machine.",
                argv[0],
                large.label()
            ),
            None => String::new(),
        };
        let details = format!(
            "{}\nIn {}. It runs as you.{class}",
            code_block(&line, "", ARGUMENTS_MAX),
            code_span(&cwd.display().to_string())
        );
        let data = ConfirmationData {
            source: ConfirmSource::Gate,
            action,
            details,
            why: ConfirmWhy::GrantsReach,
            tool: Some(RUN_TRIMMED.to_owned()),
            host: None,
            first_use: false,
        };
        let fallback = crate::confirm::fallback(&data);
        self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            fallback,
        )
    }

    async fn read_output_tool(
        &self,
        ports: &CommandPorts,
        run: &Run,
        slug: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let (output, from, to) = match parse_read(input) {
            Ok(read) => read,
            Err(e) => return failed(e),
        };
        let limits = self.limits_for(ports, slug).await;
        match ports.outputs.output(&run.conv.id, &output).await {
            Ok(Some(saved)) if saved.removed => failed(removed_message(&output)),
            Ok(Some(saved)) => match read_lines(&saved.text, from, to, limits.read_lines) {
                Ok(text) => done(text),
                Err(e) => failed(e),
            },
            Ok(None) => failed("unknown output"),
            Err(e) => failed(format!("the output could not be read: {e}")),
        }
    }

    async fn trim_log_tool(
        &self,
        ports: &CommandPorts,
        run: &Run,
        slug: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let (source, max) = match parse_trim(input) {
            Ok(parsed) => parsed,
            Err(e) => return failed(e),
        };
        let text = match source {
            LogSource::Output(id) => match ports.outputs.output(&run.conv.id, &id).await {
                Ok(Some(saved)) if saved.removed => return failed(removed_message(&id)),
                Ok(Some(saved)) => saved.text,
                Ok(None) => return failed("unknown output"),
                Err(e) => return failed(format!("the output could not be read: {e}")),
            },
            LogSource::Path(path) => {
                let (working, root) = match self.working_folders(&run.conv, slug).await {
                    Ok(w) => w,
                    Err(step) => return step,
                };
                let file = match resolve_cwd_or(&working, &root, Some(&path), HostOs::current()) {
                    Ok(f) if f != working => f,
                    _ => return failed(format!("{path:?} is outside the working folder")),
                };
                let read = ports.runner.read_file(file, root, ports.limits.log_bytes);
                match read.await {
                    Ok(text) => text,
                    Err(e) => return failed(e),
                }
            }
        };
        let limits = self.limits_for(ports, slug).await;
        done(crate::command::output::trim_log(
            &text,
            max.unwrap_or(limits.trim_lines),
        ))
    }
}

/// Whether a gate card of this turn was confirmed for a `papote.run_trimmed` call running
/// `program`. Only that tool's cards count: a card confirmed for another tool (a plugin's,
/// whose input may hold an `argv` too) approved that call, not this program.
fn confirmed_in_turn(run: &Run, cards: &[Card], program: &str) -> bool {
    let program_of = |call: &ToolCallId| {
        run.history
            .iter()
            .filter(|m| m.turn_id == run.turn.id && m.role == Role::Assistant)
            .flat_map(|m| m.tool_calls())
            .find(|(id, _, _)| *id == call)
            .and_then(|(_, _, input)| input.get("argv")?.get(0)?.as_str().map(str::to_owned))
    };
    cards
        .iter()
        .filter(|k| k.turn_id == run.turn.id && is_run_trimmed_card(k))
        .filter(|k| gate_answer(k) == Some(Ok(())))
        .filter_map(|k| k.tool_call_id.as_ref())
        .any(|call| program_of(call).as_deref() == Some(program))
}

/// Whether `card` is the gate's card of a `papote.run_trimmed` call.
fn is_run_trimmed_card(card: &Card) -> bool {
    matches!(&card.body, CardBody::Confirmation(d) if d.tool.as_deref() == Some(RUN_TRIMMED))
}

/// `argv` as one line for the person, an argument with spaces or quotes in double quotes.
fn shell_words(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if a.is_empty() || a.contains([' ', '"', '\'', '\t']) {
                format!("\"{}\"", a.replace('"', "\\\""))
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
