//! The approval levels a person has (wiki: Permissions and approval levels › 4): the four
//! built-in ones, which they may edit, and their own; kept in the app's settings, the same in
//! every workspace, with each workspace's overrides.
//!
//! [`LevelStore`] keeps only what differs from Papote's: a built-in level the person edited, a
//! custom level, a workspace's override. [`resolve`] turns a conversation's level id into the
//! list of rules the engine reads, so a level deleted since reads as the default.

use crate::choice::ApprovalMode;
use crate::ids::WorkspaceSlug;
use crate::permission_items::{ApprovalLevel, LevelOverride, Preset, RiskSizes};
use crate::store::StoreError;
use async_trait::async_trait;

/// Where the person's levels and a workspace's overrides are kept.
#[async_trait]
pub trait LevelStore: Send + Sync {
    /// The levels the person edited or made: a built-in one edited keeps its id.
    async fn levels(&self) -> Result<Vec<ApprovalLevel>, StoreError>;
    /// Saves `level`, replacing the one with its id.
    async fn save_level(&self, level: &ApprovalLevel) -> Result<(), StoreError>;
    /// Removes the level with `id` (a built-in one goes back to Papote's); whether there was one.
    /// The workspaces' overrides of it stay: **Reset to Papote's** resets the global level only
    /// (wiki: Permissions and approval levels › Global, with workspace overrides). Deleting a
    /// custom level drops them with [`LevelStore::delete_overrides_of`].
    async fn delete_level(&self, id: &str) -> Result<bool, StoreError>;
    /// Removes every workspace's change of the level `level`, for a custom level deleted: its
    /// overrides would otherwise come back with a new level of the same id.
    async fn delete_overrides_of(&self, level: &str) -> Result<(), StoreError>;
    /// What `workspace` changes in each level.
    async fn overrides(&self, workspace: &WorkspaceSlug) -> Result<Vec<LevelOverride>, StoreError>;
    /// Saves `change` for `workspace`, replacing its change of that level.
    async fn save_override(
        &self,
        workspace: &WorkspaceSlug,
        change: &LevelOverride,
    ) -> Result<(), StoreError>;
    /// Removes `workspace`'s change of the level `level`; whether there was one.
    async fn delete_override(
        &self,
        workspace: &WorkspaceSlug,
        level: &str,
    ) -> Result<bool, StoreError>;
    /// The Risk sizes table the person edited, whole; `None` when they never did: Papote's own
    /// rows ([`RiskSizes::shipped`]).
    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError>;
    /// Keeps `sizes` as the person's table, or forgets it (`None`: Papote's rows again).
    async fn save_risk_sizes(&self, sizes: Option<&RiskSizes>) -> Result<(), StoreError>;
}

/// No level of the person's own: only Papote's four. For an engine without a store of levels.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoLevels;

#[async_trait]
impl LevelStore for NoLevels {
    async fn levels(&self) -> Result<Vec<ApprovalLevel>, StoreError> {
        Ok(Vec::new())
    }

    async fn save_level(&self, _level: &ApprovalLevel) -> Result<(), StoreError> {
        Err(StoreError::Backend("this Papote keeps no levels".into()))
    }

    async fn delete_level(&self, _id: &str) -> Result<bool, StoreError> {
        Ok(false)
    }

    async fn overrides(&self, _: &WorkspaceSlug) -> Result<Vec<LevelOverride>, StoreError> {
        Ok(Vec::new())
    }

    async fn save_override(&self, _: &WorkspaceSlug, _: &LevelOverride) -> Result<(), StoreError> {
        Err(StoreError::Backend("this Papote keeps no levels".into()))
    }

    async fn delete_override(&self, _: &WorkspaceSlug, _: &str) -> Result<bool, StoreError> {
        Ok(false)
    }

    async fn delete_overrides_of(&self, _level: &str) -> Result<(), StoreError> {
        Ok(())
    }

    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError> {
        Ok(None)
    }

    async fn save_risk_sizes(&self, _sizes: Option<&RiskSizes>) -> Result<(), StoreError> {
        Err(StoreError::Backend("this Papote keeps no levels".into()))
    }
}

/// Levels kept in memory, for tests and for other crates' tests (feature `fakes`).
#[cfg(any(test, feature = "fakes"))]
#[derive(Debug, Default)]
pub struct MemoryLevels {
    levels: std::sync::Mutex<Vec<ApprovalLevel>>,
    overrides: std::sync::Mutex<Vec<(WorkspaceSlug, LevelOverride)>>,
    sizes: std::sync::Mutex<Option<RiskSizes>>,
}

#[cfg(any(test, feature = "fakes"))]
fn held<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(any(test, feature = "fakes"))]
#[async_trait]
impl LevelStore for MemoryLevels {
    async fn levels(&self) -> Result<Vec<ApprovalLevel>, StoreError> {
        Ok(held(&self.levels).clone())
    }

    async fn save_level(&self, level: &ApprovalLevel) -> Result<(), StoreError> {
        let mut levels = held(&self.levels);
        match levels.iter_mut().find(|l| l.id == level.id) {
            Some(at) => *at = level.clone(),
            None => levels.push(level.clone()),
        }
        Ok(())
    }

    async fn delete_level(&self, id: &str) -> Result<bool, StoreError> {
        let mut levels = held(&self.levels);
        let before = levels.len();
        levels.retain(|l| l.id != id);
        Ok(levels.len() != before)
    }

    async fn delete_overrides_of(&self, level: &str) -> Result<(), StoreError> {
        held(&self.overrides).retain(|(_, o)| o.level != level);
        Ok(())
    }

    async fn overrides(&self, workspace: &WorkspaceSlug) -> Result<Vec<LevelOverride>, StoreError> {
        Ok(held(&self.overrides)
            .iter()
            .filter(|(w, _)| w == workspace)
            .map(|(_, o)| o.clone())
            .collect())
    }

    async fn save_override(
        &self,
        workspace: &WorkspaceSlug,
        change: &LevelOverride,
    ) -> Result<(), StoreError> {
        let mut all = held(&self.overrides);
        match all
            .iter_mut()
            .find(|(w, o)| w == workspace && o.level == change.level)
        {
            Some(at) => at.1 = change.clone(),
            None => all.push((workspace.clone(), change.clone())),
        }
        Ok(())
    }

    async fn delete_override(
        &self,
        workspace: &WorkspaceSlug,
        level: &str,
    ) -> Result<bool, StoreError> {
        let mut all = held(&self.overrides);
        let before = all.len();
        all.retain(|(w, o)| !(w == workspace && o.level == level));
        Ok(all.len() != before)
    }

    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError> {
        Ok(held(&self.sizes).clone())
    }

    async fn save_risk_sizes(&self, sizes: Option<&RiskSizes>) -> Result<(), StoreError> {
        *held(&self.sizes) = sizes.cloned();
        Ok(())
    }
}

/// The level `id` names, as stored (`levels`) or Papote's, with `change` (a workspace's, when it
/// has one for it) applied. An id nothing has any more is the default level, Only most
/// important.
pub fn resolve(
    id: &ApprovalMode,
    levels: &[ApprovalLevel],
    change: Option<&LevelOverride>,
) -> ApprovalLevel {
    let base = levels
        .iter()
        .find(|l| l.id == id.as_str())
        .cloned()
        .or_else(|| Preset::from_id(id.as_str()).map(ApprovalLevel::preset))
        .unwrap_or_else(|| ApprovalLevel::preset(Preset::default()));
    match change.filter(|c| c.level == base.id) {
        Some(change) => base.with_overrides(change),
        None => base,
    }
}

/// Every level the person has, Papote's four first in their order (as edited, when they were),
/// then their own in the order stored.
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
    use crate::permission_items::{
        Act, Item, RiskSizes, Rule, SizeCondition, State, StateOverride,
    };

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

    fn state(level: &ApprovalLevel, act: &str) -> State {
        level
            .decide(&Act::parse(act).unwrap(), &RiskSizes::shipped())
            .state
    }

    #[test]
    fn a_built_in_id_is_papotes_level_until_edited_and_an_unknown_id_is_the_default() {
        let level = resolve(&mode("never"), &[], None);
        assert_eq!(level, ApprovalLevel::preset(Preset::NeverAsk));
        let gone = resolve(&mode("mine"), &[], None);
        assert_eq!(gone, ApprovalLevel::preset(Preset::OnlyMostImportant));
        let mut edited = ApprovalLevel::preset(Preset::NeverAsk);
        edited.everything_else = State::Ask;
        let level = resolve(&mode("never"), std::slice::from_ref(&edited), None);
        assert_eq!(level.everything_else, State::Ask);
        let mine = custom("mine");
        assert_eq!(
            resolve(&mode("mine"), std::slice::from_ref(&mine), None),
            mine
        );
    }

    #[test]
    fn a_workspace_adds_rows_first_and_changes_states_of_inherited_ones() {
        let mine = custom("mine");
        let change = LevelOverride {
            level: "mine".into(),
            added: vec![Rule {
                item: Item::parse("program:docker").unwrap(),
                size: SizeCondition::Any,
                state: State::Ask,
                once_a_turn: false,
            }],
            states: vec![StateOverride {
                item: Item::parse("program:cargo").unwrap(),
                size: SizeCondition::Any,
                state: State::Deny,
            }],
            everything_else: Some(State::Allow),
        };
        let level = resolve(&mode("mine"), std::slice::from_ref(&mine), Some(&change));
        assert_eq!(state(&level, "program:docker"), State::Ask);
        assert_eq!(state(&level, "program:cargo"), State::Deny);
        assert_eq!(state(&level, "program:git"), State::Allow);
        // The global level is unchanged, and another level's change is not applied.
        assert_eq!(state(&mine, "program:cargo"), State::Allow);
        let other = LevelOverride {
            level: "other".into(),
            ..change
        };
        assert_eq!(
            resolve(&mode("mine"), std::slice::from_ref(&mine), Some(&other)),
            mine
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
    fn deleting_a_level_keeps_the_overrides_until_they_are_dropped_by_name() {
        use crate::fakes::block_on;
        let store = MemoryLevels::default();
        let ws = WorkspaceSlug::parse("one").unwrap();
        let change = LevelOverride {
            level: "never".into(),
            everything_else: Some(State::Ask),
            ..Default::default()
        };
        block_on(store.save_override(&ws, &change)).unwrap();
        block_on(store.save_level(&ApprovalLevel::preset(Preset::NeverAsk))).unwrap();
        assert!(block_on(store.delete_level("never")).unwrap());
        assert_eq!(block_on(store.overrides(&ws)).unwrap(), [change]);
        block_on(store.delete_overrides_of("never")).unwrap();
        assert!(block_on(store.overrides(&ws)).unwrap().is_empty());
    }
}
