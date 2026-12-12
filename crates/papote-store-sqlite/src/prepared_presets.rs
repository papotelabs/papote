//! The person's prepared-conversation presets over SQLite: the table `prepared_presets`
//! (migration 19), one row per workspace and preset id, the [`PresetChange`] JSON as `body`.
//! Removed with the workspace (`ROWS_OF_A_WORKSPACE`).

use super::{SqliteStore, backend, decode, encode};
use papote_core::ids::WorkspaceSlug;
use papote_core::presets::{PresetChange, PresetId, PresetRows, next_own};
use papote_core::store::StoreError;
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

impl SqliteStore {
    pub(crate) async fn prepared_rows(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<PresetId, PresetChange>, StoreError> {
        let slug = slug.to_string();
        self.run(move |conn| rows_of(conn, &slug)).await
    }

    pub(crate) async fn change_prepared_rows(
        &self,
        slug: &WorkspaceSlug,
        rows: PresetRows,
    ) -> Result<Vec<PresetId>, StoreError> {
        let slug = slug.to_string();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            for (id, change) in &rows.set {
                put(&tx, &slug, id, change)?;
            }
            // Numbered inside the transaction, so two windows adding at once never share one.
            let mut n = next_own(rows_of(&tx, &slug)?.keys());
            let mut added = Vec::with_capacity(rows.add.len());
            for change in &rows.add {
                let id = PresetId::own(n);
                n = n.saturating_add(1);
                put(&tx, &slug, &id, change)?;
                added.push(id);
            }
            for id in &rows.remove {
                tx.execute(
                    "DELETE FROM prepared_presets WHERE workspace = ?1 AND id = ?2",
                    params![slug, id.as_str()],
                )
                .map_err(backend)?;
            }
            tx.commit().map_err(backend)?;
            Ok(added)
        })
        .await
    }
}

fn put(
    conn: &Connection,
    slug: &str,
    id: &PresetId,
    change: &PresetChange,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO prepared_presets (workspace, id, body) VALUES (?1, ?2, ?3) \
         ON CONFLICT (workspace, id) DO UPDATE SET body = excluded.body",
        params![slug, id.as_str(), encode(change)?],
    )
    .map_err(backend)?;
    Ok(())
}

fn rows_of(conn: &Connection, slug: &str) -> Result<BTreeMap<PresetId, PresetChange>, StoreError> {
    let mut stmt = conn
        .prepare_cached("SELECT id, body FROM prepared_presets WHERE workspace = ?1")
        .map_err(backend)?;
    let rows = stmt
        .query_map([slug], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(backend)?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (id, body) = row.map_err(backend)?;
        let id = PresetId::parse(&id).map_err(StoreError::Corrupt)?;
        out.insert(id, decode(&body)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    // Test setup panics on a broken fixture: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use papote_core::store::Store;
    use serde_json::json;

    fn change(v: serde_json::Value) -> PresetChange {
        serde_json::from_value(v).unwrap()
    }

    #[tokio::test]
    async fn rows_are_set_numbered_and_removed_per_workspace() {
        let store = SqliteStore::open_in_memory().unwrap();
        let dev = WorkspaceSlug::parse("dev").unwrap();
        let other = WorkspaceSlug::parse("other").unwrap();
        assert!(store.prepared_presets(&dev).await.unwrap().is_empty());
        let own = change(json!({ "place": "start", "title": "Plan", "prompt": "Plan" }));
        let hidden = change(json!({ "hidden": true, "order": 2 }));
        let review = PresetId::parse("files.review").unwrap();
        let added = store
            .change_prepared_presets(
                &dev,
                PresetRows {
                    set: vec![(review.clone(), hidden.clone())],
                    add: vec![own.clone(), own.clone()],
                    remove: Vec::new(),
                },
            )
            .await
            .unwrap();
        assert_eq!(added, [PresetId::own(1), PresetId::own(2)]);
        let added = store
            .change_prepared_presets(
                &other,
                PresetRows {
                    add: vec![own.clone()],
                    ..PresetRows::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(added, [PresetId::own(1)], "numbered within each workspace");

        let rows = store.prepared_presets(&dev).await.unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[&review], hidden);
        assert_eq!(rows[&PresetId::own(2)], own);

        let added = store
            .change_prepared_presets(
                &dev,
                PresetRows {
                    set: vec![(review.clone(), change(json!({ "title": "Mine" })))],
                    add: vec![own.clone()],
                    remove: vec![PresetId::own(1), PresetId::own(9)],
                },
            )
            .await
            .unwrap();
        assert_eq!(added, [PresetId::own(3)], "after the highest number");
        let rows = store.prepared_presets(&dev).await.unwrap();
        let ids: Vec<&str> = rows.keys().map(PresetId::as_str).collect();
        assert_eq!(ids, ["files.review", "own.2", "own.3"]);
        assert_eq!(rows[&review], change(json!({ "title": "Mine" })));
        assert_eq!(store.prepared_presets(&other).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_place_row_is_stored_with_the_presets() {
        let store = SqliteStore::open_in_memory().unwrap();
        let dev = WorkspaceSlug::parse("dev").unwrap();
        let start = PresetId::of_place("start");
        let hidden = change(json!({ "wandHidden": true }));
        store
            .change_prepared_presets(
                &dev,
                PresetRows {
                    set: vec![(start.clone(), hidden.clone())],
                    ..PresetRows::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(store.prepared_presets(&dev).await.unwrap()[&start], hidden);
        store
            .change_prepared_presets(
                &dev,
                PresetRows {
                    remove: vec![start],
                    ..PresetRows::default()
                },
            )
            .await
            .unwrap();
        assert!(store.prepared_presets(&dev).await.unwrap().is_empty());
    }
}
