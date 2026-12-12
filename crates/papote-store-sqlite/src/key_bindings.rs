//! [`KeyBindingStore`] over SQLite: the table `key_bindings` (migration 10).

use super::{SqliteStore, backend, decode, encode};
use async_trait::async_trait;
use papote_core::keymap::{KeyBinding, KeyBindingStore, KeyCommand};
use papote_core::store::StoreError;
use rusqlite::params;

#[async_trait]
impl KeyBindingStore for SqliteStore {
    async fn key_bindings(&self) -> Result<Vec<KeyBinding>, StoreError> {
        self.run(|conn| {
            let mut stmt = conn
                .prepare_cached(
                    "SELECT owner, command, body FROM key_bindings ORDER BY owner, command",
                )
                .map_err(backend)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(backend)?;
            let mut out = Vec::new();
            for row in rows {
                let (owner, command, body) = row.map_err(backend)?;
                out.push(KeyBinding {
                    owner,
                    command,
                    keys: decode(&body)?,
                });
            }
            Ok(out)
        })
        .await
    }

    async fn change_key_bindings(
        &self,
        set: Vec<KeyBinding>,
        reset: Vec<KeyCommand>,
        reset_owners: Vec<String>,
    ) -> Result<(), StoreError> {
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            for b in &set {
                tx.execute(
                    "INSERT INTO key_bindings (owner, command, body) VALUES (?1, ?2, ?3) \
                     ON CONFLICT (owner, command) DO UPDATE SET body = excluded.body",
                    params![b.owner, b.command, encode(&b.keys)?],
                )
                .map_err(backend)?;
            }
            for c in &reset {
                tx.execute(
                    "DELETE FROM key_bindings WHERE owner = ?1 AND command = ?2",
                    params![c.owner, c.command],
                )
                .map_err(backend)?;
            }
            for owner in &reset_owners {
                tx.execute("DELETE FROM key_bindings WHERE owner = ?1", params![owner])
                    .map_err(backend)?;
            }
            tx.commit().map_err(backend)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(owner: &str, command: &str, keys: &[&str]) -> KeyBinding {
        KeyBinding {
            owner: owner.into(),
            command: command.into(),
            keys: keys.iter().map(|k| (*k).to_owned()).collect(),
        }
    }

    #[tokio::test]
    async fn overrides_are_kept_replaced_and_reset_in_one_transaction() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert!(store.key_bindings().await.unwrap().is_empty());
        store
            .change_key_bindings(
                vec![
                    binding("papote", "settings", &[]),
                    binding("files", "open", &["Mod+P", "F4"]),
                ],
                vec![],
                vec![],
            )
            .await
            .unwrap();
        store
            .change_key_bindings(
                vec![binding("files", "open", &["Alt+O"])],
                vec![KeyCommand {
                    owner: "papote".into(),
                    command: "settings".into(),
                }],
                vec![],
            )
            .await
            .unwrap();
        assert_eq!(
            store.key_bindings().await.unwrap(),
            [binding("files", "open", &["Alt+O"])]
        );
    }

    #[tokio::test]
    async fn an_owner_is_reset_whole() {
        let store = SqliteStore::open_in_memory().unwrap();
        let set = vec![
            binding("files", "open", &["Mod+P"]),
            binding("files", "find", &["F3"]),
            binding("git", "commit", &["Mod+Enter"]),
        ];
        store
            .change_key_bindings(set, vec![], vec![])
            .await
            .unwrap();
        store
            .change_key_bindings(vec![], vec![], vec!["files".into()])
            .await
            .unwrap();
        assert_eq!(
            store.key_bindings().await.unwrap(),
            [binding("git", "commit", &["Mod+Enter"])]
        );
    }

    #[tokio::test]
    async fn they_survive_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("papote.db");
        let store = SqliteStore::open(&path).unwrap();
        store
            .change_key_bindings(
                vec![binding("git", "commit", &["Mod+Enter"])],
                vec![],
                vec![],
            )
            .await
            .unwrap();
        drop(store);
        let again = SqliteStore::open(&path).unwrap();
        assert_eq!(
            again.key_bindings().await.unwrap(),
            [binding("git", "commit", &["Mod+Enter"])]
        );
    }
}
