//! `papote.run_trimmed` before it runs (wiki: Core tools and cards › `papote.run_trimmed`; spec:
//! Approval levels per workspace › Cards). The checks, in order: a workspace with a folder, the
//! call's shape, the `cwd` (by default the conversation's working folder, and inside it or the
//! workspace's folder), **the level** (the conversation's approval level, with its workspace's
//! Always deny list, answers `program:<name>`: a deny ends the call `isError` with no card), the
//! program **found on `PATH`** now, then **the gate** (a level that asks holds the call on a
//! `confirmation` card offering **Allow once**, **Always allow** and **Never**). Papote keeps no
//! grant of its own. Only then is a [`CommandPlan`] handed to the loop, which runs it raced
//! against Stop ([`super::command_run`]).

use super::Engine;
use super::command_words::shell_words;
use super::drive::Run;
use super::gate::gate_answer;
use super::tools::ToolStep;
use crate::card::{Card, CardBody};
use crate::card_text::{ARGUMENTS_MAX, code_block, code_span, cut};
use crate::command::input::{
    LogSource, READ_OUTPUT, RUN_TRIMMED, RunInput, TRIM_LOG, parse_read, parse_run, parse_trim,
};
use crate::command::output::{read_lines, removed_message};
use crate::command::reach::NetworkJudge;
use crate::command::runner::CommandRequest;
use crate::command::{CommandLimits, CommandPorts, resolve_cwd_or};
use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData, PluginChoice};
use crate::conversation::Conversation;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::message::Role;
use crate::permission_items::{Matched, State, Verdict};
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::large::classify_program;
use crate::plugin::names::GrantOwner;
use crate::plugin::permissions::HostOs;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

/// Where the person changes what answered a refusal: named in every refusal text.
pub(super) const LEVELS_PLACE: &str = "Settings › Agents & models › Approval levels";

/// The gate card's answer that runs the call once (`card.answer`'s `pick`).
pub(crate) const PICK_ALLOW_ONCE: &str = "allow-once";
/// The gate card's answer that adds an allow row at the top of the conversation's level in its
/// workspace, then runs the call.
pub(crate) const PICK_ALWAYS_ALLOW: &str = "always-allow";
/// The gate card's answer that adds the item to the workspace's Always deny list and refuses
/// the call.
pub(crate) const PICK_NEVER: &str = "never";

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
}

/// The folder of the program found now, then those of the programs already run in the
/// conversation, each once, in that order.
fn program_dirs(path: &std::path::Path, earlier: &[(String, PathBuf)]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let paths = std::iter::once(path).chain(earlier.iter().map(|(_, p)| p.as_path()));
    for dir in paths.filter_map(|p| p.parent()) {
        if !dirs.iter().any(|d| d == dir) {
            dirs.push(dir.to_path_buf());
        }
    }
    dirs
}

/// The error text of `item` (`program:docker`, `network:https://host`) refused by `verdict`'s
/// row: the workspace's Always deny list, or the level `level` of the workspace. Both say where
/// the person changes it.
pub(super) fn refused_text(level: &str, verdict: &Verdict, item: &str) -> String {
    match verdict.matched {
        Matched::AlwaysDeny(_) => format!(
            "refused by this workspace's Always deny list: {item}. Only the person can change \
             it, in {LEVELS_PLACE}."
        ),
        _ => format!(
            "refused by the approval level {level} of this workspace: {item} is not allowed \
             here. Only the person can change it, in {LEVELS_PLACE}."
        ),
    }
}

/// The three answers of the gate's card of a command: the first drawn as the primary button,
/// **Never** in the danger tone; **Decline** stays, shown as Cancel.
fn gate_choices() -> Vec<PluginChoice> {
    let choice = |id: &str, title: &str, danger: bool| PluginChoice {
        id: id.to_owned(),
        title: title.to_owned(),
        icon: None,
        danger,
    };
    vec![
        choice(PICK_ALLOW_ONCE, "Allow once", false),
        choice(PICK_ALWAYS_ALLOW, "Always allow", false),
        choice(PICK_NEVER, "Never", true),
    ]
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

    /// What a command tool needs of workspace `slug`, read once per call: its folder and its
    /// command limits (its settings over the ports' base; the base itself when it cannot be
    /// read, as a run is not refused for them).
    async fn command_place(&self, ports: &CommandPorts, slug: &WorkspaceSlug) -> CommandPlace {
        match self.ports.store.workspace(slug).await {
            Ok(ws) => CommandPlace {
                limits: ws.as_ref().map_or_else(
                    || ports.limits.clone(),
                    |w| CommandLimits::from_settings(&ports.limits, &w.settings),
                ),
                folder: Ok(ws.and_then(|w| w.folder).map(PathBuf::from)),
            },
            Err(e) => CommandPlace {
                limits: ports.limits.clone(),
                folder: Err(format!("the workspace could not be read: {e}")),
            },
        }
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
        let place = self.command_place(ports, slug).await;
        let (working, root) = place.working_folders(&run.conv)?;
        let cwd = resolve_cwd_or(&working, &root, call.cwd.as_deref(), HostOs::current())
            .map_err(failed)?;
        let program = call.argv[0].clone();
        let item = format!("program:{program}");
        let verdict = self.judge(run, &item);
        if verdict.state == State::Deny {
            let text = refused_text(&run.level_here().level.name, &verdict, &item);
            report_refused(ports, slug, &program, &text);
            return Err(failed(text));
        }
        let path = self
            .gateway
            .locate_program(&program)
            .await
            .ok_or_else(|| failed(format!("program not found: {program}")))?;
        if !gate_passed && gate_asks(run, cards, &call.argv, &verdict) {
            let card = self.gate_card(run, id, &call.argv, &cwd, verdict.once_a_turn);
            return Ok(ToolStep::Show(Box::new(card)));
        }
        let earlier = self.permits().core_programs(&run.conv.id);
        let program_dirs = program_dirs(&path, &earlier);
        self.permits()
            .core_program_found(&run.conv.id, &program, path.clone());
        // The level now: this run's hosts are judged by it until the run ends.
        let here = run.level_here();
        let hosts = Arc::new(NetworkJudge {
            level: here.level.clone(),
            always_deny: here.always_deny.clone(),
            sizes: run.sizes.clone(),
            lent: self.core_lent(&run.turn.id).hosts,
        });
        let limits = place.limits;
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
                hosts,
                timeout,
                max_output: limits.max_output,
            },
            argv: call.argv,
            raw: call.raw,
            limits,
        })))
    }

    /// The gate's `confirmation` card holding call `id`: **Allow once**, **Always allow** (an
    /// allow row at the top of the conversation's level in this workspace) and **Never** (the
    /// workspace's Always deny list), with **Decline** as Cancel.
    fn gate_card(
        &self,
        run: &Run,
        id: &ToolCallId,
        argv: &[String],
        cwd: &std::path::Path,
        once_a_turn: bool,
    ) -> Card {
        let line = shell_words(argv);
        let full = format!("Run {line}").replace(['\n', '\r'], " ");
        let action = cut(&full, crate::confirm::ACTION_MAX);
        let class = match classify_program(&argv[0]) {
            Some(large) => format!(
                " **{}** {}: allowing it is allowing your machine.",
                argv[0],
                large.label()
            ),
            None => String::new(),
        };
        let item = format!("program:{}", argv[0]);
        let covers = if once_a_turn {
            let same = match argv.get(1) {
                Some(sub) => format!("{} {}", argv[0], sub),
                None => argv[0].clone(),
            };
            format!(
                " It also covers every later run of {} (any other arguments) for the rest of \
                 this turn, with no new card.",
                code_span(&same)
            )
        } else {
            String::new()
        };
        let details = format!(
            "{}\nIn {}. It runs as you.{class}\n\n**Allow once** runs this call.{covers} \
             **Always allow** adds {} as an allow row at the top of the level {} in this \
             workspace. **Never** adds it to this workspace's Always deny list. Both are \
             changed in {}.",
            code_block(&line, "", ARGUMENTS_MAX),
            code_span(&cwd.display().to_string()),
            code_span(&item),
            run.level_here().level.name,
            LEVELS_PLACE,
        );
        let data = ConfirmationData {
            tool: Some(RUN_TRIMMED.to_owned()),
            target: Some(item),
            choices: gate_choices(),
            ..ConfirmationData::of(
                ConfirmSource::Gate,
                action,
                details,
                ConfirmWhy::GrantsReach,
            )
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
        let limits = self.command_place(ports, slug).await.limits;
        match ports.outputs.output(&run.conv.id, &output).await {
            Ok(Some(saved)) if saved.removed => failed(removed_message(&output)),
            Ok(Some(saved)) => match read_lines(
                &saved.text,
                from,
                to,
                limits.read_lines,
                limits.result_chars,
            ) {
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
        let place = self.command_place(ports, slug).await;
        let mut reader = "the file".to_owned();
        let text = match source {
            LogSource::Output(id) => match ports.outputs.output(&run.conv.id, &id).await {
                Ok(Some(saved)) if saved.removed => return failed(removed_message(&id)),
                Ok(Some(saved)) => {
                    reader = format!("papote.read_output {id}");
                    saved.text
                }
                Ok(None) => return failed("unknown output"),
                Err(e) => return failed(format!("the output could not be read: {e}")),
            },
            LogSource::Path(path) => {
                let (working, root) = match place.working_folders(&run.conv) {
                    Ok(w) => w,
                    Err(step) => return step,
                };
                let file = match resolve_cwd_or(&working, &root, Some(&path), HostOs::current()) {
                    Ok(f) if f != working => f,
                    _ => return failed(format!("{path:?} is outside the working folder")),
                };
                let read = ports.runner.read_file(file, root, place.limits.log_bytes);
                match read.await {
                    Ok(text) => text,
                    Err(e) => return failed(e),
                }
            }
        };
        done(crate::command::log::trim_log(
            &text,
            max.unwrap_or(place.limits.trim_lines),
            place.limits.digest_chars(),
            &reader,
        ))
    }
}

/// Workspace `slug` as a command tool call reads it once ([`Engine::command_place`]).
struct CommandPlace {
    /// Its folder (`None` without one or for a workspace gone); `Err` when it could not be read.
    folder: Result<Option<PathBuf>, String>,
    /// Its command limits.
    limits: CommandLimits,
}

impl CommandPlace {
    /// The working folder of `conv` and the workspace's folder: the conversation's own folder
    /// (the `conversation.workingFolder` slot's) when it has one, else the workspace's folder,
    /// both then.
    fn working_folders(&self, conv: &Conversation) -> Result<(PathBuf, PathBuf), ToolStep> {
        let folder = self.folder.as_ref().map_err(|e| failed(e.clone()))?;
        let root = folder.clone().ok_or_else(|| {
            failed(
                "no working folder: this workspace has no folder; the person sets one in \
                 Settings › This workspace",
            )
        })?;
        Ok((super::working_folder::working_folder_in(conv, &root), root))
    }
}

/// Whether the level's `verdict` on `program` holds the call on the gate's card: an Ask, unless
/// it is "once a turn" and a card of this turn was confirmed for the same program.
fn gate_asks(run: &Run, cards: &[Card], argv: &[String], verdict: &Verdict) -> bool {
    verdict.state == State::Ask && !(verdict.once_a_turn && confirmed_in_turn(run, cards, argv))
}

/// Logs `program` refused in `slug` to Activity, under `papote`, with the refusal's text.
fn report_refused(ports: &CommandPorts, slug: &WorkspaceSlug, program: &str, why: &str) {
    let mut activity = Activity::one(
        slug.clone(),
        GrantOwner::core(),
        ActivityInterface::Process,
        program.to_owned(),
        ActivityOutcome::Refused,
        0,
        Some(why.to_owned()),
    );
    activity.in_tool_call = true;
    ports.runner.report(activity);
}

/// Whether a gate card of this turn was confirmed for a `papote.run_trimmed` call running the
/// same program with the same first argument (its subcommand: `git status`, not `git push`) as
/// `argv`. Only that tool's cards count: a card confirmed for another tool (a plugin's, whose
/// input may hold an `argv` too) approved that call, not this program.
fn confirmed_in_turn(run: &Run, cards: &[Card], argv: &[String]) -> bool {
    let head = |argv: &[String]| (argv.first().cloned(), argv.get(1).cloned());
    let program_of = |call: &ToolCallId| {
        run.history
            .iter()
            .filter(|m| m.turn_id == run.turn.id && m.role == Role::Assistant)
            .flat_map(|m| m.tool_calls())
            .find(|(id, _, _)| *id == call)
            .map(|(_, _, input)| {
                let argv: Vec<String> = input
                    .get("argv")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|s| s.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                head(&argv)
            })
    };
    let wanted = head(argv);
    cards
        .iter()
        .filter(|k| k.turn_id == run.turn.id && is_run_trimmed_card(k))
        .filter(|k| gate_answer(k) == Some(Ok(())))
        .filter_map(|k| k.tool_call_id.as_ref())
        .any(|call| program_of(call).as_ref() == Some(&wanted))
}

/// Whether `card` is the gate's card of a `papote.run_trimmed` call.
fn is_run_trimmed_card(card: &Card) -> bool {
    matches!(&card.body, CardBody::Confirmation(d) if d.tool.as_deref() == Some(RUN_TRIMMED))
}
