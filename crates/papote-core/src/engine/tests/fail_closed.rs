//! A levels store that cannot be read fails closed: the gates run on Ask every with the Always
//! deny list that could be read, and a turn does not run on a Risk sizes table it could not read.

use super::world;
use crate::approval_levels::{LevelScope, LevelStore, MemoryLevels};
use crate::choice::ApprovalMode;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::permission_items::{ApprovalLevel, Item, RiskSizes};
use crate::store::StoreError;
use async_trait::async_trait;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Levels in memory whose parts cannot be read while their flag is set.
#[derive(Default)]
struct Flaky {
    inner: MemoryLevels,
    levels_broken: AtomicBool,
    deny_broken: AtomicBool,
    sizes_broken: AtomicBool,
}

fn broken(what: &str) -> StoreError {
    StoreError::Backend(format!("{what} cannot be read"))
}

#[async_trait]
impl LevelStore for Flaky {
    async fn levels(&self, scope: &LevelScope) -> Result<Vec<ApprovalLevel>, StoreError> {
        if self.levels_broken.load(Ordering::SeqCst) {
            return Err(broken("the levels"));
        }
        self.inner.levels(scope).await
    }
    async fn save_level(&self, s: &LevelScope, level: &ApprovalLevel) -> Result<(), StoreError> {
        self.inner.save_level(s, level).await
    }
    async fn delete_level(&self, scope: &LevelScope, id: &str) -> Result<bool, StoreError> {
        self.inner.delete_level(scope, id).await
    }
    async fn always_deny(&self, scope: &LevelScope) -> Result<Vec<Item>, StoreError> {
        if self.deny_broken.load(Ordering::SeqCst) {
            return Err(broken("the Always deny list"));
        }
        self.inner.always_deny(scope).await
    }
    async fn save_always_deny(&self, scope: &LevelScope, items: &[Item]) -> Result<(), StoreError> {
        self.inner.save_always_deny(scope, items).await
    }
    async fn seed_workspace(&self, ws: &WorkspaceSlug) -> Result<(), StoreError> {
        self.inner.seed_workspace(ws).await
    }
    async fn delete_workspace(&self, ws: &WorkspaceSlug) -> Result<(), StoreError> {
        self.inner.delete_workspace(ws).await
    }
    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError> {
        if self.sizes_broken.load(Ordering::SeqCst) {
            return Err(broken("the sizes"));
        }
        self.inner.risk_sizes().await
    }
    async fn save_risk_sizes(&self, sizes: Option<&RiskSizes>) -> Result<(), StoreError> {
        self.inner.save_risk_sizes(sizes).await
    }
}

#[test]
fn unreadable_levels_run_on_ask_every_with_the_deny_list_that_was_read() {
    let store = Arc::new(Flaky::default());
    let deny = Item::parse("program:bash").unwrap();
    block_on(store.save_always_deny(&LevelScope::Template, std::slice::from_ref(&deny))).unwrap();
    let mut w = world();
    w.engine = w.restarted().with_levels(store.clone());

    // Readable: the level asked for.
    let here = block_on(w.engine.level_for(None, &ApprovalMode::Never));
    assert_eq!(here.level.id, "never");

    store.levels_broken.store(true, Ordering::SeqCst);
    let here = block_on(w.engine.level_for(None, &ApprovalMode::Never));
    assert_eq!(here.level.id, "ask-every");
    assert_eq!(here.always_deny, vec![deny]);
}

#[test]
fn an_unreadable_always_deny_list_runs_on_ask_every_too() {
    let store = Arc::new(Flaky::default());
    let mut w = world();
    w.engine = w.restarted().with_levels(store.clone());
    let here = block_on(w.engine.level_for(None, &ApprovalMode::Never));
    assert_eq!(here.level.id, "never");

    store.deny_broken.store(true, Ordering::SeqCst);
    let here = block_on(w.engine.level_for(None, &ApprovalMode::Never));
    assert_eq!(here.level.id, "ask-every");
    assert!(here.always_deny.is_empty());
}

#[test]
fn an_unreadable_risk_sizes_table_is_an_error_to_the_gates_and_shipped_to_a_screen() {
    let store = Arc::new(Flaky::default());
    let mut w = world();
    w.engine = w.restarted().with_levels(store.clone());
    assert!(block_on(w.engine.risk_sizes_checked()).is_ok());

    store.sizes_broken.store(true, Ordering::SeqCst);
    assert!(block_on(w.engine.risk_sizes_checked()).is_err());
    assert_eq!(block_on(w.engine.risk_sizes()), RiskSizes::shipped());
}
