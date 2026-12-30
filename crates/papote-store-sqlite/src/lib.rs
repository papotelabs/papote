//! [`Store`] over SQLite.
//!
//! Each record is kept whole as JSON in a `body` column, beside the columns it is looked up by.
//! The connection is synchronous, so every call runs on tokio's blocking pool. A [`ChangeSet`]
//! is written in one transaction.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod accounts;
mod activity;
mod attachments;
mod automations;
mod claude_processes_migration;
mod commands;
mod commit;
mod deletions;
mod file_mode;
mod key_bindings;
mod levels;
mod levels_migration;
mod links;
mod locked_rows_migration;
mod notifications;
mod plugin_rows;
mod prepared_presets;
mod presets_migration;
mod prompt_texts;
mod provider_default;
mod push;
mod schema;
mod search;
mod setting_approvals;
mod snapshot;
mod upgrade;
mod workspaces;

pub use search::SearchIndexing;
pub use upgrade::OpenError;

use async_trait::async_trait;
use papote_core::agent_default::AgentDefault;
use papote_core::card::Card;
use papote_core::conversation::{Conversation, Turn, TurnStatus, Workspace};
use papote_core::feedback::Feedback;
use papote_core::ids::{CardId, ConversationId, RunId, WorkspaceSlug};
use papote_core::message::Message;
use papote_core::plugin::added::PluginGrant;
use papote_core::presets::{PresetChange, PresetId, PresetRows};
use papote_core::store::{ChangeSet, DeletedConversation, Store, StoreError};
use papote_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The SQLite store. Cheap to clone; clones share one connection.
#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
    /// A read-only connection for searches ([`search`]); `None` in memory.
    reader: Option<Arc<Mutex<Connection>>>,
}

fn backend(e: impl std::fmt::Display) -> StoreError {
    StoreError::Backend(e.to_string())
}

impl SqliteStore {
    /// Opens (or creates) the database file and brings its schema up to date. A database with
    /// data that needs migrating is snapshotted beside the file first and put back if a step
    /// fails; one newer than this build is refused ([`OpenError::NewerData`]).
    pub fn open(path: &Path) -> Result<Self, OpenError> {
        let mut conn = upgrade::open_file(path, schema::MIGRATIONS, jiff::Timestamp::now())?;
        search::prepare(&mut conn)?;
        let reader = search::reader(path);
        Ok(Self {
            reader,
            ..Self::wrap(conn)
        })
    }

    /// A database in memory, for tests.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::with(Connection::open_in_memory().map_err(backend)?)
    }

    fn with(mut conn: Connection) -> Result<Self, StoreError> {
        schema::migrate(&mut conn)?;
        search::prepare(&mut conn)?;
        Ok(Self::wrap(conn))
    }

    fn wrap(conn: Connection) -> Self {
        Self {
            conn: Arc::new(Mutex::new(conn)),
            reader: None,
        }
    }

    /// Runs `f` with the connection on the blocking pool.
    async fn run<T, F>(&self, f: F) -> Result<T, StoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| StoreError::Backend("the connection lock is poisoned".into()))?;
            f(&mut guard)
        })
        .await
        .map_err(backend)?
    }

    async fn one<T>(&self, sql: &'static str, key: String) -> Result<Option<T>, StoreError>
    where
        T: DeserializeOwned + Send + 'static,
    {
        self.run(move |conn| {
            let mut stmt = conn.prepare_cached(sql).map_err(backend)?;
            let body: Option<String> = stmt
                .query_row([key], |row| row.get(0))
                .optional()
                .map_err(backend)?;
            body.map(|b| decode(&b)).transpose()
        })
        .await
    }

    async fn many<T>(&self, sql: &'static str, key: String) -> Result<Vec<T>, StoreError>
    where
        T: DeserializeOwned + Send + 'static,
    {
        self.run(move |conn| bodies(conn, sql, [key])).await
    }

    /// Every row of a query with no parameter.
    async fn all<T>(&self, sql: &'static str) -> Result<Vec<T>, StoreError>
    where
        T: DeserializeOwned + Send + 'static,
    {
        self.run(move |conn| bodies(conn, sql, [])).await
    }
}

/// The decoded `body` of every row `sql` returns. A row whose body no longer decodes (one
/// written before a type changed without a migration) is **skipped and reported** on the
/// server's error output, not failed: one bad row must not make a whole listing (a
/// workspace's conversations, a conversation's messages, the bell) unreadable. Nothing is
/// lost on disk. A read of one record by its key ([`SqliteStore::one`]) and the tables of
/// settings (levels, defaults, presets, key bindings) still fail on a bad row: there a
/// skipped row would silently stand for a different setting.
fn bodies<T: DeserializeOwned>(
    conn: &mut Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<T>, StoreError> {
    let mut stmt = conn.prepare_cached(sql).map_err(backend)?;
    let rows = stmt
        .query_map(params, |row| row.get::<_, String>(0))
        .map_err(backend)?;
    let mut out = Vec::new();
    for row in rows {
        match decode(&row.map_err(backend)?) {
            Ok(value) => out.push(value),
            Err(e) => skipped(&sql.split_whitespace().collect::<Vec<_>>().join(" "), &e),
        }
    }
    Ok(out)
}

/// Reports a row the listing `what` skipped because its body no longer decodes.
fn skipped(what: &str, error: &StoreError) {
    eprintln!("papote-store-sqlite: a row that no longer decodes was skipped ({what}): {error}");
}

impl SqliteStore {
    /// The schema version the database is at (`user_version`), for tests of the migrations.
    #[cfg(test)]
    fn version(&self) -> usize {
        let conn = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .map_or(0, |v| usize::try_from(v).unwrap_or(0))
    }
}

fn decode<T: DeserializeOwned>(body: &str) -> Result<T, StoreError> {
    serde_json::from_str(body).map_err(|e| StoreError::Corrupt(e.to_string()))
}

fn encode(value: &impl Serialize) -> Result<String, StoreError> {
    serde_json::to_string(value).map_err(|e| StoreError::Corrupt(e.to_string()))
}

/// The text a serde enum serializes to (`running`), for indexed columns.
fn tag(value: &impl Serialize) -> Result<String, StoreError> {
    match serde_json::to_value(value).map_err(|e| StoreError::Corrupt(e.to_string()))? {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Null => Ok(String::new()),
        other => Ok(other.to_string()),
    }
}

#[async_trait]
impl Store for SqliteStore {
    async fn workspace(&self, slug: &WorkspaceSlug) -> Result<Option<Workspace>, StoreError> {
        let sql = "SELECT body FROM workspaces WHERE slug = ?1";
        self.one(sql, slug.to_string()).await
    }

    async fn workspaces(&self) -> Result<Vec<Workspace>, StoreError> {
        self.all("SELECT body FROM workspaces ORDER BY slug").await
    }

    async fn insert_workspace(&self, workspace: &Workspace) -> Result<bool, StoreError> {
        self.insert_workspace_row(workspace).await
    }

    async fn delete_workspace(
        &self,
        slug: &WorkspaceSlug,
        at: Timestamp,
    ) -> Result<Option<Vec<Conversation>>, StoreError> {
        self.delete_workspace_rows(slug, at).await
    }

    async fn conversation(&self, id: &ConversationId) -> Result<Option<Conversation>, StoreError> {
        let sql = "SELECT body FROM conversations WHERE id = ?1 AND deleted_at IS NULL";
        self.one(sql, id.to_string()).await
    }

    async fn conversations(&self, slug: &WorkspaceSlug) -> Result<Vec<Conversation>, StoreError> {
        // An automation's hidden run (`automation` in its header) is in no list. A body that
        // is not JSON is still listed, then skipped as one that no longer decodes.
        let sql = "SELECT body FROM conversations \
                   WHERE workspace = ?1 AND deleted_at IS NULL AND \
                   (NOT json_valid(body) OR json_extract(body, '$.automation') IS NULL) \
                   ORDER BY id";
        self.many(sql, slug.to_string()).await
    }

    async fn all_conversations(&self) -> Result<Vec<Conversation>, StoreError> {
        let sql = "SELECT body FROM conversations WHERE deleted_at IS NULL AND \
                   (NOT json_valid(body) OR json_extract(body, '$.automation') IS NULL) \
                   ORDER BY id";
        self.all(sql).await
    }

    async fn search_conversations(
        &self,
        slug: &WorkspaceSlug,
        query: &papote_core::conversation_search::SearchQuery,
        limit: u32,
    ) -> Result<papote_core::conversation_search::ConversationSearchAnswer, StoreError> {
        self.search_rows(slug, query, limit).await
    }

    async fn messages(&self, id: &ConversationId) -> Result<Vec<Message>, StoreError> {
        let sql = "SELECT body FROM messages WHERE conversation_id = ?1 ORDER BY id";
        self.many(sql, id.to_string()).await
    }

    async fn cards(&self, id: &ConversationId) -> Result<Vec<Card>, StoreError> {
        let sql = "SELECT body FROM cards WHERE conversation_id = ?1 ORDER BY id";
        self.many(sql, id.to_string()).await
    }

    async fn feedback(&self, id: &ConversationId) -> Result<Vec<Feedback>, StoreError> {
        let sql = "SELECT body FROM feedback WHERE conversation_id = ?1 ORDER BY target";
        self.many(sql, id.to_string()).await
    }

    async fn card(&self, id: &CardId) -> Result<Option<Card>, StoreError> {
        self.one("SELECT body FROM cards WHERE id = ?1", id.to_string())
            .await
    }

    async fn turn(&self, id: &RunId) -> Result<Option<Turn>, StoreError> {
        self.one("SELECT body FROM turns WHERE id = ?1", id.to_string())
            .await
    }

    async fn turns(&self, id: &ConversationId) -> Result<Vec<Turn>, StoreError> {
        let sql = "SELECT body FROM turns WHERE conversation_id = ?1 ORDER BY id";
        self.many(sql, id.to_string()).await
    }

    async fn turns_with_status(&self, status: TurnStatus) -> Result<Vec<Turn>, StoreError> {
        let sql = "SELECT body FROM turns WHERE status = ?1 AND conversation_id NOT IN \
                   (SELECT id FROM conversations WHERE deleted_at IS NOT NULL) ORDER BY id";
        self.many(sql, tag(&status)?).await
    }

    async fn open_turn(&self, id: &ConversationId) -> Result<Option<Turn>, StoreError> {
        let params = (
            id.to_string(),
            tag(&TurnStatus::Running)?,
            tag(&TurnStatus::Waiting)?,
        );
        let sql = "SELECT body FROM turns WHERE conversation_id = ?1 AND status IN (?2, ?3) \
                   ORDER BY id DESC LIMIT 1";
        self.run(move |conn| Ok(bodies(conn, sql, params)?.pop()))
            .await
    }

    async fn commit(&self, changes: ChangeSet) -> Result<(), StoreError> {
        if changes.is_empty() {
            return Ok(());
        }
        self.run(move |conn| commit::write_all(conn, &changes))
            .await
    }

    async fn mark_deleted(&self, id: &ConversationId, at: Timestamp) -> Result<(), StoreError> {
        self.mark_deleted_row(id, at).await
    }

    async fn unmark_deleted(
        &self,
        id: &ConversationId,
    ) -> Result<Option<Conversation>, StoreError> {
        self.unmark_deleted_row(id).await
    }

    async fn deleted_conversations(&self) -> Result<Vec<DeletedConversation>, StoreError> {
        self.deleted_rows().await
    }

    async fn purge_conversation(&self, id: &ConversationId) -> Result<(), StoreError> {
        self.purge_rows(id).await
    }

    async fn added_plugins(&self, slug: &WorkspaceSlug) -> Result<Vec<PluginGrant>, StoreError> {
        let sql = "SELECT body FROM workspace_plugins WHERE workspace = ?1 ORDER BY position";
        self.many(sql, slug.to_string()).await
    }

    async fn set_added_plugins(
        &self,
        slug: &WorkspaceSlug,
        added: Vec<PluginGrant>,
    ) -> Result<(), StoreError> {
        let slug = slug.to_string();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            tx.execute(
                "DELETE FROM workspace_plugins WHERE workspace = ?1",
                params![slug],
            )
            .map_err(backend)?;
            for (position, grant) in added.iter().enumerate() {
                let position = i64::try_from(position).map_err(backend)?;
                tx.execute(
                    "INSERT INTO workspace_plugins (workspace, plugin, position, body) \
                     VALUES (?1, ?2, ?3, ?4)",
                    params![slug, grant.plugin.as_str(), position, encode(grant)?],
                )
                .map_err(backend)?;
            }
            // A plugin removed takes its view state and local settings with it, in the same
            // transaction: added again, it starts without them.
            plugin_rows::drop_unlisted(&tx, &slug)?;
            tx.commit().map_err(backend)
        })
        .await
    }

    async fn agent_defaults(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<String, AgentDefault>, StoreError> {
        let slug = slug.to_string();
        self.run(move |conn| {
            let mut stmt = conn
                .prepare_cached("SELECT agent, body FROM agent_defaults WHERE workspace = ?1")
                .map_err(backend)?;
            let rows = stmt
                .query_map([slug], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(backend)?;
            let mut out = BTreeMap::new();
            for row in rows {
                let (agent, body) = row.map_err(backend)?;
                out.insert(agent, decode(&body)?);
            }
            Ok(out)
        })
        .await
    }

    async fn set_agent_default(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError> {
        let slug = slug.to_string();
        let agent = agent.to_owned();
        self.run(move |conn| {
            match default {
                Some(d) => conn.execute(
                    "INSERT INTO agent_defaults (workspace, agent, body) VALUES (?1, ?2, ?3) ON CONFLICT (workspace, agent) DO UPDATE SET body = excluded.body",
                    params![slug, agent, encode(&d)?],
                ),
                None => conn.execute(
                    "DELETE FROM agent_defaults WHERE workspace = ?1 AND agent = ?2",
                    params![slug, agent],
                ),
            }
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn general_agent_default(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<Option<AgentDefault>, StoreError> {
        let slug = slug.to_string();
        self.run(move |conn| {
            let body: Option<String> = conn
                .query_row(
                    "SELECT body FROM general_agent_defaults WHERE workspace = ?1",
                    [slug],
                    |row| row.get(0),
                )
                .optional()
                .map_err(backend)?;
            body.map(|b| decode(&b)).transpose()
        })
        .await
    }

    async fn set_general_agent_default(
        &self,
        slug: &WorkspaceSlug,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError> {
        let slug = slug.to_string();
        self.run(move |conn| {
            match default {
                Some(d) => conn.execute(
                    "INSERT INTO general_agent_defaults (workspace, body) VALUES (?1, ?2) ON CONFLICT (workspace) DO UPDATE SET body = excluded.body",
                    params![slug, encode(&d)?],
                ),
                None => conn.execute(
                    "DELETE FROM general_agent_defaults WHERE workspace = ?1",
                    params![slug],
                ),
            }
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn prepared_presets(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<PresetId, PresetChange>, StoreError> {
        self.prepared_rows(slug).await
    }

    async fn change_prepared_presets(
        &self,
        slug: &WorkspaceSlug,
        rows: PresetRows,
    ) -> Result<Vec<PresetId>, StoreError> {
        self.change_prepared_rows(slug, rows).await
    }
}

#[cfg(test)]
mod activity_feed_tests;
#[cfg(test)]
mod activity_model_tests;
#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod meta_tests;
#[cfg(test)]
mod migration_tests;
#[cfg(test)]
mod prompt_sources_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timing_tests;
#[cfg(test)]
mod upgrade_loop_tests;
#[cfg(test)]
mod upgrade_tests;
