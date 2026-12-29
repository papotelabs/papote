//! The engine's reading of approval levels (wiki: Permissions and approval levels › 4 and 5;
//! spec: Approval levels per workspace): the level a turn runs on, and its workspace's Always
//! deny list, are read when the drive starts and again when the person changes the
//! conversation's level during the turn ([`super::live_choice`]), and each gate asks the latest
//! about the act at hand
//! (`tool:git.push`, `program:bash`, `agent.call:nested:rust.writer`…), whose size comes from
//! the Risk sizes table, or for a plugin's tool from its manifest.
//!
//! The order a decision is answered in: the locked rows, the workspace's Always deny, the
//! level's rules, then its Everything else ([`ApprovalLevel::decide_item`]).

use super::drive::Run;
use super::{Engine, EngineError};
use crate::approval_levels::{LevelScope, LevelStore, all, resolve};
use crate::choice::ApprovalMode;
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::permission_items::{
    Act, ApprovalLevel, Item, Matched, NeverUsed, Preset, Rule, Size, State, Verdict, locked_rules,
};
use crate::plugin::manifest::ConfirmReason;
use crate::plugin::names::PluginId;
use std::sync::Arc;
use ts_rs::TS;

/// What a level answers an act it cannot read: ask, the safe answer.
const ASK: Verdict = Verdict {
    state: State::Ask,
    once_a_turn: false,
    matched: Matched::EverythingElse,
};

/// The level a conversation runs on and its workspace's Always deny list, read together: what
/// every gate of a turn judges by.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LevelHere {
    /// The level, as its workspace (or the template) has it.
    pub level: ApprovalLevel,
    /// The workspace's Always deny list (the template's outside any workspace).
    pub always_deny: Vec<Item>,
}

impl Engine {
    /// Uses `store` for the levels, the Always deny lists and the Risk sizes table. Without it
    /// only Papote's four levels exist, and nothing is always denied.
    pub fn with_levels(mut self, store: Arc<dyn LevelStore>) -> Self {
        self.levels = store;
        self
    }

    /// The level `mode` names in `workspace` (the template outside any workspace), with that
    /// scope's Always deny list. A level that is gone is the default level. A store that cannot
    /// be read fails closed, and so does an Always deny list that cannot be read: the level is
    /// Ask every, Papote's own, whatever the person's settings were.
    pub(super) async fn level_for(
        &self,
        workspace: Option<&WorkspaceSlug>,
        mode: &ApprovalMode,
    ) -> LevelHere {
        let scope = LevelScope::of(workspace);
        let (always_deny, denied_read) = match self.levels.always_deny(&scope).await {
            Ok(items) => (items, true),
            Err(e) => {
                eprintln!(
                    "papote-core: the Always deny list of {scope} could not be read, \
                     asking before everything: {e}"
                );
                (Vec::new(), false)
            }
        };
        let level = match self.levels.levels(&scope).await {
            Ok(stored) if denied_read => resolve(mode, &stored),
            _ => ApprovalLevel::preset(Preset::AskEvery),
        };
        LevelHere { level, always_deny }
    }

    /// What `run`'s level says about the act `text` (`program:bash`). An act that is not one
    /// (a name with a character an item refuses) asks.
    pub(super) fn judge(&self, run: &Run, text: &str) -> Verdict {
        match Act::parse(text) {
            Ok(act) => {
                let here = run.level_here();
                here.level.decide(&act, &here.always_deny, &run.sizes)
            }
            Err(_) => ASK,
        }
    }

    /// What `run`'s level says about a call of `plugin`'s bare `tool`, sized by the person's
    /// Risk sizes table when a row covers it, else as its manifest says (`tools.<name>.size`,
    /// small when it says nothing). Also the reason the gate's card gives, for a tool that is
    /// not small. A tool of an MCP link the turn offers is sized as the person set it on the
    /// link (medium until they change it), and has no manifest reason.
    pub(super) fn judge_tool(
        &self,
        run: &Run,
        plugin: &PluginId,
        tool: &str,
    ) -> (Verdict, Option<ConfirmReason>) {
        self.judge_tool_in(run, &run.level_here(), plugin, tool)
    }

    /// [`Engine::judge_tool`] by the level `here` rather than the one the run holds.
    fn judge_tool_in(
        &self,
        run: &Run,
        here: &LevelHere,
        plugin: &PluginId,
        tool: &str,
    ) -> (Verdict, Option<ConfirmReason>) {
        let link_size = self
            .frozen_links(&run.turn.id)
            .and_then(|links| links.size(&format!("{plugin}.{tool}")));
        let (marked, size) = if let Some(size) = link_size {
            (None, size)
        } else {
            let found = self.ports.plugins.found();
            let manifest = found.get(plugin.as_str());
            (
                manifest.and_then(|m| m.confirm.get(tool).copied()),
                manifest
                    .and_then(|m| m.tool_sizes.get(tool).copied())
                    .unwrap_or(Size::Small),
            )
        };
        let verdict = match Act::parse(&format!("tool:{plugin}.{tool}")) {
            Ok(act) => here
                .level
                .decide_declared(&act, &here.always_deny, &run.sizes, size),
            Err(_) => ASK,
        };
        (verdict, marked)
    }

    /// When the person answers a plugin tool's card, the call's act judged again by the level
    /// and Always deny list read now: a Deny added while the card waited refuses the call.
    /// `Err` is the call's error text.
    pub(super) async fn recheck_plugin_tool(
        &self,
        run: &Run,
        plugin: &PluginId,
        tool: &str,
    ) -> Result<(), String> {
        let here = self
            .level_for(run.conv.workspace.as_ref(), &run.approval_mode())
            .await;
        match self.judge_tool_in(run, &here, plugin, tool).0.state {
            State::Deny => Err(format!(
                "refused by the agent's approval level: {plugin}.{tool} is not allowed here \
                 any more (denied while the card waited)"
            )),
            _ => Ok(()),
        }
    }

    /// Whether `run`'s level lets every everyday act go ahead ([`ApprovalLevel::asks_nothing`]:
    /// *Only most important* and *Never ask*): a gate that only asks to be safe (a plugin
    /// tool's first use, `papote.confirm`) lets the call through, and programs and hosts are
    /// lent to the conversation. The locked rows and the person's own cards may still ask.
    pub(super) fn asks_nothing(&self, run: &Run) -> bool {
        run.level_here().level.asks_nothing(&run.sizes)
    }

    /// Whether `run`'s conversation never asks ([`ApprovalLevel::never_asks`]: no row of its
    /// level asks, *Never ask*): the cards Papote shows on every other level go ahead at once.
    pub(super) fn never_asks(&self, run: &Run) -> bool {
        run.level_here().level.never_asks()
    }

    // ---- The levels of a workspace or of the template (Settings › Agents & models › Approval levels) ----

    /// `Ok` when `scope` is the template or a workspace that exists.
    ///
    /// # Errors
    /// [`EngineError::NotFound`] for a workspace that is none.
    pub(super) async fn check_scope(&self, scope: &LevelScope) -> Result<(), EngineError> {
        if let Some(ws) = scope.workspace() {
            self.workspace(ws).await?;
        }
        Ok(())
    }

    /// Every level of `scope`: Papote's four (as edited there), then the person's own.
    pub async fn levels(&self, scope: &LevelScope) -> Result<Vec<LevelEntry>, EngineError> {
        self.check_scope(scope).await?;
        let all = all(&self.levels.levels(scope).await?);
        Ok(all.into_iter().map(LevelEntry::from).collect())
    }

    /// The level `id` of `scope`, and the rules that can never match in it, the scope's Always
    /// deny list counted.
    pub async fn level_in(
        &self,
        scope: &LevelScope,
        id: &ApprovalMode,
    ) -> Result<LevelView, EngineError> {
        self.ensure_level(scope, id).await?;
        let level = resolve(id, &self.levels.levels(scope).await?);
        let always_deny = self.levels.always_deny(scope).await?;
        let never_used = level.never_used(&always_deny, &self.risk_sizes().await);
        Ok(LevelView {
            level: level.into(),
            never_used,
        })
    }

    /// [`Engine::save_level`], the security settings held by the caller.
    pub(super) async fn save_level_held(
        &self,
        scope: &LevelScope,
        level: ApprovalLevel,
    ) -> Result<LevelEntry, EngineError> {
        self.check_scope(scope).await?;
        let level = checked(level)?;
        self.levels.save_level(scope, &level).await?;
        Ok(level.into())
    }

    /// A new level of the person's own in `scope`, a copy of the level `copy` there with the
    /// name `name`, its id made from the name and unique in the scope.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for an empty name; [`EngineError::NotFound`] when `copy` is no
    /// level of the scope.
    pub async fn new_level(
        &self,
        scope: &LevelScope,
        copy: &ApprovalMode,
        name: &str,
    ) -> Result<LevelEntry, EngineError> {
        let base = self.level_in(scope, copy).await?.level.level;
        let taken: Vec<String> = self
            .levels(scope)
            .await?
            .into_iter()
            .map(|l| l.level.id)
            .collect();
        let id = unique_id(name, &taken);
        self.save_level(
            scope,
            ApprovalLevel {
                id,
                name: name.trim().to_owned(),
                ..base
            },
        )
        .await
    }

    /// [`Engine::reset_level`], the security settings held by the caller. The level gets
    /// Papote's own rows, from code, never the template's: a workspace keeps them as its own,
    /// the template forgets its edit (it keeps only what differs from Papote's).
    pub(super) async fn reset_level_held(
        &self,
        scope: &LevelScope,
        id: &ApprovalMode,
    ) -> Result<LevelEntry, EngineError> {
        let Some(preset) = Preset::from_id(id.as_str()) else {
            return Err(EngineError::Invalid(format!(
                "{id} is not one of Papote's levels: nothing to go back to"
            )));
        };
        self.check_scope(scope).await?;
        let papotes = ApprovalLevel::preset(preset);
        match scope {
            LevelScope::Template => {
                self.levels.delete_level(scope, id.as_str()).await?;
            }
            LevelScope::Workspace(_) => self.levels.save_level(scope, &papotes).await?,
        }
        Ok(papotes.into())
    }

    /// The Always deny list of `scope`, in order.
    pub async fn always_deny(&self, scope: &LevelScope) -> Result<Vec<Item>, EngineError> {
        self.check_scope(scope).await?;
        Ok(self.levels.always_deny(scope).await?)
    }

    /// [`Engine::save_always_deny`], the security settings held by the caller. An item given
    /// twice is kept once, where first given.
    pub(super) async fn save_always_deny_held(
        &self,
        scope: &LevelScope,
        items: Vec<Item>,
    ) -> Result<Vec<Item>, EngineError> {
        self.check_scope(scope).await?;
        let mut kept: Vec<Item> = Vec::with_capacity(items.len());
        for item in items {
            if !kept.contains(&item) {
                kept.push(item);
            }
        }
        if kept.len() > MAX_RULES {
            return Err(EngineError::Invalid(format!(
                "the Always deny list has at most {MAX_RULES} items"
            )));
        }
        self.levels.save_always_deny(scope, &kept).await?;
        Ok(kept)
    }

    /// **Try it**: what the level `id` of `scope` answers the act `act`, its Always deny list
    /// counted, and which row answers.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when `act` is not an act (`program:bash`, a value);
    /// [`EngineError::NotFound`] when `id` is no level.
    pub async fn try_level(
        &self,
        scope: &LevelScope,
        id: &ApprovalMode,
        act: &str,
    ) -> Result<Verdict, EngineError> {
        self.ensure_level(scope, id).await?;
        let act = Act::parse(act).map_err(|e| EngineError::Invalid(e.to_string()))?;
        let sizes = self.risk_sizes().await;
        let level = resolve(id, &self.levels.levels(scope).await?);
        let always_deny = self.levels.always_deny(scope).await?;
        Ok(level.decide(&act, &always_deny, &sizes))
    }

    /// `Ok` when `mode` names a level of `scope`: one of Papote's four or one of the person's
    /// own kept there.
    ///
    /// # Errors
    /// [`EngineError::NotFound`] when it names none, or `scope` is a workspace that is none.
    pub async fn ensure_level(
        &self,
        scope: &LevelScope,
        mode: &ApprovalMode,
    ) -> Result<(), EngineError> {
        self.check_scope(scope).await?;
        if Preset::from_id(mode.as_str()).is_some() {
            return Ok(());
        }
        let stored = self.levels.levels(scope).await?;
        if stored.iter().any(|l| l.id == mode.as_str()) {
            return Ok(());
        }
        Err(EngineError::not_found(
            NotFoundReason::UnknownLevel,
            format!("approval level {mode} in {scope}"),
        ))
    }
}

/// The most rows a level may have, and the most items an Always deny list may have.
pub const MAX_RULES: usize = 200;

/// A level as Settings and the agent chip show it: the level itself, whether it is one of
/// Papote's four (edited and reset, never deleted), and the locked rows that come before its
/// rules (in every level that asks at all; none in one that never asks). The shell reads both
/// here rather than keeping its own copy.
#[derive(Debug, Clone, PartialEq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LevelEntry {
    /// The level, as its workspace (or the template) keeps it.
    #[serde(flatten)]
    pub level: ApprovalLevel,
    /// One of Papote's four levels.
    pub built_in: bool,
    /// The locked rows, in the order a level answers from them (`Matched::Locked` indexes);
    /// empty for a level that never asks, which they do not apply to.
    pub locked: Vec<Rule>,
}

impl From<ApprovalLevel> for LevelEntry {
    fn from(level: ApprovalLevel) -> Self {
        LevelEntry {
            built_in: Preset::from_id(&level.id).is_some(),
            locked: if level.never_asks() {
                Vec::new()
            } else {
                locked_rules()
            },
            level,
        }
    }
}

/// A level of a workspace (or of the template), with the rules that can never match.
#[derive(Debug, Clone, PartialEq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LevelView {
    /// The level.
    pub level: LevelEntry,
    /// Rules a row above covers (a locked row, an Always deny item, a rule), for the editor's
    /// "Never used" warning.
    pub never_used: Vec<NeverUsed>,
}

/// What names a level: conversations and defaults, counted for the card before a deletion and
/// moved by it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, TS)]
#[ts(export)]
pub struct LevelUses {
    /// Conversations that run on it.
    pub conversations: usize,
    /// Agent defaults and general defaults that set it.
    pub defaults: usize,
}

/// `level` if its shape is allowed; the "once a turn" flag is kept only on Ask rules.
fn checked(mut level: ApprovalLevel) -> Result<ApprovalLevel, EngineError> {
    let bad = |why: String| Err(EngineError::Invalid(why));
    if let Err(e) = ApprovalMode::new(&level.id) {
        return bad(e.to_string());
    }
    level.name = level.name.trim().to_owned();
    if level.name.is_empty() || level.name.chars().count() > 80 {
        return bad("a level's name is 1 to 80 characters".into());
    }
    if level.description.chars().count() > 500 {
        return bad("a level's description is at most 500 characters".into());
    }
    if level.rules.len() > MAX_RULES {
        return bad(format!("a level has at most {MAX_RULES} rules"));
    }
    for rule in &mut level.rules {
        rule.once_a_turn &= rule.state == State::Ask;
    }
    Ok(level)
}

/// An id made from `name` that none of `taken` has: lower case words joined by `-`, then `-2`,
/// `-3`… when it is taken (`level` for a name with no letter or digit).
fn unique_id(name: &str, taken: &[String]) -> String {
    let mut base: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    base = base
        .split('-')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    base.truncate(40);
    let base = base.trim_matches('-').to_owned();
    let base = if base.is_empty() {
        "level".to_owned()
    } else {
        base
    };
    if !taken.contains(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::unique_id;

    #[test]
    fn an_id_is_made_from_the_name_and_is_unique() {
        assert_eq!(unique_id("My Level!", &[]), "my-level");
        assert_eq!(unique_id("  ", &[]), "level");
        assert_eq!(unique_id("Ask every", &["ask-every".into()]), "ask-every-2");
        let taken = ["x".to_owned(), "x-2".to_owned()];
        assert_eq!(unique_id("x", &taken), "x-3");
        assert!(unique_id(&"a".repeat(100), &[]).len() <= 40);
    }
}
