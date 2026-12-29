//! Levels a deleted workspace left behind (their removal failed) are not inherited by a new
//! workspace of the same slug.

use super::world;
use crate::approval_levels::{LevelScope, LevelStore, MemoryLevels};
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::permission_items::Item;
use std::sync::Arc;

#[test]
fn a_new_workspace_clears_the_levels_left_under_its_slug() {
    let mut w = world();
    let levels = Arc::new(MemoryLevels::default());
    w.engine = w.restarted().with_levels(levels.clone());
    let slug = WorkspaceSlug::parse("leftover").unwrap();
    let scope = LevelScope::Workspace(slug.clone());
    let denied = [Item::parse("program:bash").unwrap()];
    block_on(levels.save_always_deny(&scope, &denied)).unwrap();

    let ws = block_on(w.engine.create_workspace("Leftover", None)).unwrap();

    assert_eq!(ws.slug, slug);
    assert!(
        block_on(levels.always_deny(&scope)).unwrap().is_empty(),
        "the left Always deny list was inherited"
    );
}
