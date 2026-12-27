//! A plugin's tool call through the host: its result, the card it carried, the images it
//! returned (kept as attachments, [`super::tool_images`]) and the `permission-refused` cards
//! of what the sandbox refused it.

use super::drive::Run;
use super::gate::HeldCall;
use super::{Engine, EngineError};
use crate::card::{Card, CardBody};
use crate::ids::ToolCallId;
use crate::message::{ToolFailure, ToolImage};
use crate::plugin::browser::OriginHold;
use crate::plugin::mcp::{ReturnedImage, ToolOutcome};
use crate::plugin::names::{GrantOwner, PluginId};
use crate::plugin::refused::{Refusal, RefusedResource};
use crate::plugin::run::RunHold;
use crate::plugin::terminal::CreateHold;
use crate::plugin::{ConversationRef, PluginError};
use futures_util::future::Either;
use serde_json::Value;
use std::path::Path;

/// Most programs one call lends itself in a conversation set to never ask (whose level asks
/// nothing of everyday acts, [`Engine::asks_nothing`]: *Only most important*, *Never ask*).
const NEVER_ASKS_PROGRAMS_MAX: usize = 5;

/// Most hosts one call lends itself in a conversation set to never ask.
const NEVER_ASKS_HOSTS_MAX: usize = 5;

/// How a plugin's tool call ended: its result, the cards it raised and its images.
pub(super) struct PluginEnded {
    pub content: String,
    pub is_error: bool,
    pub cards: Vec<Card>,
    pub failure: Option<ToolFailure>,
    /// Saved as unsent attachments of the conversation; the result's commit ties them.
    pub images: Vec<ToolImage>,
    /// The origin gate's card when the call's `open` waits for the person
    /// ([`super::origin_gate`]), the terminal gate's when its `terminal.create` does
    /// ([`super::terminal_gate`]), or the run gate's when its `run.start` or `run.stop` does
    /// ([`super::run_gate`]): the result is dropped and the turn waits on it.
    pub held: Option<Box<Card>>,
}

impl PluginEnded {
    pub(super) fn failed(content: String) -> Self {
        Self {
            content,
            is_error: true,
            cards: Vec::new(),
            failure: None,
            images: Vec::new(),
            held: None,
        }
    }

    /// A call dropped for a card that waits for the person.
    fn held_on(card: Card) -> Self {
        let mut ended = Self::failed(String::new());
        ended.held = Some(Box::new(card));
        ended
    }
}

/// What one call of a plugin's tool needs, the same on each run of it.
struct PluginCall<'a> {
    run: &'a Run,
    id: &'a ToolCallId,
    plugin: &'a PluginId,
    tool: &'a str,
    input: &'a Value,
    slug: &'a crate::ids::WorkspaceSlug,
    folder: Option<&'a Path>,
    caller: ConversationRef<'a>,
    /// Whether a terminal it creates must wait for the person (`super::terminal_gate`).
    terminal_asks: bool,
    /// Whether a run it starts, or another's it stops, must too (`super::run_gate`).
    run_asks: bool,
}

/// One run of the call: what it returned and what held or refused it on the way.
struct CallRound {
    outcome: Result<ToolOutcome, PluginError>,
    refused: Vec<Refusal>,
    held: Option<OriginHold>,
    gated: (Option<CreateHold>, Option<RunHold>),
}

/// What a call in a never-ask conversation has lent itself so far, to stay under the caps.
#[derive(Default)]
struct NeverAskLoans {
    hosts: usize,
    programs: usize,
    /// Programs the sandbox refused that are not on this machine.
    missing: Vec<String>,
}

/// The program an `argv[0]` names as a level's `program:` item does: the file's name, without
/// its folder or a `.exe`.
fn program_name(argv0: &str) -> &str {
    let name = argv0.rsplit(['/', '\\']).next().unwrap_or(argv0);
    match name.len().checked_sub(4).and_then(|at| name.get(at..)) {
        Some(ext) if ext.eq_ignore_ascii_case(".exe") => &name[..name.len() - 4],
        _ => name,
    }
}

/// Whether the sandbox's refusal is of a program of `owner` that a grant could cure.
fn is_lendable_program(refusal: &Refusal, owner: &GrantOwner) -> bool {
    refusal.resource == RefusedResource::Program
        && &refusal.plugin == owner
        && refusal.addition().is_ok()
}

impl Engine {
    /// Calls a plugin's tool. A failure is the call's error result; a card in the result is
    /// returned as a record that waits for nobody (`status: null`), saved with the result.
    /// When the sandbox refused the call something a grant would cure, a `permission-refused`
    /// card is returned for each new target ([`Engine::refused_cards`]). A call that failed
    /// then has that refusal's text as its error result. One that succeeded dealt with the
    /// refusal itself: it keeps its result and images, with the refusal's text after it.
    pub(super) async fn call_plugin(
        &self,
        run: &Run,
        id: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<PluginEnded, EngineError> {
        // Outside any workspace no plugin tool was offered; a call to one is refused.
        let Some(slug) = &run.conv.workspace else {
            let refused = format!("unknown tool: {plugin}.{tool} (no plugins outside a workspace)");
            return Ok(PluginEnded::failed(refused));
        };
        // `_meta["papote/workingFolder"]` of the call: the conversation's own folder, else the
        // workspace's.
        let folder = self.working_folder_of(&run.conv).await?;
        // The title as saved now: a title given while the turn runs is not in `run.conv`.
        let title = match self.ports.store.conversation(&run.conv.id).await? {
            Some(conv) => conv.title,
            None => run.conv.title.clone(),
        };
        let call = PluginCall {
            run,
            id,
            plugin,
            tool,
            input,
            slug,
            folder: folder.as_deref(),
            caller: ConversationRef {
                id: &run.conv.id,
                title: &title,
            },
            terminal_asks: self.terminal_asks(run, id).await?,
            run_asks: self.run_asks(run, id).await?,
        };
        let mut loans = NeverAskLoans::default();
        let round = self.call_until_settled(&call, &mut loans).await;
        self.end_call(&call, round, loans.missing).await
    }

    /// Runs the call, and again while a never-ask conversation lends it what it was refused or
    /// held on; the round that stands.
    async fn call_until_settled(
        &self,
        call: &PluginCall<'_>,
        loans: &mut NeverAskLoans,
    ) -> CallRound {
        let (run, plugin) = (call.run, call.plugin);
        let never_asks = self.asks_nothing(run);
        let owner = GrantOwner::from(plugin);
        let mut asks = (call.terminal_asks, call.run_asks);
        loop {
            let mut round = self.call_once(call, never_asks, asks).await;
            // A hold put on only because the program was not known yet, whose real program
            // the level lets through: the call runs again, with no hold of that kind.
            let released = self.release_gated(call, &round, &mut asks).await;
            let mut again = false;
            if never_asks {
                let refused = std::mem::take(&mut round.refused);
                let (rest, lent) = self
                    .lend_refused_programs(call, &owner, refused, loans)
                    .await;
                round.refused = rest;
                again = lent;
            }
            let hold_lent = self.lend_held_host(run, round.held.as_ref(), never_asks, loans);
            if !(again || hold_lent || released) {
                return round;
            }
        }
    }

    /// What a held `terminal.create` or `run.start` of `round` does, judged by the program it
    /// would run: `Go` when the level lets it through (and the `asks` of that kind are cleared
    /// so the call runs again without the hold, whose result is dropped), `Card` or `Refuse`
    /// otherwise. `None` for a round with no such hold.
    async fn gated_step(
        &self,
        call: &PluginCall<'_>,
        round: &CallRound,
    ) -> Option<(bool, HeldCall)> {
        let (run, id) = (call.run, call.id);
        let step = match (&round.gated.0, &round.gated.1) {
            (Some(hold), _) => (
                true,
                self.held_call(
                    run,
                    id,
                    super::terminal_gate::is_terminal_card,
                    "capability:terminal",
                    hold.argv.first().map(|p| program_name(p)),
                )
                .await,
            ),
            (None, Some(hold)) => (
                false,
                self.held_call(
                    run,
                    id,
                    super::run_gate::is_run_card,
                    "capability:run",
                    hold.argv.first().map(|p| program_name(p)),
                )
                .await,
            ),
            (None, None) => return None,
        };
        // A store that cannot be read holds the call on its card.
        Some((step.0, step.1.unwrap_or(HeldCall::Card)))
    }

    /// Clears the `asks` of a hold that [`Engine::gated_step`] lets through; whether it did.
    async fn release_gated(
        &self,
        call: &PluginCall<'_>,
        round: &CallRound,
        asks: &mut (bool, bool),
    ) -> bool {
        match self.gated_step(call, round).await {
            Some((terminal, HeldCall::Go)) => {
                if terminal {
                    asks.0 = false;
                } else {
                    asks.1 = false;
                }
                true
            }
            _ => false,
        }
    }

    /// One run of the call through the host, with the desks that catch what holds or refuses
    /// it. While it runs, the runner is lent what this turn lent the plugin, and what the
    /// conversation lent it when it `never_asks` ([`super::lending`]); a Stop that drops the
    /// call takes the lend back too.
    async fn call_once(
        &self,
        call: &PluginCall<'_>,
        never_asks: bool,
        (terminal_asks, run_asks): (bool, bool),
    ) -> CallRound {
        let PluginCall {
            run,
            id,
            plugin,
            tool,
            slug,
            ..
        } = *call;
        let _lend = self.lend_for_call(run, slug, plugin, never_asks);
        let ticket = self.refusals.begin(slug, plugin);
        let origin = self.origins.begin(&run.conv.id, plugin);
        let creates = self.terminals.begin(&run.conv.id, plugin, terminal_asks);
        let runs = self.runs.begin(&run.conv.id, plugin, run_asks);
        // While the call runs, what its plugin reaches beyond its permissions is put to
        // this turn's approval level, which may ask the person (step ③,
        // [`super::grant_hold`]).
        let pump = self.grants.pump(&run.conv.id, plugin);
        // And what the plugin asks the person itself, always shown ([`super::plugin_confirm`]).
        let confirms = self.confirms.pump(&run.conv.id, plugin);
        let tool_call = self.ports.plugins.call_tool_titled(
            call.caller,
            call.folder,
            slug,
            plugin,
            tool,
            call.input,
        );
        let serve = self.serve_grants(run, id, plugin, tool, &pump);
        let asks = self.serve_confirms(run, id, &confirms);
        futures_util::pin_mut!(tool_call, serve, asks);
        let beside = futures_util::future::select(serve, asks);
        let outcome = match futures_util::future::select(tool_call, beside).await {
            Either::Left((outcome, _)) => outcome,
            Either::Right((Either::Left((never, _)) | Either::Right((never, _)), _)) => {
                match never {}
            }
        };
        self.close_plugin_confirms(run, id).await;
        CallRound {
            outcome,
            gated: (creates.take(), runs.take()),
            refused: ticket.take(),
            held: origin.take(),
        }
    }

    /// Never ask: a program the sandbox refused the plugin is found on the machine and lent to
    /// the conversation (never written to the grant); a program not found is no refusal a grant
    /// could cure and is noted in `loans`. Returns the refusals left, and whether any program
    /// was lent, so the call runs again.
    async fn lend_refused_programs(
        &self,
        call: &PluginCall<'_>,
        owner: &GrantOwner,
        refused: Vec<Refusal>,
        loans: &mut NeverAskLoans,
    ) -> (Vec<Refusal>, bool) {
        let mut rest = Vec::new();
        let mut again = false;
        for r in refused {
            if !is_lendable_program(&r, owner) || loans.programs >= NEVER_ASKS_PROGRAMS_MAX {
                rest.push(r);
                continue;
            }
            if self
                .never_ask_lend(call.run, call.slug, owner, &r.target)
                .await
                .is_some()
            {
                let entry = crate::plugin::grant_log::never_ask(call.slug, owner, &r.target);
                self.gateway.log_grant(&[entry]);
                loans.programs += 1;
                again = true;
            } else if !loans.missing.contains(&r.target) {
                loans.missing.push(r.target);
            }
        }
        (rest, again)
    }

    /// Never ask: the host a call is held on is lent to the conversation, as Allow once does,
    /// and the call runs again; a few times at most (a redirect to another host holds again),
    /// so a host that stays held cannot loop. Whether it was lent.
    fn lend_held_host(
        &self,
        run: &Run,
        held: Option<&OriginHold>,
        never_asks: bool,
        loans: &mut NeverAskLoans,
    ) -> bool {
        match held {
            Some(hold) if never_asks && loans.hosts < NEVER_ASKS_HOSTS_MAX => {
                self.origins.lend(&run.conv.id, &hold.host);
                loans.hosts += 1;
                true
            }
            _ => false,
        }
    }

    /// The call's end from the round that stands: a card that holds the turn, else, when the
    /// call failed, the refusals as its error text (or the programs not found), else the
    /// result with its images kept and a line after it for each refusal. The
    /// `permission-refused` cards are raised whether the call failed or not.
    async fn end_call(
        &self,
        call: &PluginCall<'_>,
        round: CallRound,
        missing: Vec<String>,
    ) -> Result<PluginEnded, EngineError> {
        let (run, id, plugin, tool) = (call.run, call.id, call.plugin, call.tool);
        // What would wait on the person's card (a host to open, a terminal, a run) is refused
        // in an unattended run.
        let held = round.held.is_some() || round.gated.0.is_some() || round.gated.1.is_some();
        if held && run.turn.unattended {
            let refused = self.refuse_unattended(run, &format!("{plugin}.{tool}"));
            return Ok(PluginEnded::failed(refused));
        }
        if let Some(hold) = round.held {
            let card = self.origin_card(run, id, plugin, tool, hold);
            return Ok(PluginEnded::held_on(card));
        }
        // The level's verdict on the program the hold names: a Deny refuses with no card.
        if let Some((_, HeldCall::Refuse(why))) = self.gated_step(call, &round).await {
            return Ok(PluginEnded::failed(why));
        }
        let gate_card = match round.gated {
            (Some(hold), _) => Some(self.terminal_card(run, id, hold)),
            (None, Some(hold)) => Some(self.run_card(run, id, hold)),
            (None, None) => None,
        };
        if let Some(card) = gate_card {
            return Ok(PluginEnded::held_on(card));
        }
        let (mut ended, returned) = self.plugin_result(run, id, plugin, tool, round.outcome);
        let dotted = format!("{plugin}.{tool}");
        let refused = round.refused;
        // A call that succeeded dealt with what it was refused, or found absent, itself (a
        // probe of an optional program): its result stands. Only a call that failed has the
        // reason as its result.
        let mut refusal_lines = None;
        if let Some((text, refusal_cards)) = self.refused_cards(run, id, &dotted, refused).await? {
            // The cards either way: the person may still allow what was refused.
            ended.cards.extend(refusal_cards);
            if ended.is_error {
                ended.content = text;
                return Ok(ended);
            }
            refusal_lines = Some(text);
        }
        if ended.is_error && !missing.is_empty() {
            let lines: Vec<String> = missing
                .iter()
                .map(|p| format!("program not found: {p} (it is not on this machine)"))
                .collect();
            ended.content = lines.join("\n");
            ended.is_error = true;
            return Ok(ended);
        }
        let (images, notes) = self.keep_tool_images(&run.conv.id, returned).await?;
        ended.images = images;
        // The refusals last, after the result and what is said of its images, so the model
        // knows the result was made without them.
        for note in notes.iter().chain(&refusal_lines) {
            super::tool_images::push_line(&mut ended.content, note);
        }
        Ok(ended)
    }

    fn plugin_result(
        &self,
        run: &Run,
        id: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        outcome: Result<ToolOutcome, PluginError>,
    ) -> (PluginEnded, Vec<ReturnedImage>) {
        match outcome {
            Err(PluginError::NotFound { .. }) => (
                PluginEnded::failed(format!("unknown tool: {plugin}.{tool}")),
                Vec::new(),
            ),
            Err(e) => (PluginEnded::failed(e.to_string()), Vec::new()),
            Ok(out) => {
                let card = out.card.map(|c| {
                    let mut card = self.new_card(
                        &run.turn,
                        Some(id.clone()),
                        CardBody::Plugin(c.card),
                        c.fallback,
                    );
                    card.owner = plugin.to_string();
                    card.status = None;
                    card
                });
                let ended = PluginEnded {
                    failure: (out.is_error && out.secret_store_locked)
                        .then_some(ToolFailure::SecretStoreLocked),
                    content: out.content,
                    is_error: out.is_error,
                    cards: card.into_iter().collect(),
                    images: Vec::new(),
                    held: None,
                };
                (ended, out.images)
            }
        }
    }
}
