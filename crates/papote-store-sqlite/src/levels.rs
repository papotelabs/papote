//! The approval levels over SQLite: [`LevelStore`] on `approval_levels` (the template: the
//! levels the person edited or made for new workspaces, migration 22) with
//! `template_always_deny`, and on `workspace_levels` and `workspace_always_deny` (each
//! workspace's own, migration 30). A level is the `ApprovalLevel` JSON as `body`, `position`
//! the order made; an Always deny item is its text.

use super::{SqliteStore, backend, decode, encode};
use async_trait::async_trait;
use papote_core::approval_levels::{LevelScope, LevelStore, all};
use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::{ApprovalLevel, Item, RiskSizes};
use papote_core::store::StoreError;
use rusqlite::{Connection, OptionalExtension, params};

/// The workspace a scope names, `None` for the template: the key of its rows.
fn key(scope: &LevelScope) -> Option<String> {
    scope.workspace().map(WorkspaceSlug::to_string)
}

/// The levels of `ws` (the template for `None`), in order.
fn levels_in(conn: &Connection, ws: Option<&str>) -> Result<Vec<ApprovalLevel>, StoreError> {
    let bodies: Vec<String> = match ws {
        None => {
            let mut stmt = conn
                .prepare("SELECT body FROM approval_levels ORDER BY position")
                .map_err(backend)?;
            let found = stmt.query_map([], |row| row.get(0)).map_err(backend)?;
            found.collect::<Result<_, _>>().map_err(backend)?
        }
        Some(ws) => {
            let mut stmt = conn
                .prepare("SELECT body FROM workspace_levels WHERE workspace = ?1 ORDER BY position")
                .map_err(backend)?;
            let found = stmt.query_map([ws], |row| row.get(0)).map_err(backend)?;
            found.collect::<Result<_, _>>().map_err(backend)?
        }
    };
    bodies.iter().map(|body| decode(body)).collect()
}

/// The Always deny list of `ws` (the template for `None`), in order. An item that no longer
/// parses is skipped with a warning, the rest is kept.
fn denied_in(conn: &Connection, ws: Option<&str>) -> Result<Vec<Item>, StoreError> {
    let texts: Vec<String> = match ws {
        None => {
            let mut stmt = conn
                .prepare("SELECT item FROM template_always_deny ORDER BY position")
                .map_err(backend)?;
            let found = stmt.query_map([], |row| row.get(0)).map_err(backend)?;
            found.collect::<Result<_, _>>().map_err(backend)?
        }
        Some(ws) => {
            let mut stmt = conn
                .prepare(
                    "SELECT item FROM workspace_always_deny WHERE workspace = ?1 \
                     ORDER BY position",
                )
                .map_err(backend)?;
            let found = stmt.query_map([ws], |row| row.get(0)).map_err(backend)?;
            found.collect::<Result<_, _>>().map_err(backend)?
        }
    };
    Ok(parse_denied(&texts))
}

/// The items among `texts` that parse. One that no longer parses is skipped with a warning:
/// it could not be enforced anyway, and failing the whole list would drop every other item.
fn parse_denied(texts: &[String]) -> Vec<Item> {
    texts
        .iter()
        .filter_map(|t| match Item::parse(t) {
            Ok(item) => Some(item),
            Err(e) => {
                super::skipped(
                    "an Always deny item",
                    &StoreError::Corrupt(format!("{t}: {e}")),
                );
                None
            }
        })
        .collect()
}

/// Writes `items` as the Always deny list of `ws` (the template for `None`), whole.
fn write_denied(conn: &Connection, ws: Option<&str>, items: &[Item]) -> Result<(), StoreError> {
    match ws {
        None => conn.execute("DELETE FROM template_always_deny", []),
        Some(ws) => conn.execute(
            "DELETE FROM workspace_always_deny WHERE workspace = ?1",
            [ws],
        ),
    }
    .map_err(backend)?;
    for (position, item) in items.iter().enumerate() {
        let (text, at) = (item.to_string(), position as i64);
        match ws {
            None => conn.execute(
                "INSERT INTO template_always_deny (position, item) VALUES (?1, ?2)",
                params![at, text],
            ),
            Some(ws) => conn.execute(
                "INSERT INTO workspace_always_deny (workspace, position, item) \
                 VALUES (?1, ?2, ?3)",
                params![ws, at, text],
            ),
        }
        .map_err(backend)?;
    }
    Ok(())
}

/// Copies the template into workspace `ws` unless it has a level already: every level whole
/// (a built-in one the template does not edit with Papote's rows) and the Always deny list.
/// Run in the caller's transaction: the insert of the workspace's row
/// ([`SqliteStore::insert_workspace_row`]), or [`LevelStore::seed_workspace`]'s own.
pub(crate) fn seed(conn: &Connection, ws: &str) -> Result<(), StoreError> {
    let has: i64 = conn
        .query_row(
            "SELECT count(*) FROM workspace_levels WHERE workspace = ?1",
            [ws],
            |row| row.get(0),
        )
        .map_err(backend)?;
    if has > 0 {
        return Ok(());
    }
    let given = all(&levels_in(conn, None)?);
    for (position, level) in given.iter().enumerate() {
        conn.execute(
            "INSERT INTO workspace_levels (workspace, id, position, body) VALUES (?1, ?2, ?3, ?4)",
            params![ws, level.id, position as i64, encode(level)?],
        )
        .map_err(backend)?;
    }
    write_denied(conn, Some(ws), &denied_in(conn, None)?)
}

#[async_trait]
impl LevelStore for SqliteStore {
    async fn levels(&self, scope: &LevelScope) -> Result<Vec<ApprovalLevel>, StoreError> {
        let ws = key(scope);
        self.run(move |conn| levels_in(conn, ws.as_deref())).await
    }

    async fn save_level(
        &self,
        scope: &LevelScope,
        level: &ApprovalLevel,
    ) -> Result<(), StoreError> {
        let ws = key(scope);
        let id = level.id.clone();
        let body = encode(level)?;
        self.run(move |conn| {
            match ws {
                None => conn.execute(
                    "INSERT INTO approval_levels (id, position, body) \
                     VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM approval_levels), ?2) \
                     ON CONFLICT (id) DO UPDATE SET body = excluded.body",
                    params![id, body],
                ),
                Some(ws) => conn.execute(
                    "INSERT INTO workspace_levels (workspace, id, position, body) \
                     VALUES (?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM workspace_levels \
                     WHERE workspace = ?1), ?3) \
                     ON CONFLICT (workspace, id) DO UPDATE SET body = excluded.body",
                    params![ws, id, body],
                ),
            }
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn delete_level(&self, scope: &LevelScope, id: &str) -> Result<bool, StoreError> {
        let ws = key(scope);
        let id = id.to_owned();
        self.run(move |conn| {
            let gone = match ws {
                None => conn.execute("DELETE FROM approval_levels WHERE id = ?1", [&id]),
                Some(ws) => conn.execute(
                    "DELETE FROM workspace_levels WHERE workspace = ?1 AND id = ?2",
                    params![ws, id],
                ),
            }
            .map_err(backend)?;
            Ok(gone > 0)
        })
        .await
    }

    async fn always_deny(&self, scope: &LevelScope) -> Result<Vec<Item>, StoreError> {
        let ws = key(scope);
        self.run(move |conn| denied_in(conn, ws.as_deref())).await
    }

    async fn save_always_deny(&self, scope: &LevelScope, items: &[Item]) -> Result<(), StoreError> {
        let ws = key(scope);
        let items = items.to_vec();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            write_denied(&tx, ws.as_deref(), &items)?;
            tx.commit().map_err(backend)
        })
        .await
    }

    async fn seed_workspace(&self, workspace: &WorkspaceSlug) -> Result<(), StoreError> {
        let ws = workspace.to_string();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            seed(&tx, &ws)?;
            tx.commit().map_err(backend)
        })
        .await
    }

    async fn delete_workspace(&self, workspace: &WorkspaceSlug) -> Result<(), StoreError> {
        let ws = workspace.to_string();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            for table in ["workspace_levels", "workspace_always_deny"] {
                // Names from the list above, never from input.
                let sql = format!("DELETE FROM {table} WHERE workspace = ?1");
                tx.execute(&sql, [&ws]).map_err(backend)?;
            }
            tx.commit().map_err(backend)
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

    /// Papote's *Only most important* under `id`: a level that asks before a host, so no
    /// migration gives it a `network:*` row.
    fn level(id: &str) -> ApprovalLevel {
        ApprovalLevel {
            id: id.into(),
            ..ApprovalLevel::preset(Preset::OnlyMostImportant)
        }
    }

    fn dev() -> LevelScope {
        LevelScope::Workspace(WorkspaceSlug::parse("dev").unwrap())
    }

    #[tokio::test]
    async fn levels_keep_their_order_and_an_edit_keeps_its_place_in_each_scope() {
        let store = SqliteStore::open_in_memory().unwrap();
        for scope in [LevelScope::Template, dev()] {
            assert!(store.levels(&scope).await.unwrap().is_empty());
            store.save_level(&scope, &level("b")).await.unwrap();
            store.save_level(&scope, &level("a")).await.unwrap();
            let mut edited = level("b");
            edited.everything_else = State::Deny;
            store.save_level(&scope, &edited).await.unwrap();
            let ids: Vec<String> = store
                .levels(&scope)
                .await
                .unwrap()
                .into_iter()
                .map(|l| l.id)
                .collect();
            assert_eq!(ids, ["b", "a"]);
            assert_eq!(
                store.levels(&scope).await.unwrap()[0].everything_else,
                State::Deny
            );
        }
        let other = LevelScope::Workspace(WorkspaceSlug::parse("other").unwrap());
        assert!(store.levels(&other).await.unwrap().is_empty());
        assert!(store.delete_level(&dev(), "a").await.unwrap());
        assert!(!store.delete_level(&dev(), "a").await.unwrap());
        assert_eq!(store.levels(&LevelScope::Template).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn an_always_deny_list_is_kept_whole_per_scope() {
        let store = SqliteStore::open_in_memory().unwrap();
        let items = [
            Item::parse("program:docker").unwrap(),
            Item::parse("network:https://*.example.com").unwrap(),
        ];
        store.save_always_deny(&dev(), &items).await.unwrap();
        assert_eq!(store.always_deny(&dev()).await.unwrap(), items);
        assert!(
            store
                .always_deny(&LevelScope::Template)
                .await
                .unwrap()
                .is_empty()
        );
        store.save_always_deny(&dev(), &items[1..]).await.unwrap();
        assert_eq!(store.always_deny(&dev()).await.unwrap(), &items[1..]);
        let slug = WorkspaceSlug::parse("dev").unwrap();
        LevelStore::delete_workspace(&store, &slug).await.unwrap();
        assert!(store.always_deny(&dev()).await.unwrap().is_empty());
    }

    #[test]
    fn an_always_deny_item_that_does_not_parse_is_skipped_and_the_rest_kept() {
        let texts = [
            "program:docker".to_owned(),
            "not an item".to_owned(),
            "network:https://*.example.com".to_owned(),
        ];
        let kept = parse_denied(&texts);
        assert_eq!(
            kept,
            [
                Item::parse("program:docker").unwrap(),
                Item::parse("network:https://*.example.com").unwrap()
            ]
        );
    }

    #[tokio::test]
    async fn the_risk_sizes_table_is_kept_whole_and_forgotten_to_go_back_to_papotes() {
        use papote_core::permission_items::Size;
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
    async fn a_new_workspace_is_given_the_edited_template_in_its_insert() {
        use papote_core::store::Store;
        let store = SqliteStore::open_in_memory().unwrap();
        let template = LevelScope::Template;
        let mut never = ApprovalLevel::preset(Preset::NeverAsk);
        never.everything_else = State::Ask;
        store.save_level(&template, &never).await.unwrap();
        store.save_level(&template, &level("mine")).await.unwrap();
        let denied = [Item::parse("program:docker").unwrap()];
        store.save_always_deny(&template, &denied).await.unwrap();

        let ws = crate::tests::records().workspaces[0].clone();
        assert!(store.insert_workspace(&ws).await.unwrap());
        let scope = LevelScope::Workspace(ws.slug.clone());
        let given = store.levels(&scope).await.unwrap();
        let ids: Vec<&str> = given.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(
            ids,
            ["ask-every", "ask-large", "important-only", "never", "mine"]
        );
        assert_eq!(given[3], never, "the template as edited");
        assert_eq!(given[0], ApprovalLevel::preset(Preset::AskEvery));
        assert_eq!(store.always_deny(&scope).await.unwrap(), denied);

        // Seeding again copies nothing; the template edited later changes nothing here.
        store.save_always_deny(&template, &[]).await.unwrap();
        store.delete_level(&template, "mine").await.unwrap();
        store.seed_workspace(&ws.slug).await.unwrap();
        assert_eq!(store.levels(&scope).await.unwrap(), given);
        assert_eq!(store.always_deny(&scope).await.unwrap(), denied);
        // Deleted, its rows go with it.
        Store::delete_workspace(&store, &ws.slug, papote_core::time::Timestamp(1))
            .await
            .unwrap();
        assert!(store.levels(&scope).await.unwrap().is_empty());
        assert!(store.always_deny(&scope).await.unwrap().is_empty());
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
