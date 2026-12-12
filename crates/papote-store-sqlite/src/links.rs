//! [`LinkStore`] over SQLite: the tables `mcp_links`, `mcp_link_tools` and
//! `workspace_mcp_links` (migration 24). A link's record and its tool list are written
//! together, in one transaction; removing a link removes its tools and its rows in every
//! workspace with it.

use super::{SqliteStore, backend, decode, encode};
use async_trait::async_trait;
use papote_core::ids::WorkspaceSlug;
use papote_core::link::ports::WorkspaceLink;
use papote_core::link::record::LinkTool;
use papote_core::link::{Link, LinkError, LinkId, LinkStore};
use papote_core::store::StoreError;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

fn store_error(e: StoreError) -> LinkError {
    LinkError::Store(e.to_string())
}

fn link_id(text: &str) -> Result<LinkId, StoreError> {
    LinkId::parse(text).map_err(|e| StoreError::Corrupt(format!("MCP link id {text:?}: {e}")))
}

/// The link `id` with its tools, in the server's order; `None` when there is none.
fn read_link(conn: &Connection, id: &str) -> Result<Option<Link>, StoreError> {
    let body: Option<String> = conn
        .prepare_cached("SELECT body FROM mcp_links WHERE id = ?1")
        .map_err(backend)?
        .query_row([id], |row| row.get(0))
        .optional()
        .map_err(backend)?;
    let Some(body) = body else {
        return Ok(None);
    };
    let mut link: Link = decode(&body)?;
    let mut stmt = conn
        .prepare_cached("SELECT body FROM mcp_link_tools WHERE link = ?1 ORDER BY position")
        .map_err(backend)?;
    let rows = stmt
        .query_map([id], |row| row.get::<_, String>(0))
        .map_err(backend)?;
    link.tools = Vec::new();
    for row in rows {
        link.tools.push(decode::<LinkTool>(&row.map_err(backend)?)?);
    }
    Ok(Some(link))
}

/// The tools `link` may run without asking in `workspace`; `None` when it is not on there.
fn allowed_tools(
    conn: &Connection,
    workspace: &str,
    link: &str,
) -> Result<Option<BTreeSet<String>>, StoreError> {
    let body: Option<String> = conn
        .prepare_cached(
            "SELECT allowed_tools FROM workspace_mcp_links WHERE workspace = ?1 AND link = ?2",
        )
        .map_err(backend)?
        .query_row(params![workspace, link], |row| row.get(0))
        .optional()
        .map_err(backend)?;
    body.map(|b| decode(&b)).transpose()
}

#[async_trait]
impl LinkStore for SqliteStore {
    async fn links(&self) -> Result<Vec<Link>, LinkError> {
        self.run(|conn| {
            let ids: Vec<String> = {
                let mut stmt = conn
                    .prepare_cached("SELECT id FROM mcp_links ORDER BY id")
                    .map_err(backend)?;
                let rows = stmt.query_map([], |row| row.get(0)).map_err(backend)?;
                rows.collect::<Result<_, _>>().map_err(backend)?
            };
            let mut out = Vec::new();
            for id in ids {
                out.extend(read_link(conn, &id)?);
            }
            Ok(out)
        })
        .await
        .map_err(store_error)
    }

    async fn link(&self, id: &LinkId) -> Result<Option<Link>, LinkError> {
        let id = id.to_string();
        self.run(move |conn| read_link(conn, &id))
            .await
            .map_err(store_error)
    }

    async fn put(&self, mut link: Link) -> Result<(), LinkError> {
        let tools = std::mem::take(&mut link.tools);
        self.run(move |conn| {
            let id = link.id.to_string();
            let tx = conn.transaction().map_err(backend)?;
            tx.execute(
                "INSERT INTO mcp_links (id, body) VALUES (?1, ?2) \
                 ON CONFLICT (id) DO UPDATE SET body = excluded.body",
                params![id, encode(&link)?],
            )
            .map_err(backend)?;
            tx.execute("DELETE FROM mcp_link_tools WHERE link = ?1", [&id])
                .map_err(backend)?;
            for (position, tool) in tools.iter().enumerate() {
                tx.execute(
                    "INSERT INTO mcp_link_tools (link, position, body) VALUES (?1, ?2, ?3)",
                    params![id, position as i64, encode(tool)?],
                )
                .map_err(backend)?;
            }
            tx.commit().map_err(backend)
        })
        .await
        .map_err(store_error)
    }

    async fn remove(&self, id: &LinkId) -> Result<(), LinkError> {
        let id = id.to_string();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            tx.execute("DELETE FROM mcp_link_tools WHERE link = ?1", [&id])
                .map_err(backend)?;
            tx.execute("DELETE FROM workspace_mcp_links WHERE link = ?1", [&id])
                .map_err(backend)?;
            tx.execute("DELETE FROM mcp_links WHERE id = ?1", [&id])
                .map_err(backend)?;
            tx.commit().map_err(backend)
        })
        .await
        .map_err(store_error)
    }

    async fn enabled(&self, workspace: &WorkspaceSlug) -> Result<Vec<WorkspaceLink>, LinkError> {
        let workspace = workspace.to_string();
        self.run(move |conn| {
            let mut stmt = conn
                .prepare_cached(
                    "SELECT link, allowed_tools FROM workspace_mcp_links \
                     WHERE workspace = ?1 ORDER BY link",
                )
                .map_err(backend)?;
            let rows = stmt
                .query_map([&workspace], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(backend)?;
            let mut out = Vec::new();
            for row in rows {
                let (link, allowed) = row.map_err(backend)?;
                out.push(WorkspaceLink {
                    link: link_id(&link)?,
                    allowed_tools: decode(&allowed)?,
                });
            }
            Ok(out)
        })
        .await
        .map_err(store_error)
    }

    async fn on_in(&self, link: &LinkId) -> Result<Vec<WorkspaceSlug>, LinkError> {
        let id = link.to_string();
        self.run(move |conn| {
            let mut stmt = conn
                .prepare_cached(
                    "SELECT workspace FROM workspace_mcp_links WHERE link = ?1 ORDER BY workspace",
                )
                .map_err(backend)?;
            let rows = stmt
                .query_map([&id], |row| row.get::<_, String>(0))
                .map_err(backend)?;
            let mut out = Vec::new();
            for row in rows {
                let slug = row.map_err(backend)?;
                out.push(
                    WorkspaceSlug::parse(&slug).map_err(|e| {
                        StoreError::Corrupt(format!("workspace slug {slug:?}: {e}"))
                    })?,
                );
            }
            Ok(out)
        })
        .await
        .map_err(store_error)
    }

    async fn set_enabled(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        on: bool,
    ) -> Result<(), LinkError> {
        let (workspace, id) = (workspace.to_string(), link.to_string());
        let found = self
            .run(move |conn| {
                let tx = conn.transaction().map_err(backend)?;
                let exists = tx
                    .query_row("SELECT 1 FROM mcp_links WHERE id = ?1", [&id], |_| Ok(()))
                    .optional()
                    .map_err(backend)?
                    .is_some();
                if !exists {
                    return Ok(false);
                }
                if on {
                    tx.execute(
                        "INSERT OR IGNORE INTO workspace_mcp_links \
                         (workspace, link, allowed_tools) VALUES (?1, ?2, '[]')",
                        params![workspace, id],
                    )
                    .map_err(backend)?;
                } else {
                    tx.execute(
                        "DELETE FROM workspace_mcp_links WHERE workspace = ?1 AND link = ?2",
                        params![workspace, id],
                    )
                    .map_err(backend)?;
                }
                tx.commit().map_err(backend)?;
                Ok(true)
            })
            .await
            .map_err(store_error)?;
        if found {
            Ok(())
        } else {
            Err(LinkError::NotFound(link.clone()))
        }
    }

    async fn allow_tool(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        tool: &str,
    ) -> Result<(), LinkError> {
        let (workspace, id, tool) = (workspace.to_string(), link.to_string(), tool.to_owned());
        let found = self
            .run(move |conn| {
                let tx = conn.transaction().map_err(backend)?;
                let Some(mut allowed) = allowed_tools(&tx, &workspace, &id)? else {
                    return Ok(false);
                };
                allowed.insert(tool);
                tx.execute(
                    "UPDATE workspace_mcp_links SET allowed_tools = ?3 \
                     WHERE workspace = ?1 AND link = ?2",
                    params![workspace, id, encode(&allowed)?],
                )
                .map_err(backend)?;
                tx.commit().map_err(backend)?;
                Ok(true)
            })
            .await
            .map_err(store_error)?;
        if found {
            Ok(())
        } else {
            Err(LinkError::NotFound(link.clone()))
        }
    }

    async fn disallow_tools(&self, link: &LinkId, tools: &[String]) -> Result<(), LinkError> {
        if tools.is_empty() {
            return Ok(());
        }
        let (id, tools) = (link.to_string(), tools.to_vec());
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let rows: Vec<(String, String)> = {
                let mut stmt = tx
                    .prepare_cached(
                        "SELECT workspace, allowed_tools FROM workspace_mcp_links WHERE link = ?1",
                    )
                    .map_err(backend)?;
                let rows = stmt
                    .query_map([&id], |row| Ok((row.get(0)?, row.get(1)?)))
                    .map_err(backend)?;
                rows.collect::<Result<_, _>>().map_err(backend)?
            };
            for (workspace, body) in rows {
                let mut allowed: BTreeSet<String> = decode(&body)?;
                let before = allowed.len();
                allowed.retain(|t| !tools.contains(t));
                if allowed.len() == before {
                    continue;
                }
                tx.execute(
                    "UPDATE workspace_mcp_links SET allowed_tools = ?3 \
                     WHERE workspace = ?1 AND link = ?2",
                    params![workspace, id, encode(&allowed)?],
                )
                .map_err(backend)?;
            }
            tx.commit().map_err(backend)
        })
        .await
        .map_err(store_error)
    }
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
