//! The engine's reading of approval levels (wiki: Permissions and approval levels › 4 and 5):
//! the level a turn runs on is read when the drive starts, and each gate asks it about the act
//! at hand (`tool:git.push`, `program:bash`, `agent.call:nested:rust.writer`…), whose size comes
//! from the Risk sizes table, or for a plugin's tool from its manifest.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::approval_levels::{LevelStore, all, resolve};
use crate::choice::ApprovalMode;
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::permission_items::{
    Act, ApprovalLevel, Kind, LevelOverride, Matched, NeverUsed, Preset, RiskSizes, Rule, Size,
    SizeRow, State, Verdict, locked_rules,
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

impl Engine {
    /// Uses `store` for the person's own approval levels and each workspace's overrides. Without
    /// it only Papote's four levels exist.
    pub fn with_levels(mut self, store: Arc<dyn LevelStore>) -> Self {
        self.levels = store;
        self
    }

    /// The level `mode` names in `workspace`, with that workspace's changes. A level that is
    /// gone, or a store that cannot be read, is the default level: the safe answer asks.
    pub(super) async fn level_for(
        &self,
        workspace: Option<&WorkspaceSlug>,
        mode: &ApprovalMode,
    ) -> ApprovalLevel {
        let stored = self.levels.levels().await.unwrap_or_default();
        let changes = match workspace {
            Some(ws) => self.levels.overrides(ws).await.unwrap_or_default(),
            None => Vec::new(),
        };
        resolve(
            mode,
            &stored,
            changes.iter().find(|c| c.level == mode.as_str()),
        )
    }

    /// What `run`'s level says about the act `text` (`program:bash`). An act that is not one
    /// (a name with a character an item refuses) asks.
    pub(super) fn judge(&self, run: &Run, text: &str) -> Verdict {
        match Act::parse(text) {
            Ok(act) => run.level.decide(&act, &run.sizes),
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
            Ok(act) => run.level.decide_declared(&act, &run.sizes, size),
            Err(_) => ASK,
        };
        (verdict, marked)
    }

    /// Whether `run`'s conversation is set to never ask: its level lets every important act go
    /// ahead (only adding a permission to a plugin may still ask).
    pub(super) fn never_asks(&self, run: &Run) -> bool {
        run.level.asks_nothing(&run.sizes)
    }

    // ---- The levels the person keeps (Settings › Agents › Approval levels) ----

    /// Every level the person has: Papote's four (as edited), then their own.
    pub async fn levels(&self) -> Result<Vec<LevelEntry>, EngineError> {
        let all = all(&self.levels.levels().await?);
        Ok(all.into_iter().map(LevelEntry::from).collect())
    }

    /// The level `id`, as it stands in `workspace` (its overrides applied; none: the global
    /// one), and the rules that can never match in it.
    pub async fn level_in(
        &self,
        workspace: Option<&WorkspaceSlug>,
        id: &ApprovalMode,
    ) -> Result<LevelView, EngineError> {
        self.ensure_level(id).await?;
        let level = self.level_for(workspace, id).await;
        let never_used = level.never_used(&self.risk_sizes().await);
        Ok(LevelView {
            level: level.into(),
            never_used,
        })
    }

    /// Saves `level` (an edit of a built-in level, or the person's own), as it is: its id
    /// well formed, its name and description of a sensible length, at most [`MAX_RULES`] rules.
    /// "Once a turn" is kept only on an Ask rule.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when the level breaks one of those rules.
    pub async fn save_level(&self, level: ApprovalLevel) -> Result<LevelEntry, EngineError> {
        let level = checked(level)?;
        self.levels.save_level(&level).await?;
        Ok(level.into())
    }

    /// A new level of the person's own, a copy of the level `copy` with the name `name`, its id
    /// made from the name and unique.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for an empty name; [`EngineError::NotFound`] when `copy` is no
    /// level.
    pub async fn new_level(
        &self,
        copy: &ApprovalMode,
        name: &str,
    ) -> Result<LevelEntry, EngineError> {
        let base = self.level_in(None, copy).await?.level.level;
        let taken: Vec<String> = self
            .levels()
            .await?
            .into_iter()
            .map(|l| l.level.id)
            .collect();
        let id = unique_id(name, &taken);
        self.save_level(ApprovalLevel {
            id,
            name: name.trim().to_owned(),
            ..base
        })
        .await
    }

    /// Takes a built-in level back to Papote's rows (**Reset to Papote's**). A custom level has
    /// nothing to go back to: [`EngineError::Invalid`].
    pub async fn reset_level(&self, id: &ApprovalMode) -> Result<LevelEntry, EngineError> {
        let Some(preset) = Preset::from_id(id.as_str()) else {
            return Err(EngineError::Invalid(format!(
                "{id} is not one of Papote's levels: nothing to go back to"
            )));
        };
        self.levels.delete_level(id.as_str()).await?;
        Ok(ApprovalLevel::preset(preset).into())
    }

    /// Saves what `workspace` changes in a level: rows it adds and states it changes.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for too many rows; [`EngineError::NotFound`] for a workspace or
    /// a level that is none.
    pub async fn save_level_override(
        &self,
        workspace: &WorkspaceSlug,
        mut change: LevelOverride,
    ) -> Result<LevelOverride, EngineError> {
        self.workspace(workspace).await?;
        let id =
            ApprovalMode::new(&change.level).map_err(|e| EngineError::Invalid(e.to_string()))?;
        self.ensure_level(&id).await?;
        if change.added.len() > MAX_RULES || change.states.len() > MAX_RULES {
            return Err(EngineError::Invalid(format!(
                "a workspace changes at most {MAX_RULES} rows of a level"
            )));
        }
        for rule in &mut change.added {
            rule.once_a_turn &= rule.state == State::Ask;
        }
        self.levels.save_override(workspace, &change).await?;
        Ok(change)
    }

    /// Takes `workspace`'s changes of the level `id` away (**Revert**); whether there were any.
    pub async fn delete_level_override(
        &self,
        workspace: &WorkspaceSlug,
        id: &ApprovalMode,
    ) -> Result<bool, EngineError> {
        self.workspace(workspace).await?;
        Ok(self.levels.delete_override(workspace, id.as_str()).await?)
    }

    /// **Try it**: what the level `id` answers the act `act` in `workspace`, and which row
    /// answers.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when `act` is not an act (`program:bash`, a value);
    /// [`EngineError::NotFound`] when `id` is no level.
    pub async fn try_level(
        &self,
        workspace: Option<&WorkspaceSlug>,
        id: &ApprovalMode,
        act: &str,
    ) -> Result<Verdict, EngineError> {
        self.ensure_level(id).await?;
        let act = Act::parse(act).map_err(|e| EngineError::Invalid(e.to_string()))?;
        let sizes = self.risk_sizes().await;
        Ok(self.level_for(workspace, id).await.decide(&act, &sizes))
    }

    // ---- The Risk sizes table (Settings › Agents › Risk sizes) ----

    /// The Risk sizes table the person has: the one they edited, else Papote's. A store that
    /// cannot be read gives Papote's rows.
    pub async fn risk_sizes(&self) -> RiskSizes {
        match self.levels.risk_sizes().await {
            Ok(Some(edited)) => edited,
            _ => RiskSizes::shipped(),
        }
    }

    /// The table as Settings shows it: the person's rows, Papote's rows to compare them with,
    /// and the sizes the added plugins declare for their own tools.
    pub async fn risk_sizes_view(&self) -> RiskSizesView {
        let sizes = self.risk_sizes().await;
        let mut declared = Vec::new();
        for manifest in &self.ports.plugins.found().valid {
            for (tool, size) in &manifest.tool_sizes {
                declared.push(DeclaredSize {
                    plugin: manifest.id.as_str().to_owned(),
                    tool: tool.clone(),
                    size: *size,
                });
            }
        }
        declared.sort_by(|a, b| (&a.plugin, &a.tool).cmp(&(&b.plugin, &b.tool)));
        RiskSizesView {
            rows: sizes.rows().to_vec(),
            shipped: RiskSizes::shipped().rows().to_vec(),
            declared,
        }
    }

    /// Keeps `rows` as the person's Risk sizes table, whole. A row sizes a value or a glob of
    /// a kind that a size can be set for, once: not a `plugin.grant`, which takes the size of
    /// what it wraps. A `tool` row overrides the size the tool's plugin declares (wiki:
    /// Permissions and approval levels › 3, Manifest).
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for such a row, a repeated item or more than [`MAX_SIZE_ROWS`].
    pub async fn save_risk_sizes(&self, rows: Vec<SizeRow>) -> Result<RiskSizesView, EngineError> {
        if rows.len() > MAX_SIZE_ROWS {
            return Err(EngineError::Invalid(format!(
                "the Risk sizes table has at most {MAX_SIZE_ROWS} rows"
            )));
        }
        let mut table = RiskSizes::empty();
        for row in rows {
            if row.item.kind() == Kind::PluginGrant {
                return Err(EngineError::Invalid(format!(
                    "{} has no row of its own: a grant takes the size of what it wraps",
                    row.item
                )));
            }
            if table.rows().iter().any(|r| r.item == row.item) {
                return Err(EngineError::Invalid(format!(
                    "{} is in the table twice",
                    row.item
                )));
            }
            table.set(row.item, row.size);
        }
        self.levels.save_risk_sizes(Some(&table)).await?;
        Ok(self.risk_sizes_view().await)
    }

    /// Takes the whole table back to Papote's rows (**Reset**).
    pub async fn reset_risk_sizes(&self) -> Result<RiskSizesView, EngineError> {
        self.levels.save_risk_sizes(None).await?;
        Ok(self.risk_sizes_view().await)
    }

    /// `Ok` when `mode` names a level the person has: one of Papote's four or one of their own.
    ///
    /// # Errors
    /// [`EngineError::NotFound`] when it names none.
    pub async fn ensure_level(&self, mode: &ApprovalMode) -> Result<(), EngineError> {
        if Preset::from_id(mode.as_str()).is_some() {
            return Ok(());
        }
        let stored = self.levels.levels().await?;
        if stored.iter().any(|l| l.id == mode.as_str()) {
            return Ok(());
        }
        Err(EngineError::not_found(
            NotFoundReason::UnknownLevel,
            format!("approval level {mode}"),
        ))
    }
}

/// The most rows a level, or a workspace's change of one, may have.
pub const MAX_RULES: usize = 200;

/// The most rows the Risk sizes table may have.
pub const MAX_SIZE_ROWS: usize = 500;

/// The Risk sizes table as Settings › Agents › Risk sizes shows it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RiskSizesView {
    /// The person's rows (Papote's, as edited), in order.
    pub rows: Vec<SizeRow>,
    /// Papote's own rows, so the shell shows which were changed and offers **Reset**.
    pub shipped: Vec<SizeRow>,
    /// The sizes the plugins declare for their own tools, read only.
    pub declared: Vec<DeclaredSize>,
}

/// A size a plugin's manifest declares for one of its tools.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeclaredSize {
    /// The plugin's id.
    pub plugin: String,
    /// The bare tool name.
    pub tool: String,
    /// The size its manifest declares.
    pub size: Size,
}

/// A level as Settings and the agent chip show it: the level itself, whether it is one of
/// Papote's four (edited and reset, never deleted), and the locked rows that come before its
/// rules in every level. The shell reads both here rather than keeping its own copy.
#[derive(Debug, Clone, PartialEq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LevelEntry {
    /// The level, as saved (or, in a [`LevelView`], with a workspace's changes).
    #[serde(flatten)]
    pub level: ApprovalLevel,
    /// One of Papote's four levels.
    pub built_in: bool,
    /// The locked rows, in the order a level answers from them (`Matched::Locked` indexes).
    pub locked: Vec<Rule>,
}

impl From<ApprovalLevel> for LevelEntry {
    fn from(level: ApprovalLevel) -> Self {
        LevelEntry {
            built_in: Preset::from_id(&level.id).is_some(),
            locked: locked_rules(),
            level,
        }
    }
}

/// A level as a workspace sees it, with the rules that can never match.
#[derive(Debug, Clone, PartialEq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LevelView {
    /// The level, a workspace's changes applied.
    pub level: LevelEntry,
    /// Rules a rule above covers, for the editor's "Never used" warning.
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
