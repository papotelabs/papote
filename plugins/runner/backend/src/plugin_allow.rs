//! The conversation's `allow` card and the agents' two ways to an approval (wiki: Runner plugin,
//! Approval).
//!
//! - **The card** (`conversation.card`, kind [`CARD`], drawn by `views/allowCard.ts`): what the
//!   person allows, as the tab's **Allow** shows it (the script as [`listed`] gives it, without
//!   its runs). Its **Allow** calls the `allow` handler with the card's `digest`, so a line
//!   changed since the card was drawn is refused, never allowed unseen; it reads the script's
//!   state now with the `script` handler ([`Runner::script_now`]), which never asks the core.
//! - **`ask_allow`** answers at once with the card for a script that needs the person's OK, and
//!   `start` or `restart` of such a script answers `{ started: false, reason: "needs-ok" }`
//!   carrying the same card ([`Runner::needs_ok`]): a result, not an error, so the card is drawn
//!   and the agent reads plainly that nothing ran.
//! - **`allow_script`**, declared `large` in `plugin.json`, so the workspace's approval level
//!   judges each call (the person confirms it at the shipped levels; a rule may let agents do it
//!   alone, or refuse it), records the approval as an agent's ([`By::Agent`]), which the tab
//!   shows as "allowed by an agent". The `digest` `list_scripts` read is required: a call without
//!   it, or after the line changed, is refused.
//! - **Decline** on the card calls the `decline` handler ([`Runner::decline`]), checked as `allow`
//!   is (the card's `digest`; a handler, so only the plugin's views reach it, never an agent). The
//!   declined digest is kept beside the approvals: while the line is that one, `listed` says
//!   `declined`, and `ask_allow`, `start`, `restart` and `allow_script` show no card and tell the
//!   agent the person declined ([`declined_words`]). The person's Allow, or a save in the tab,
//!   clears it.

use super::agent::CONVERSATION_META;
use super::{Runner, SCRIPTS_CHANGED, listed, now_ms, refused};
use crate::approval::{By, State, digest};
use crate::file::{Entry, SHOWN};
use crate::script::Script;
use papote_plugin_sdk::{Args, Outbox, RpcError, ToolResult};
use serde_json::{Value, json};

/// The kind of the card, which the manifest's `conversation.card` draws.
pub const CARD: &str = "allow";

/// The script's line as the person reads it.
fn line_of(script: &Script) -> String {
    script.line().unwrap_or_else(|| script.argv.join(" "))
}

/// What an agent is told of a line the person declined, whatever tool it called.
fn declined_words(script: &Script) -> String {
    format!(
        "The person declined {} (`{}`): nothing ran, nothing was allowed and no card was shown. Do not ask again (ask_allow, start, restart or allow_script) unless the person says so; they can still allow it themselves in the Runner tab.",
        script.name,
        line_of(script)
    )
}

impl Runner {
    /// The `script` handler: `{ script }`, the script named `name` as [`listed`] gives it now,
    /// without its runs, or null when the file has no script of that name. Nothing is asked of
    /// the core, so a view that does not act for the person (the card) may call it.
    pub(super) fn script_now(&self, name: &str) -> Result<Value, RpcError> {
        let scripts = self.readable()?;
        let records = self.approvals.records();
        let script = scripts.index_of(name).map(|i| card_data(&listed(&scripts.entries[i], &records, &[])));
        Ok(json!({ "script": script }))
    }

    /// The `decline` handler, the card's **Decline**: notes that the person declined the script
    /// as the card showed it (`digest`; a line changed since is refused, as `allow` refuses it),
    /// and answers `{ script }` as `script` does. A script already allowed is left as it is.
    pub(super) fn decline(&mut self, args: &Args<'_>, out: &mut Outbox) -> Result<Value, RpcError> {
        let name = args.string("name").map_err(RpcError::invalid_params)?;
        let shown = args.string("digest").map_err(RpcError::invalid_params)?;
        let script = self.valid(&self.readable()?, name)?;
        if digest(&script) != shown {
            return Err(refused("changed", format!("{name} changed in {SHOWN} since it was shown: look at it again")));
        }
        if let State::NeedsOk { .. } = self.approvals.state(&script) {
            self.approvals.decline(&script, now_ms()).map_err(RpcError::failed)?;
            out.event(SCRIPTS_CHANGED, json!({}));
        }
        self.script_now(name)
    }

    /// Whether the person declined `script` as it is now.
    fn is_declined(&self, script: &Script) -> bool {
        self.approvals.records().declined(script, &digest(script))
    }

    /// The valid script named `name`, its entry as the file holds it, and whether it may start.
    fn read_script(&self, name: &str) -> Result<(Entry, Script, State), String> {
        let scripts = self.readable().map_err(|e| e.message)?;
        let script = self.valid(&scripts, name).map_err(|e| e.message)?;
        let i = scripts.index_of(name).unwrap_or_default();
        let state = self.approvals.state(&script);
        Ok((scripts.entries[i].clone(), script, state))
    }

    /// `result` with the `allow` card of `entry`, a script that needs the person's OK.
    fn with_allow_card(&self, result: ToolResult, entry: &Entry, script: &Script) -> ToolResult {
        let data = card_data(&listed(entry, &self.approvals.records(), &[]));
        let fallback = format!("{} needs your OK before it can run: {}. Open it in the Runner tab and choose Allow.", script.name, line_of(script));
        result.with_card(CARD, data, fallback)
    }

    /// The answer of `start` or `restart` to a script that needs the person's OK: nothing ran,
    /// and the card lets the person allow it right there.
    pub(super) fn needs_ok(&self, entry: &Entry, script: &Script) -> ToolResult {
        let name = &script.name;
        if self.is_declined(script) {
            return ToolResult::json(&json!({ "started": false, "reason": "declined", "script": name, "message": declined_words(script) }));
        }
        let message = format!(
            "{name} needs the person's OK before it can run: it was written outside the Runner tab's form (by an agent, a git pull or a hand edit) and the person has not allowed this line. Nothing ran. A card with Allow is shown to the person in the conversation: tell them to look at it, then wait for their answer (end your turn). Do not call start again in a loop; start {name} once they say it is allowed."
        );
        let answer = json!({ "started": false, "reason": "needs-ok", "script": name, "message": message });
        self.with_allow_card(ToolResult::json(&answer), entry, script)
    }

    /// `ask_allow`: the card for a script that needs the person's OK; for one already allowed,
    /// says so with no card.
    pub(super) fn ask_allow(&self, args: &Args<'_>) -> Result<ToolResult, String> {
        let (entry, script, state) = self.read_script(args.string("name")?)?;
        let (name, line) = (&script.name, line_of(&script));
        if state == State::Allowed {
            return Ok(ToolResult::text(format!("{name} is already allowed as it is (`{line}`): no card was shown. Start it.")));
        }
        if self.is_declined(&script) {
            return Ok(ToolResult::text(declined_words(&script)));
        }
        let said = format!(
            "A card asking the person to allow {name} (`{line}`) is shown in the conversation. Nothing is allowed yet: tell the person to check the line and click Allow on the card, then wait for their answer (end your turn). Start {name} once they say it is allowed; do not call ask_allow or start again in a loop."
        );
        Ok(self.with_allow_card(ToolResult::text(said), &entry, &script))
    }

    /// `allow_script`: records the script as allowed by the calling agent, only the very line
    /// whose `digest` it gives (required: a call without it is refused).
    pub(super) fn allow_script(&mut self, args: &Args<'_>, meta: &Value, out: &mut Outbox) -> Result<ToolResult, String> {
        let name = args.string("name")?;
        let Some(read) = args.opt_string("digest")? else {
            return Err(format!(
                "{name} was not allowed: digest is required. Call list_scripts first, check the line of {name}, then call allow_script again with the digest it gave."
            ));
        };
        let (_, script, state) = self.read_script(name)?;
        if read != digest(&script) {
            return Err(format!(
                "{} was not allowed: it changed in {SHOWN} since you read it (its digest is not the one given). Read it again with list_scripts and check its line before allowing it.",
                script.name
            ));
        }
        let line = line_of(&script);
        if state == State::Allowed {
            return Ok(ToolResult::text(format!("{} is already allowed as it is (`{line}`): nothing was recorded. Start it.", script.name)));
        }
        if self.is_declined(&script) {
            return Err(declined_words(&script));
        }
        let conversation = &meta[CONVERSATION_META];
        let title = conversation["title"].as_str();
        let by = By::Agent { conversation: conversation["id"].as_str().map(str::to_owned), title: title.map(str::to_owned) };
        self.approvals.record(&script, by, now_ms())?;
        out.event(SCRIPTS_CHANGED, json!({}));
        let who = title.map_or_else(|| "an agent".to_owned(), |t| format!("an agent ({t})"));
        out.notice(&format!("{} was allowed by an agent", script.name), Some(&format!("Allowed by {who}: {line}. The Runner tab shows who allowed it.")));
        let folder = script.cwd.as_deref().unwrap_or("the workspace folder");
        Ok(ToolResult::text(format!(
            "Allowed {}: `{line}` in {folder}. It is recorded as allowed by an agent, and the Runner tab shows it so. start can run it now; if its line changes, it needs an OK again.",
            script.name
        )))
    }
}

/// A listed script as the card draws it: without its runs, which the card does not show.
fn card_data(listed: &Value) -> Value {
    let mut data = listed.clone();
    if let Some(o) = data.as_object_mut() {
        o.remove("run");
        o.remove("worktreeRuns");
    }
    data
}
