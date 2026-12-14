//! The person's approval levels over SQLite (migration 22): [`LevelStore`] on `approval_levels`
//! (the levels they edited or made, the `ApprovalLevel` JSON as `body`, in the order made) and
//! `level_overrides` (what a workspace changes in a level, the `LevelOverride` JSON).

use super::{SqliteStore, backend, decode, encode};
use async_trait::async_trait;
use papote_core::approval_levels::LevelStore;
use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::{ApprovalLevel, LevelOverride, RiskSizes};
use papote_core::store::StoreError;
use rusqlite::{OptionalExtension, params};

#[async_trait]
impl LevelStore for SqliteStore {
    async fn levels(&self) -> Result<Vec<ApprovalLevel>, StoreError> {
        let rows: Vec<String> = self
            .run(|conn| {
                let mut stmt = conn
                    .prepare("SELECT body FROM approval_levels ORDER BY position")
                    .map_err(backend)?;
                let found = stmt.query_map([], |row| row.get(0)).map_err(backend)?;
                found.collect::<Result<_, _>>().map_err(backend)
            })
            .await?;
        rows.iter().map(|body| decode(body)).collect()
    }

    async fn save_level(&self, level: &ApprovalLevel) -> Result<(), StoreError> {
        let id = level.id.clone();
        let body = encode(level)?;
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO approval_levels (id, position, body) \
                 VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM approval_levels), ?2) \
                 ON CONFLICT (id) DO UPDATE SET body = excluded.body",
                params![id, body],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn delete_level(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.run(move |conn| {
            let gone = conn
                .execute("DELETE FROM approval_levels WHERE id = ?1", [&id])
                .map_err(backend)?;
            Ok(gone > 0)
        })
        .await
    }

    async fn delete_overrides_of(&self, level: &str) -> Result<(), StoreError> {
        let level = level.to_owned();
        self.run(move |conn| {
            conn.execute("DELETE FROM level_overrides WHERE level = ?1", [&level])
                .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn overrides(&self, workspace: &WorkspaceSlug) -> Result<Vec<LevelOverride>, StoreError> {
        let ws = workspace.to_string();
        let rows: Vec<String> = self
            .run(move |conn| {
                let mut stmt = conn
                    .prepare("SELECT body FROM level_overrides WHERE workspace = ?1 ORDER BY level")
                    .map_err(backend)?;
                let found = stmt.query_map([&ws], |row| row.get(0)).map_err(backend)?;
                found.collect::<Result<_, _>>().map_err(backend)
            })
            .await?;
        rows.iter().map(|body| decode(body)).collect()
    }

    async fn save_override(
        &self,
        workspace: &WorkspaceSlug,
        change: &LevelOverride,
    ) -> Result<(), StoreError> {
        let ws = workspace.to_string();
        let level = change.level.clone();
        let body = encode(change)?;
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO level_overrides (workspace, level, body) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (workspace, level) DO UPDATE SET body = excluded.body",
                params![ws, level, body],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn delete_override(
        &self,
        workspace: &WorkspaceSlug,
        level: &str,
    ) -> Result<bool, StoreError> {
        let ws = workspace.to_string();
        let level = level.to_owned();
        self.run(move |conn| {
            let gone = conn
                .execute(
                    "DELETE FROM level_overrides WHERE workspace = ?1 AND level = ?2",
                    params![ws, level],
                )
                .map_err(backend)?;
            Ok(gone > 0)
        })
        .await
    }

    async fn risk_sizes(&self) -> Result<Option<RiskSizes>, StoreError> {
        let body: Option<String> = self
            .run(|conn| {
                conn.query_row("SELECT body FROM risk_sizes WHERE id = 1", [], |row| {
                    row.get(0)
                })
                .optional()
                .map_err(backend)
            })
            .await?;
        body.map(|b| decode(&b)).transpose()
    }

    async fn save_risk_sizes(&self, sizes: Option<&RiskSizes>) -> Result<(), StoreError> {
        let body = sizes.map(encode).transpose()?;
        self.run(move |conn| {
            match body {
                Some(body) => conn.execute(
                    "INSERT INTO risk_sizes (id, body) VALUES (1, ?1) \
                     ON CONFLICT (id) DO UPDATE SET body = excluded.body",
                    [body],
                ),
                None => conn.execute("DELETE FROM risk_sizes", []),
            }
            .map_err(backend)?;
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use papote_core::permission_items::{Preset, State};

    fn level(id: &str) -> ApprovalLevel {
        ApprovalLevel {
            id: id.into(),
            ..ApprovalLevel::preset(Preset::NeverAsk)
        }
    }

    #[tokio::test]
    async fn levels_keep_their_order_and_an_edit_keeps_its_place() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert!(store.levels().await.unwrap().is_empty());
        store.save_level(&level("b")).await.unwrap();
        store.save_level(&level("a")).await.unwrap();
        let mut edited = level("b");
        edited.everything_else = State::Deny;
        store.save_level(&edited).await.unwrap();
        let ids: Vec<String> = store
            .levels()
            .await
            .unwrap()
            .into_iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(
            store.levels().await.unwrap()[0].everything_else,
            State::Deny
        );
        assert!(store.delete_level("a").await.unwrap());
        assert!(!store.delete_level("a").await.unwrap());
    }

    #[tokio::test]
    async fn the_risk_sizes_table_is_kept_whole_and_forgotten_to_go_back_to_papotes() {
        use papote_core::permission_items::{Item, Size};
        let store = SqliteStore::open_in_memory().unwrap();
        assert_eq!(store.risk_sizes().await.unwrap(), None);
        let mut table = RiskSizes::shipped();
        table.set(Item::parse("program:git").unwrap(), Size::Large);
        store.save_risk_sizes(Some(&table)).await.unwrap();
        assert_eq!(store.risk_sizes().await.unwrap(), Some(table.clone()));
        table.remove(&Item::parse("program:git").unwrap());
        store.save_risk_sizes(Some(&table)).await.unwrap();
        assert_eq!(store.risk_sizes().await.unwrap(), Some(table));
        store.save_risk_sizes(None).await.unwrap();
        assert_eq!(store.risk_sizes().await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_workspaces_changes_are_per_workspace_and_go_only_when_asked() {
        let store = SqliteStore::open_in_memory().unwrap();
        let (one, two) = (
            WorkspaceSlug::parse("one").unwrap(),
            WorkspaceSlug::parse("two").unwrap(),
        );
        let change = LevelOverride {
            level: "never".into(),
            everything_else: Some(State::Ask),
            ..Default::default()
        };
        store.save_override(&one, &change).await.unwrap();
        assert_eq!(
            store.overrides(&one).await.unwrap(),
            std::slice::from_ref(&change)
        );
        assert!(store.overrides(&two).await.unwrap().is_empty());
        let mut again = change.clone();
        again.everything_else = Some(State::Deny);
        store.save_override(&one, &again).await.unwrap();
        assert_eq!(store.overrides(&one).await.unwrap(), [again]);
        assert!(store.delete_override(&one, "never").await.unwrap());
        assert!(!store.delete_override(&one, "never").await.unwrap());
        store.save_override(&one, &change).await.unwrap();
        // Reset to Papote's: the global level goes, the workspace's change of it stays.
        store.save_level(&level("never")).await.unwrap();
        assert!(store.delete_level("never").await.unwrap());
        assert_eq!(
            store.overrides(&one).await.unwrap(),
            std::slice::from_ref(&change)
        );
        store.save_override(&two, &change).await.unwrap();
        store.delete_overrides_of("never").await.unwrap();
        assert!(store.overrides(&one).await.unwrap().is_empty());
        assert!(store.overrides(&two).await.unwrap().is_empty());
    }

    /// Migration 27: a level saved before `tool.add` existed gets `tool.add:*` → Ask once,
    /// last of its rules; one that has a `tool.add` row, and an edited *Never ask*, are kept.
    #[test]
    fn a_level_saved_before_gets_the_tool_add_row_once() {
        use papote_core::permission_items::{Item, Rule, SizeCondition};
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        let migrations = crate::schema::MIGRATIONS;
        // Step 27 is `migrations[26]`: stop right before it, whatever steps came after.
        let at = 26;
        crate::schema::run_steps(&mut conn, &migrations[..at], 0).unwrap();
        let mut mine = level("mine");
        mine.rules.push(Rule {
            item: Item::parse("program:cargo").unwrap(),
            size: SizeCondition::Any,
            state: State::Allow,
            once_a_turn: false,
        });
        let mut has = level("has");
        has.rules.push(Rule {
            item: Item::parse("tool.add:git.push").unwrap(),
            size: SizeCondition::Any,
            state: State::Deny,
            once_a_turn: false,
        });
        for (i, l) in [&mine, &has, &level("never")].into_iter().enumerate() {
            conn.execute(
                "INSERT INTO approval_levels (id, position, body) VALUES (?1, ?2, ?3)",
                params![l.id, i as i64, serde_json::to_string(l).unwrap()],
            )
            .unwrap();
        }
        crate::schema::run_steps(&mut conn, migrations, at).unwrap();
        let read = |id: &str| -> ApprovalLevel {
            let body: String = conn
                .query_row(
                    "SELECT body FROM approval_levels WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            serde_json::from_str(&body).unwrap()
        };
        let migrated = read("mine");
        assert_eq!(migrated.rules.len(), mine.rules.len() + 1);
        let last = migrated.rules.last().unwrap();
        assert_eq!(
            (last.item.to_string(), last.state),
            ("tool.add:*".to_owned(), State::Ask)
        );
        assert_eq!(read("has"), has);
        assert_eq!(read("never"), level("never"));
    }
}
