//! `papote.set_security_settings` against the other writers of the security settings: a
//! confirmed change waits while another holds them and then keeps what was saved meanwhile; a
//! Risk sizes table that cannot be read stops the change rather than reading as Papote's; and
//! a table saved before the settings tools shipped still sizes them large.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::approval_levels::{LevelScope, LevelStore, MemoryLevels};
use crate::card::CardAnswer;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::permission_items::{ApprovalLevel, Item, RiskSizes, Size, SizeRow, State};
use crate::store::StoreError;
use async_trait::async_trait;
use futures_util::FutureExt;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const SET: &str = "papote__set_security_settings";

/// Levels in memory whose Risk sizes table cannot be read while `broken` is set.
#[derive(Default)]
struct Unreadable {
    inner: MemoryLevels,
    broken: AtomicBool,
}

#[async_trait]
impl LevelStore for Unreadable {
    async fn levels(&self, scope: &LevelScope) -> Result<Vec<ApprovalLevel>, StoreError> {
        self.inner.levels(scope).await
    }
    async fn save_level(
        &self,
        scope: &LevelScope,
        level: &ApprovalLevel,
    ) -> Result<(), StoreError> {
        self.inner.save_level(scope, level).await
    }
    async fn delete_level(&self, scope: &LevelScope, id: &str) -> Result<bool, StoreError> {
        self.inner.delete_level(scope, id).await
    }
    async fn always_deny(&self, scope: &LevelScope) -> Result<Vec<Item>, StoreError> {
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
        if self.broken.load(Ordering::SeqCst) {
            return Err(StoreError::Backend(
                "the settings file cannot be read".into(),
            ));
        }
        self.inner.risk_sizes().await
    }
    async fn save_risk_sizes(&self, sizes: Option<&RiskSizes>) -> Result<(), StoreError> {
        self.inner.save_risk_sizes(sizes).await
    }
}

/// A world on Only most important whose levels are `levels`: a level that lets every everyday
/// act through, and still asks about the security settings.
fn on_important(levels: Arc<dyn LevelStore>) -> World {
    let mut w = world();
    w.engine = w.restarted().with_levels(levels);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::ImportantOnly),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

/// Papote's table with `program:git` made large: a row of the person's own.
fn with_git_large() -> RiskSizes {
    let mut table = RiskSizes::shipped();
    table.set(item("program:git"), Size::Large);
    table
}

/// Asks for `program:bash` small, and waits on the card.
fn ask_bash_small(w: &World) {
    let input = json!({ "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" } ] } });
    w.provider.push_tool_call("t1", SET, input);
    w.provider.push_text("Done.");
    let run = w.send("Make bash small.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
}

fn confirm(w: &World) -> crate::ids::RunId {
    let answer = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let card = w.pending_card();
    block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap()
}

#[test]
fn a_table_that_cannot_be_read_stops_the_change_and_keeps_the_persons_rows() {
    let levels = Arc::new(Unreadable::default());
    block_on(levels.inner.save_risk_sizes(Some(&with_git_large()))).unwrap();
    let w = on_important(levels.clone());
    ask_bash_small(&w);

    // The read fails while the card waits: Papote's rows must not stand in for the person's.
    levels.broken.store(true, Ordering::SeqCst);
    let run = confirm(&w);
    // The turn does not run on a table it could not read: the drive fails before the call.
    let err = block_on(w.engine.drive(&run)).unwrap_err();
    assert!(err.to_string().contains("cannot be read"), "{err}");

    levels.broken.store(false, Ordering::SeqCst);
    let saved = block_on(levels.risk_sizes()).unwrap().unwrap();
    assert_eq!(saved, with_git_large(), "nothing written");
}

#[test]
fn a_change_saved_while_the_confirmed_call_waits_is_kept_beside_its_own() {
    let levels = Arc::new(MemoryLevels::default());
    let w = on_important(levels.clone());
    ask_bash_small(&w);
    let run = confirm(&w);

    // Another writer holds the security settings: the call waits for it before it reads.
    let held = block_on(w.engine.edit_security());
    let mut drive = Box::pin(w.engine.drive(&run));
    assert!(drive.as_mut().now_or_never().is_none(), "the call waits");
    // So does Settings.
    let rows = vec![SizeRow {
        item: item("program:cargo"),
        size: Size::Large,
    }];
    let mut settings = Box::pin(w.engine.save_risk_sizes(rows));
    assert!(settings.as_mut().now_or_never().is_none(), "Settings waits");
    drop(settings);
    // What the holder saves.
    block_on(levels.save_risk_sizes(Some(&with_git_large()))).unwrap();
    drop(held);
    block_on(drive).unwrap();

    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    let saved = block_on(levels.risk_sizes()).unwrap().unwrap();
    assert_eq!(saved.size_of(&item("program:bash")), Size::Small);
    assert_eq!(
        saved.size_of(&item("program:git")),
        Size::Large,
        "the other change is kept"
    );
}

#[test]
fn a_table_saved_before_the_settings_tools_still_sizes_them_large() {
    // Papote's table without the rows of the tools that came later, as an older one was saved.
    let setters = [
        "set_agent_defaults",
        "set_global_settings",
        "set_security_settings",
    ];
    let mut old = RiskSizes::shipped();
    for tool in setters {
        assert!(old.remove(&item(&format!("tool:papote.{tool}"))));
    }
    let levels = Arc::new(MemoryLevels::default());
    block_on(levels.save_risk_sizes(Some(&old))).unwrap();
    let w = on_important(levels.clone());
    let judged = |act: &str| {
        let verdict = block_on(
            w.engine
                .try_level(&w.scope(), &ApprovalMode::ImportantOnly, act),
        );
        verdict.unwrap().state
    };
    for tool in setters {
        // Large, so adding one asks at every level that asks at all (the locked
        // `tool.add:*` · large).
        let size = block_on(w.engine.risk_sizes()).size_of(&item(&format!("tool:papote.{tool}")));
        assert_eq!(size, Size::Large, "{tool}");
        assert_eq!(
            judged(&format!("tool.add:papote.{tool}")),
            State::Ask,
            "{tool}"
        );
    }
    assert_eq!(
        block_on(w.engine.risk_sizes()).size_of(&item("tool:papote.*")),
        Size::Large
    );

    // A row the person sets still wins.
    let mut small = old.clone();
    small.set(item("tool:papote.set_global_settings"), Size::Small);
    block_on(levels.save_risk_sizes(Some(&small))).unwrap();
    assert_eq!(judged("tool.add:papote.set_global_settings"), State::Allow);
}
