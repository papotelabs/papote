//! [`ProviderDefaultStore`] over SQLite: the tables `provider_default` (migration 13) and
//! `tier_models` (migration 18).

use super::{SqliteStore, backend};
use async_trait::async_trait;
use papote_core::agent_file::Tier;
use papote_core::provider_list::ProviderDefaultStore;
use papote_core::store::StoreError;
use papote_core::tiers::SavedTier;
use rusqlite::{OptionalExtension, params};

#[async_trait]
impl ProviderDefaultStore for SqliteStore {
    async fn provider_default(&self) -> Result<Option<String>, StoreError> {
        self.run(|conn| {
            conn.query_row("SELECT provider FROM provider_default", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(backend)
        })
        .await
    }

    async fn set_provider_default(&self, provider: Option<String>) -> Result<(), StoreError> {
        self.run(move |conn| {
            match provider {
                Some(id) => conn.execute(
                    "INSERT INTO provider_default (id, provider) VALUES (1, ?1) \
                     ON CONFLICT (id) DO UPDATE SET provider = excluded.provider",
                    params![id],
                ),
                None => conn.execute("DELETE FROM provider_default", []),
            }
            .map(|_| ())
            .map_err(backend)
        })
        .await
    }

    async fn tier_models(&self) -> Result<Vec<SavedTier>, StoreError> {
        self.run(|conn| {
            let mut stmt = conn
                .prepare("SELECT provider, tier, model FROM tier_models ORDER BY provider, tier")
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
                let (provider, tier, model) = row.map_err(backend)?;
                // A tier this build does not know (written by a newer one) is left alone.
                if let Some(tier) = Tier::parse(&tier) {
                    out.push(SavedTier {
                        provider,
                        tier,
                        model,
                    });
                }
            }
            Ok(out)
        })
        .await
    }

    async fn set_tier_model(
        &self,
        provider: &str,
        tier: Tier,
        model: Option<String>,
    ) -> Result<(), StoreError> {
        let provider = provider.to_owned();
        self.run(move |conn| {
            match model {
                Some(model) => conn.execute(
                    "INSERT INTO tier_models (provider, tier, model) VALUES (?1, ?2, ?3) \
                     ON CONFLICT (provider, tier) DO UPDATE SET model = excluded.model",
                    params![provider, tier.as_str(), model],
                ),
                None => conn.execute(
                    "DELETE FROM tier_models WHERE provider = ?1 AND tier = ?2",
                    params![provider, tier.as_str()],
                ),
            }
            .map(|_| ())
            .map_err(backend)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_default_replaced_then_cleared() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert_eq!(store.provider_default().await.unwrap(), None);
        store
            .set_provider_default(Some("anthropic".into()))
            .await
            .unwrap();
        store
            .set_provider_default(Some("claude-code".into()))
            .await
            .unwrap();
        assert_eq!(
            store.provider_default().await.unwrap().as_deref(),
            Some("claude-code")
        );
        store.set_provider_default(None).await.unwrap();
        assert_eq!(store.provider_default().await.unwrap(), None);
    }

    #[tokio::test]
    async fn tier_models_are_kept_per_provider_replaced_and_removed() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert!(store.tier_models().await.unwrap().is_empty());
        store
            .set_tier_model("anthropic", Tier::Fast, Some("a".into()))
            .await
            .unwrap();
        store
            .set_tier_model("anthropic", Tier::Fast, Some("b".into()))
            .await
            .unwrap();
        store
            .set_tier_model("ollama", Tier::Fast, Some("llama".into()))
            .await
            .unwrap();
        let saved = |p: &str, m: &str| SavedTier {
            provider: p.into(),
            tier: Tier::Fast,
            model: m.into(),
        };
        assert_eq!(
            store.tier_models().await.unwrap(),
            [saved("anthropic", "b"), saved("ollama", "llama")]
        );
        store
            .set_tier_model("anthropic", Tier::Fast, None)
            .await
            .unwrap();
        assert_eq!(
            store.tier_models().await.unwrap(),
            [saved("ollama", "llama")]
        );
    }
}
