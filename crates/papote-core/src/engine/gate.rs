//! The core's confirmation gate (wiki: Core tools and cards › The confirmation gate): a call
//! held on a `confirmation` card with `source: "gate"` until the person answers, whatever the
//! agent does. Two kinds of call are held: `papote.run_trimmed`, as the conversation's approval
//! mode asks ([`super::command`]), and a plugin tool: on every call when its manifest marks it
//! in `confirm` (Plugin manifest › Marking tools that need confirmation), else on its first use
//! in the workspace until the person allows it there (`first-use`, with **Always allow**). A
//! confirmed call runs; a declined one is not run and its result is an error with the person's
//! reason.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::{Card, CardBody, CardOutcome, CardStatus};
pub(super) use crate::card_text::cut;
use crate::card_text::{ARGUMENTS_MAX, code_block};
use crate::command::input::RUN_TRIMMED;
use crate::confirm::{
    ACTION_MAX, ConfirmDecision, ConfirmSource, ConfirmWhy, ConfirmationData, fallback,
};
use crate::ids::ToolCallId;
use crate::permission_items::{Act, Item, Kind, Matched, Size, State, Verdict};
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::ConfirmReason;
use crate::plugin::names::PluginId;
use serde_json::Value;

/// What the person answered on the gate's `confirmation` card of a call, once answered:
/// `Ok` to run it, `Err` with the call's error result for a decline. `None` for any other card
/// (or one still pending).
pub(super) fn gate_answer(card: &Card) -> Option<Result<(), String>> {
    let (CardBody::Confirmation(data), Some(CardOutcome::Confirmation(o))) =
        (&card.body, &card.outcome)
    else {
        return None;
    };
    if data.source != ConfirmSource::Gate || card.status == Some(CardStatus::Pending) {
        return None;
    }
    Some(match o.decision {
        ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => Ok(()),
        ConfirmDecision::Declined if o.pick.as_deref() == Some(super::command::PICK_NEVER) => {
            let item = data.target.as_deref().unwrap_or("it");
            Err(format!(
                "The person said Never to {item}: it is on this workspace's Always deny list \
                 now, refused with no card. Only the person can change it, in {}.",
                super::command::LEVELS_PLACE
            ))
        }
        ConfirmDecision::Declined => {
            let reason = o.reason.as_deref().unwrap_or("no reason given");
            let reason = reason.trim_end_matches('.');
            let tool = data.tool.as_deref().unwrap_or(RUN_TRIMMED);
            Err(match &data.host {
                Some(host) => format!(
                    "The person declined to let {tool} open {host} in your browser page. \
                     Reason: {reason}."
                ),
                None => format!("The person declined to run {tool}. Reason: {reason}."),
            })
        }
    })
}

impl From<ConfirmReason> for ConfirmWhy {
    fn from(reason: ConfirmReason) -> Self {
        match reason {
            ConfirmReason::OutsideWorkspace => ConfirmWhy::OutsideWorkspace,
            ConfirmReason::HardToUndo => ConfirmWhy::HardToUndo,
            ConfirmReason::GrantsReach => ConfirmWhy::GrantsReach,
            ConfirmReason::ChangesWorkspace => ConfirmWhy::ChangesWorkspace,
        }
    }
}

/// What the first-use card adds under the call's arguments.
pub const FIRST_USE_NOTE: &str = "This plugin tool has not run in this workspace yet. \
**Allow once** runs this call; **Always allow** lets this tool run here from now on without \
asking.";

/// A tool call's arguments as the gate's card shows them: pretty JSON in a code block, cut to
/// [`ARGUMENTS_MAX`], or a line saying there are none.
pub(super) fn arguments_details(input: &Value) -> String {
    match input {
        Value::Object(o) if o.is_empty() => "No arguments.".to_owned(),
        Value::Null => "No arguments.".to_owned(),
        _ => {
            let pretty = serde_json::to_string_pretty(input).unwrap_or_default();
            code_block(&pretty, "json", ARGUMENTS_MAX)
        }
    }
}

/// Whether a call of `plugin`'s bare `tool` asks on its first use, in a workspace whose grants
/// are `added`: when the plugin is added there and the person has not allowed the tool. A
/// plugin not added asks nothing: the host refuses its call itself.
fn asks_first_use(added: &[PluginGrant], plugin: &PluginId, tool: &str) -> bool {
    added
        .iter()
        .find(|g| &g.plugin == plugin)
        .is_some_and(|g| !g.allowed_tools.contains(tool))
}

impl Engine {
    /// The gate's card for a call of `plugin`'s bare `tool`, read each call so a reload or an
    /// **Always allow** applies at once:
    /// - a tool its manifest marks in `confirm`: on every call, for the manifest's reason;
    /// - any other tool: on its first use in the workspace, until the person allows it there
    ///   with **Always allow** (recorded in the grant, [`PluginGrant::allowed_tools`]). A plugin
    ///   does not choose which of its tools ask (wiki: Plugin abuse review, finding 3).
    ///
    /// The agent's level judges the act `tool:<plugin>.<tool>`, sized as the manifest says:
    /// **Ask** holds the call on the card, **Deny** refuses it (`Err`, the call's error text).
    /// A tool that no rule asks about still asks on its first use, unless the conversation's
    /// level asks nothing of everyday acts ([`Engine::asks_nothing`]).
    ///
    /// `Ok(None)` when the call goes ahead, or no manifest of that id is found (the host then
    /// refuses the call itself).
    pub(super) async fn plugin_gate(
        &self,
        run: &Run,
        id: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<Option<Card>, String> {
        let (verdict, marked) = self.judge_tool(run, plugin, tool);
        if verdict.state == State::Deny {
            return Err(format!(
                "refused by the agent's approval level: {plugin}.{tool} is not allowed here"
            ));
        }
        let Some(name) = ({
            let found = self.ports.plugins.found();
            found.get(plugin.as_str()).map(|m| m.name.clone())
        }) else {
            return Ok(None);
        };
        let (why, first_use) = match (verdict.state, marked) {
            (State::Ask, Some(reason)) => (reason.into(), false),
            (State::Ask, None) => (ConfirmWhy::ChangesWorkspace, false),
            // A large tool only Everything else lets through still asks on a level that asks at
            // all: a large act needs the person's card wherever a card can be shown.
            (_, Some(reason)) if self.large_by_default(run, &verdict, plugin, tool) => {
                (reason.into(), false)
            }
            // Any other marked tool the level lets through (its size, or an Allow row of the
            // person's own on it) runs with no card: its mark is the card's reason when one is
            // shown.
            (_, Some(_)) => return Ok(None),
            (_, None) => {
                if self.asks_nothing(run) {
                    return Ok(None);
                }
                // Outside a workspace no plugin is added; the host refuses the call itself.
                let Some(ws) = run.conv.workspace.as_ref() else {
                    return Ok(None);
                };
                // A store that cannot be read asks rather than lets the call through.
                let asks = match self.ports.store.added_plugins(ws).await {
                    Ok(added) => asks_first_use(&added, plugin, tool),
                    Err(_) => true,
                };
                if !asks {
                    return Ok(None);
                }
                (ConfirmWhy::FirstUse, true)
            }
        };
        let action = cut(
            &format!("{name}: {tool}").replace(['\n', '\r'], " "),
            ACTION_MAX,
        );
        let mut details = arguments_details(input);
        if first_use {
            details.push_str("\n\n");
            details.push_str(FIRST_USE_NOTE);
        }
        let data = ConfirmationData {
            source: ConfirmSource::Gate,
            action,
            details,
            why,
            tool: Some(format!("{plugin}.{tool}")),
            host: None,
            first_use,
            plugin: None,
            target: None,
            warnings: Vec::new(),
            type_to_confirm: None,
            choices: Vec::new(),
            plans: None,
            account_card: false,
        };
        let text = fallback(&data);
        Ok(Some(self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        )))
    }

    /// Whether `verdict`, an Allow of a call of `plugin`'s bare `tool`, came from the level's
    /// Everything else alone for a tool that is large (its manifest's size, or the person's Risk
    /// sizes table's when a row covers it), on a level that asks at all
    /// ([`Engine::large_needs_card`]).
    fn large_by_default(
        &self,
        run: &Run,
        verdict: &Verdict,
        plugin: &PluginId,
        tool: &str,
    ) -> bool {
        let declared = {
            let found = self.ports.plugins.found();
            found
                .get(plugin.as_str())
                .and_then(|m| m.tool_sizes.get(tool).copied())
                .unwrap_or(Size::Small)
        };
        // An act that cannot be read is judged large: it asks rather than slips through.
        let size = Item::parse(&format!("tool:{plugin}.{tool}")).map_or(Size::Large, |item| {
            run.sizes.size_of_declared(&item, declared)
        });
        self.large_needs_card(run, verdict, size)
    }

    /// Whether a call of a tool of `size` that `verdict` lets through still shows its card: a
    /// large one that only the level's Everything else allows, on a level that asks at all
    /// (*Only most important* lets small and medium tools through, not large ones). An Allow
    /// row of the person's own (`Matched::Rule`, which **Always allow** adds) lets it through,
    /// and so does a level that never asks, where only a deny refuses.
    pub(super) fn large_needs_card(&self, run: &Run, verdict: &Verdict, size: Size) -> bool {
        verdict.state == State::Allow
            && verdict.matched == Matched::EverythingElse
            && size == Size::Large
            && !self.never_asks(run)
    }
}

impl Engine {
    /// Whether a request of the family whose gate cards `is_card` recognises, made during call
    /// `id`, must wait for the person. The level judges `capability` (`capability:terminal`);
    /// a request that no rule asks about asks as opening a shell does (`program:bash`), so the
    /// four built-in levels behave as before: never under *Only most important* and *Never
    /// ask*, before each call under *Ask every*, and once a turn under *Ask for shells*.
    /// A confirmed card of this call (every call) or of the turn (once a turn) lets it
    /// through.
    ///
    /// Asked before the call, the program is not known: the hold is also put on a call whose
    /// level has a row about programs that the shell stand-in cannot tell
    /// ([`Engine::program_rows_matter`]), and the real program is judged when the hold comes
    /// back ([`Engine::held_call`]).
    pub(super) async fn held_call_asks(
        &self,
        run: &Run,
        id: &ToolCallId,
        is_card: fn(&Card) -> bool,
        capability: &str,
    ) -> Result<bool, EngineError> {
        Ok(
            match self
                .held_call(run, id, is_card, capability, HeldProgram::Unknown)
                .await?
            {
                // Let through by the level's own rows (not by a card the person confirmed,
                // which stands for this call's start): other programs may be judged otherwise.
                HeldCall::Go => {
                    self.judge(run, capability).state == State::Allow
                        && self.judge(run, "program:bash").state == State::Allow
                        && self.program_rows_matter(run)
                }
                HeldCall::Card | HeldCall::Refuse(_) => true,
            },
        )
    }

    /// Whether the level has a row about one program that `program:bash` does not stand for:
    /// an Always deny item or a rule on a program that does not allow it, or an Everything
    /// else that is not Allow (an allowed shell does not allow every program).
    fn program_rows_matter(&self, run: &Run) -> bool {
        let here = run.level_here();
        let program = |item: &Item| item.kind() == Kind::Program;
        here.always_deny.iter().any(program)
            || here
                .level
                .rules
                .iter()
                .any(|r| program(&r.item) && r.state != State::Allow)
            || here.level.everything_else != State::Allow
    }

    /// What a held call does, by the level's verdict on the capability and on the program it
    /// would run ([`HeldProgram`]: a stop runs none and is judged by the capability alone). A
    /// Deny of either (the level's rows or the Always deny list) refuses with no card.
    /// Otherwise an Ask holds the call on the gate's card, unless a confirmed card lets it
    /// through: this call's own, or any of the turn's for a rule that asks once a turn.
    ///
    /// A program name no item can hold (a space in it) cannot be matched against the level's
    /// rows: it asks, as an act the level cannot read does, but on a level that never asks,
    /// where only a deny refuses and no card is shown, it is refused with no card, since a deny
    /// row might cover it.
    pub(super) async fn held_call(
        &self,
        run: &Run,
        id: &ToolCallId,
        is_card: fn(&Card) -> bool,
        capability: &str,
        program: HeldProgram<'_>,
    ) -> Result<HeldCall, EngineError> {
        let own = self.judge(run, capability);
        let item = match program {
            HeldProgram::Unknown => Some("program:bash".to_owned()),
            HeldProgram::Stop => None,
            HeldProgram::Named(name) => Some(format!("program:{name}")),
        };
        if let (HeldProgram::Named(name), Some(item)) = (program, &item)
            && Act::parse(item).is_err()
            && self.never_asks(run)
        {
            return Ok(HeldCall::Refuse(format!(
                "refused: the program name {name:?} cannot be judged by the approval level (a \
                 level names a program by letters, digits and `._-+`), and a level that never \
                 asks shows no card for it. Start a program whose name has none of the others."
            )));
        }
        let by_program = item.as_deref().map(|i| (i, self.judge(run, i)));
        let judged =
            std::iter::once((capability, &own)).chain(by_program.as_ref().map(|(i, v)| (*i, v)));
        for (act, verdict) in judged {
            if verdict.state == State::Deny {
                let level = &run.level_here().level.name;
                return Ok(HeldCall::Refuse(super::command::refused_text(
                    level, verdict, act,
                )));
            }
        }
        let verdict = match by_program {
            Some((_, v)) if own.state == State::Allow => v,
            _ => own,
        };
        if verdict.state == State::Allow {
            return Ok(HeldCall::Go);
        }
        let only_this_call = !verdict.once_a_turn;
        let cards = self.ports.store.cards(&run.conv.id).await?;
        let confirmed = cards
            .iter()
            .filter(|k| k.turn_id == run.turn.id)
            .filter(|k| {
                let this_call = k.tool_call_id.as_ref() == Some(id);
                // This call's own gate card (the level asked about the tool call itself) was
                // confirmed: the person has said yes to what the call does.
                this_call || (is_card(k) && !only_this_call)
            })
            .any(|k| gate_answer(k) == Some(Ok(())));
        Ok(if confirmed {
            HeldCall::Go
        } else {
            HeldCall::Card
        })
    }
}

/// The program a held call would run, as [`Engine::held_call`] judges it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeldProgram<'a> {
    /// Not known yet (before the call): a shell stands for it, `program:bash`.
    Unknown,
    /// A stop of a run: it starts no program, and is judged by the capability alone.
    Stop,
    /// The program's name, `argv[0]` without its folder.
    Named(&'a str),
}

/// What a held call does ([`Engine::held_call`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum HeldCall {
    /// It runs, with no card.
    Go,
    /// It waits on the gate's card.
    Card,
    /// It is refused with no card: the call's error text.
    Refuse(String),
}
