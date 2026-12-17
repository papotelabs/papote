//! The approval levels (wiki: Permissions and approval levels › 4; spec: Approval levels per
//! workspace). Each workspace owns its whole set of levels, Papote's four (as edited there) and
//! the person's own, and its **Always deny** list. The **template** is what a new workspace is
//! given, a copy, never a link: editing it later changes no workspace. A conversation outside
//! any workspace reads the template.
//!
//! [`LevelStore`] keeps both scopes ([`LevelScope`]). The template keeps only what differs from
//! Papote's (an edited built-in level, a custom one); a workspace is given every level whole
//! when it is made ([`LevelStore::seed_workspace`]). [`resolve`] turns a conversation's level id
//! into the list of rules the engine reads, so a level deleted since reads as the default.

use crate::choice::ApprovalMode;
use crate::ids::WorkspaceSlug;
use crate::permission_items::{ApprovalLevel, Item, Preset, RiskSizes};
use crate::store::StoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Which set of levels and Always deny list: the template new workspaces are given, or one
/// workspace's own. On the wire `"template"` or `{ "workspace": "<slug>" }`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LevelScope {
    /// The template: copied into each workspace made from now on; read by a conversation
    /// outside any workspace.
    Template,
    /// One workspace's own levels and Always deny list.
    Workspace(WorkspaceSlug),
}

impl LevelScope {
    /// The scope a conversation in `workspace` reads: its workspace's, else the template.
    pub fn of(workspace: Option<&WorkspaceSlug>) -> Self {
        match workspace {
            Some(ws) => Self::Workspace(ws.clone()),
            None => Self::Template,
        }
    }

    /// The workspace, for a workspace's scope.
    pub fn workspace(&self) -> Option<&WorkspaceSlug> {
        match self {
            Self::Template => None,
            Self::Workspace(ws) => Some(ws),
        }
    }
}

impl std::fmt::Display for LevelScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Template => f.write_str("the template for new workspaces"),
            Self::Workspace(ws) => write!(f, "workspace {ws}"),
        }
    }
}

/// Where the levels, the Always deny lists and the Risk sizes table are kept.
#[async_trait]
pub trait LevelStore: Send + Sync {
    /// The levels kept in `scope`, in the order made: in the template only the built-in levels
    /// edited and the person's own; in a workspace every level it was given or made.
    async fn levels(&self, scope: &LevelScope) -> Result<Vec<ApprovalLevel>, StoreError>;
    /// Saves `level` in `scope`, replacing the one with its id in place.
    async fn save_level(&self, scope: &LevelScope, level: &ApprovalLevel)
    -> Result<(), StoreError>;
    /// Removes the level `id` from `scope`; whether there was one. In the template a built-in
    /// level goes back to Papote's rows this way.
    async fn delete_level(&self, scope: &LevelScope, id: &str) -> Result<bool, StoreError>;
    /// The Always deny list of `scope`, in order.
    async fn always_deny(&self, scope: &LevelScope) -> Result<Vec<Item>, StoreError>;
    /// Keeps `items` as the Always deny list of `scope`, whole.
    async fn save_always_deny(&self, scope: &LevelScope, items: &[Item]) -> Result<(), StoreError>;
    /// Copies the template into `workspace` when it has no level yet: every level whole (a
    /// built-in one the template does not edit is written with Papote's rows) and the Always
    /// deny list. A workspace that has levels keeps them: calling it twice copies once.
    async fn seed_workspace(&self, workspace: &WorkspaceSlug) -> Result<(), StoreError>;
    /// Removes `workspace`'s levels and Always deny list, with the workspace.
    async fn delete_workspace(&self, workspace: &WorkspaceSlug) -> Result<(), StoreError>;
    /// The Risk sizes table the person edited, whole; `None` when they never did: Papote's own
    /// rows ([`RiskSizes::shipped`]). The same in every workspace.
    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError>;
    /// Keeps `sizes` as the person's table, or forgets it (`None`: Papote's rows again).
    async fn save_risk_sizes(&self, sizes: Option<&RiskSizes>) -> Result<(), StoreError>;
}

/// No level of the person's own: only Papote's four, nothing denied. For an engine without a
/// store of levels.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoLevels;

/// Why [`NoLevels`] refuses a change.
fn keeps_none() -> StoreError {
    StoreError::Backend("this Papote keeps no levels".into())
}

#[async_trait]
impl LevelStore for NoLevels {
    async fn levels(&self, _: &LevelScope) -> Result<Vec<ApprovalLevel>, StoreError> {
        Ok(Vec::new())
    }

    async fn save_level(&self, _: &LevelScope, _: &ApprovalLevel) -> Result<(), StoreError> {
        Err(keeps_none())
    }

    async fn delete_level(&self, _: &LevelScope, _: &str) -> Result<bool, StoreError> {
        Ok(false)
    }

    async fn always_deny(&self, _: &LevelScope) -> Result<Vec<Item>, StoreError> {
        Ok(Vec::new())
    }

    async fn save_always_deny(&self, _: &LevelScope, _: &[Item]) -> Result<(), StoreError> {
        Err(keeps_none())
    }

    async fn seed_workspace(&self, _: &WorkspaceSlug) -> Result<(), StoreError> {
        Ok(())
    }

    async fn delete_workspace(&self, _: &WorkspaceSlug) -> Result<(), StoreError> {
        Ok(())
    }

    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError> {
        Ok(None)
    }

    async fn save_risk_sizes(&self, _sizes: Option<&RiskSizes>) -> Result<(), StoreError> {
        Err(keeps_none())
    }
}

/// Levels kept in memory, for tests and for other crates' tests (feature `fakes`).
#[cfg(any(test, feature = "fakes"))]
#[derive(Debug, Default)]
pub struct MemoryLevels {
    levels: std::sync::Mutex<Vec<(LevelScope, Vec<ApprovalLevel>)>>,
    denied: std::sync::Mutex<Vec<(LevelScope, Vec<Item>)>>,
    sizes: std::sync::Mutex<Option<RiskSizes>>,
}

#[cfg(any(test, feature = "fakes"))]
fn held<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The entry of `scope` in `all`, made empty when it has none.
#[cfg(any(test, feature = "fakes"))]
fn entry<'a, T>(all: &'a mut Vec<(LevelScope, Vec<T>)>, scope: &LevelScope) -> &'a mut Vec<T> {
    let at = match all.iter().position(|(s, _)| s == scope) {
        Some(at) => at,
        None => {
            all.push((scope.clone(), Vec::new()));
            all.len() - 1
        }
    };
    &mut all[at].1
}

#[cfg(any(test, feature = "fakes"))]
#[async_trait]
impl LevelStore for MemoryLevels {
    async fn levels(&self, scope: &LevelScope) -> Result<Vec<ApprovalLevel>, StoreError> {
        Ok(entry(&mut held(&self.levels), scope).clone())
    }

    async fn save_level(
        &self,
        scope: &LevelScope,
        level: &ApprovalLevel,
    ) -> Result<(), StoreError> {
        let mut all = held(&self.levels);
        let levels = entry(&mut all, scope);
        match levels.iter_mut().find(|l| l.id == level.id) {
            Some(at) => *at = level.clone(),
            None => levels.push(level.clone()),
        }
        Ok(())
    }

    async fn delete_level(&self, scope: &LevelScope, id: &str) -> Result<bool, StoreError> {
        let mut all = held(&self.levels);
        let levels = entry(&mut all, scope);
        let before = levels.len();
        levels.retain(|l| l.id != id);
        Ok(levels.len() != before)
    }

    async fn always_deny(&self, scope: &LevelScope) -> Result<Vec<Item>, StoreError> {
        Ok(entry(&mut held(&self.denied), scope).clone())
    }

    async fn save_always_deny(&self, scope: &LevelScope, items: &[Item]) -> Result<(), StoreError> {
        *entry(&mut held(&self.denied), scope) = items.to_vec();
        Ok(())
    }

    async fn seed_workspace(&self, workspace: &WorkspaceSlug) -> Result<(), StoreError> {
        let scope = LevelScope::Workspace(workspace.clone());
        {
            let mut kept = held(&self.levels);
            if !entry(&mut kept, &scope).is_empty() {
                return Ok(());
            }
            let template = entry(&mut kept, &LevelScope::Template).clone();
            *entry(&mut kept, &scope) = all(&template);
        }
        let mut denied = held(&self.denied);
        let template = entry(&mut denied, &LevelScope::Template).clone();
        *entry(&mut denied, &scope) = template;
        Ok(())
    }

    async fn delete_workspace(&self, workspace: &WorkspaceSlug) -> Result<(), StoreError> {
        let scope = LevelScope::Workspace(workspace.clone());
        held(&self.levels).retain(|(s, _)| *s != scope);
        held(&self.denied).retain(|(s, _)| *s != scope);
        Ok(())
    }

    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError> {
        Ok(held(&self.sizes).clone())
    }

    async fn save_risk_sizes(&self, sizes: Option<&RiskSizes>) -> Result<(), StoreError> {
        *held(&self.sizes) = sizes.cloned();
        Ok(())
    }
}

/// The level `id` names among `levels` (a scope's, as stored), else Papote's level of that id.
/// An id nothing has any more is the default level, Only most important, as `levels` has it.
pub fn resolve(id: &ApprovalMode, levels: &[ApprovalLevel]) -> ApprovalLevel {
    let found = |id: &str| levels.iter().find(|l| l.id == id).cloned();
    found(id.as_str())
        .or_else(|| Preset::from_id(id.as_str()).map(ApprovalLevel::preset))
        .or_else(|| found(Preset::default().id()))
        .unwrap_or_else(|| ApprovalLevel::preset(Preset::default()))
}

/// Every level of a scope, Papote's four first in their order (as edited, when they were),
/// then the person's own in the order stored. Also what a workspace is given from the
/// template: an unedited built-in level comes with Papote's rows.
pub fn all(stored: &[ApprovalLevel]) -> Vec<ApprovalLevel> {
    let mut out: Vec<ApprovalLevel> = Preset::ALL
        .iter()
        .map(|p| {
            stored
                .iter()
                .find(|l| l.id == p.id())
                .cloned()
                .unwrap_or_else(|| ApprovalLevel::preset(*p))
        })
        .collect();
    out.extend(
        stored
            .iter()
            .filter(|l| Preset::from_id(&l.id).is_none())
            .cloned(),
    );
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::fakes::block_on;
    use crate::permission_items::{Item, Rule, SizeCondition, State};

    fn mode(id: &str) -> ApprovalMode {
        ApprovalMode::new(id).unwrap()
    }

    fn custom(id: &str) -> ApprovalLevel {
        ApprovalLevel {
            id: id.into(),
            name: "Mine".into(),
            description: String::new(),
            rules: vec![Rule {
                item: Item::parse("program:cargo").unwrap(),
                size: SizeCondition::Any,
                state: State::Allow,
                once_a_turn: false,
            }],
            everything_else: State::Deny,
        }
    }

    #[test]
    fn a_built_in_id_is_papotes_level_until_edited_and_an_unknown_id_is_the_default() {
        let level = resolve(&mode("never"), &[]);
        assert_eq!(level, ApprovalLevel::preset(Preset::NeverAsk));
        let gone = resolve(&mode("mine"), &[]);
        assert_eq!(gone, ApprovalLevel::preset(Preset::OnlyMostImportant));
        let mut edited = ApprovalLevel::preset(Preset::NeverAsk);
        edited.everything_else = State::Ask;
        let level = resolve(&mode("never"), std::slice::from_ref(&edited));
        assert_eq!(level.everything_else, State::Ask);
        let mine = custom("mine");
        assert_eq!(resolve(&mode("mine"), std::slice::from_ref(&mine)), mine);
        // A gone level reads as the default level as the scope has it.
        let mut default = ApprovalLevel::preset(Preset::OnlyMostImportant);
        default.everything_else = State::Deny;
        assert_eq!(
            resolve(&mode("gone"), std::slice::from_ref(&default)),
            default
        );
    }

    #[test]
    fn all_lists_the_four_then_the_persons_own() {
        let mine = custom("mine");
        let mut edited = ApprovalLevel::preset(Preset::AskEvery);
        edited.name = "Edited".into();
        let listed = all(&[mine.clone(), edited.clone()]);
        let ids: Vec<&str> = listed.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(
            ids,
            ["ask-every", "ask-large", "important-only", "never", "mine"]
        );
        assert_eq!(listed[0], edited);
    }

    #[test]
    fn a_level_id_is_checked() {
        assert!(ApprovalMode::new("my_level-2").is_ok());
        for bad in ["", "Upper", "a b", "x/y", &"a".repeat(65)] {
            assert!(ApprovalMode::new(bad).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<ApprovalMode>("\"never\"").is_ok());
        assert!(serde_json::from_str::<ApprovalMode>("\"Never!\"").is_err());
        assert_eq!(
            serde_json::to_string(&ApprovalMode::ImportantOnly).unwrap(),
            "\"important-only\""
        );
    }

    #[test]
    fn what_asks_nothing_is_told_from_the_presets() {
        let sizes = RiskSizes::shipped();
        let quiet = |p| ApprovalLevel::preset(p).asks_nothing(&sizes);
        assert!(quiet(Preset::NeverAsk));
        assert!(!quiet(Preset::OnlyMostImportant));
        assert!(!quiet(Preset::AskForShells));
        assert!(!quiet(Preset::AskEvery));
    }

    #[test]
    fn a_scope_reads_as_a_tag_or_a_workspace_object() {
        let ws = LevelScope::Workspace(WorkspaceSlug::parse("dev").unwrap());
        assert_eq!(
            serde_json::to_value(&ws).unwrap(),
            serde_json::json!({ "workspace": "dev" })
        );
        assert_eq!(
            serde_json::from_str::<LevelScope>("\"template\"").unwrap(),
            LevelScope::Template
        );
        assert!(serde_json::from_str::<LevelScope>("{\"workspace\":\"Not A Slug\"}").is_err());
    }

    #[test]
    fn a_workspace_is_given_the_template_once_and_owns_it_after() {
        let store = MemoryLevels::default();
        let ws = WorkspaceSlug::parse("one").unwrap();
        let scope = LevelScope::Workspace(ws.clone());
        let mut edited = ApprovalLevel::preset(Preset::NeverAsk);
        edited.everything_else = State::Ask;
        block_on(store.save_level(&LevelScope::Template, &edited)).unwrap();
        block_on(store.save_level(&LevelScope::Template, &custom("mine"))).unwrap();
        let denied = [Item::parse("program:docker").unwrap()];
        block_on(store.save_always_deny(&LevelScope::Template, &denied)).unwrap();
        block_on(store.seed_workspace(&ws)).unwrap();
        let given = block_on(store.levels(&scope)).unwrap();
        assert_eq!(given.len(), 5, "the four, then the person's own");
        assert_eq!(given[3], edited);
        assert_eq!(given[0], ApprovalLevel::preset(Preset::AskEvery));
        assert_eq!(block_on(store.always_deny(&scope)).unwrap(), denied);
        // The template edited later changes no workspace; a second seed copies nothing.
        block_on(store.delete_level(&LevelScope::Template, "mine")).unwrap();
        block_on(store.seed_workspace(&ws)).unwrap();
        assert_eq!(block_on(store.levels(&scope)).unwrap(), given);
        block_on(store.delete_workspace(&ws)).unwrap();
        assert!(block_on(store.levels(&scope)).unwrap().is_empty());
        assert!(block_on(store.always_deny(&scope)).unwrap().is_empty());
    }
}
