//! [`AccountStore`] over SQLite: the tables `accounts` and `account_clients` (migration 33).
//! A row never holds a token or a client secret; those are in the secret store. Two accounts
//! of one provider with the same key or subject are refused by the unique indexes.

use super::{SqliteStore, backend, decode, encode};
use async_trait::async_trait;
use papote_core::accounts::{
    Account, AccountError, AccountKey, AccountStatus, AccountStore, OwnClient, ProviderId,
};
use papote_core::ids::AccountId;
use papote_core::oauth::ClientRef;
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use rusqlite::{Connection, Row, params};

/// Migration 33 (see [`crate::schema`]): `accounts`, one row per account, never a token (those
/// are in the secret store under `secret:account/<id>.oauth`); `scopes` and `scopes_wanted`
/// JSON lists of text, `status` the `AccountStatus` text, times ms since the epoch, `client`
/// `shipped` or `own`. One account per provider and subject, and per provider and key.
/// `account_clients`: the person's own client id per provider (not secret; its secret, when
/// set, is in the secret store), `has_secret` 0 or 1. The person's own, never in a workspace
/// folder.
pub(crate) const MIGRATION: &str = "CREATE TABLE accounts (
         id TEXT PRIMARY KEY,
         provider TEXT NOT NULL,
         key TEXT NOT NULL,
         label TEXT NOT NULL,
         subject TEXT NOT NULL,
         scopes TEXT NOT NULL,
         scopes_wanted TEXT NOT NULL,
         status TEXT NOT NULL,
         status_words TEXT,
         expires_at INTEGER,
         connected_at INTEGER NOT NULL,
         refreshed_at INTEGER,
         client TEXT NOT NULL
     ) WITHOUT ROWID;
     CREATE UNIQUE INDEX accounts_by_key ON accounts (provider, key);
     CREATE UNIQUE INDEX accounts_by_subject ON accounts (provider, subject);
     CREATE TABLE account_clients (
         provider TEXT PRIMARY KEY,
         client_id TEXT NOT NULL,
         has_secret INTEGER NOT NULL
     ) WITHOUT ROWID;";

const COLUMNS: &str = "id, provider, key, label, subject, scopes, scopes_wanted, status, \
                       status_words, expires_at, connected_at, refreshed_at, client";

fn store_error(e: StoreError) -> AccountError {
    AccountError::Store(e.to_string())
}

fn corrupt(what: &str, text: &str, e: impl std::fmt::Display) -> StoreError {
    StoreError::Corrupt(format!("account {what} {text:?}: {e}"))
}

fn client_text(client: ClientRef) -> &'static str {
    match client {
        ClientRef::Shipped => "shipped",
        ClientRef::Own => "own",
    }
}

/// The columns of one `accounts` row, as read.
struct Raw {
    id: String,
    provider: String,
    key: String,
    label: String,
    subject: String,
    scopes: String,
    scopes_wanted: String,
    status: String,
    status_words: Option<String>,
    expires_at: Option<i64>,
    connected_at: i64,
    refreshed_at: Option<i64>,
    client: String,
}

impl Raw {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            provider: row.get(1)?,
            key: row.get(2)?,
            label: row.get(3)?,
            subject: row.get(4)?,
            scopes: row.get(5)?,
            scopes_wanted: row.get(6)?,
            status: row.get(7)?,
            status_words: row.get(8)?,
            expires_at: row.get(9)?,
            connected_at: row.get(10)?,
            refreshed_at: row.get(11)?,
            client: row.get(12)?,
        })
    }

    fn account(self) -> Result<Account, StoreError> {
        Ok(Account {
            id: AccountId::parse(&self.id).map_err(|e| corrupt("id", &self.id, e))?,
            provider: ProviderId::parse(&self.provider)
                .map_err(|e| corrupt("provider", &self.provider, e))?,
            key: AccountKey::parse(&self.key).map_err(|e| corrupt("key", &self.key, e))?,
            label: self.label,
            subject: self.subject,
            scopes: decode(&self.scopes)?,
            scopes_wanted: decode(&self.scopes_wanted)?,
            status: AccountStatus::parse(&self.status)
                .ok_or_else(|| corrupt("status", &self.status, "unknown"))?,
            status_words: self.status_words,
            expires_at: self.expires_at.map(Timestamp),
            connected_at: Timestamp(self.connected_at),
            refreshed_at: self.refreshed_at.map(Timestamp),
            client: match self.client.as_str() {
                "shipped" => ClientRef::Shipped,
                "own" => ClientRef::Own,
                other => return Err(corrupt("client", other, "unknown")),
            },
        })
    }
}

fn read_accounts(
    conn: &Connection,
    filter: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<Account>, StoreError> {
    let sql = format!("SELECT {COLUMNS} FROM accounts {filter} ORDER BY provider, key");
    let mut stmt = conn.prepare_cached(&sql).map_err(backend)?;
    let rows = stmt.query_map(params, Raw::read).map_err(backend)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(backend)?.account()?);
    }
    Ok(out)
}

#[async_trait]
impl AccountStore for SqliteStore {
    async fn accounts(&self) -> Result<Vec<Account>, AccountError> {
        self.run(|conn| read_accounts(conn, "", []))
            .await
            .map_err(store_error)
    }

    async fn account(&self, id: &AccountId) -> Result<Option<Account>, AccountError> {
        let id = id.to_string();
        self.run(move |conn| Ok(read_accounts(conn, "WHERE id = ?1", [id])?.pop()))
            .await
            .map_err(store_error)
    }

    async fn put_account(&self, account: &Account) -> Result<(), AccountError> {
        let a = account.clone();
        self.run(move |conn| {
            let sql = format!(
                "INSERT INTO accounts ({COLUMNS}) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) \
                 ON CONFLICT (id) DO UPDATE SET provider = excluded.provider, \
                 key = excluded.key, label = excluded.label, subject = excluded.subject, \
                 scopes = excluded.scopes, scopes_wanted = excluded.scopes_wanted, \
                 status = excluded.status, status_words = excluded.status_words, \
                 expires_at = excluded.expires_at, connected_at = excluded.connected_at, \
                 refreshed_at = excluded.refreshed_at, client = excluded.client"
            );
            conn.execute(
                &sql,
                params![
                    a.id.as_str(),
                    a.provider.as_str(),
                    a.key.as_str(),
                    a.label,
                    a.subject,
                    encode(&a.scopes)?,
                    encode(&a.scopes_wanted)?,
                    a.status.as_str(),
                    a.status_words,
                    a.expires_at.map(|t| t.0),
                    a.connected_at.0,
                    a.refreshed_at.map(|t| t.0),
                    client_text(a.client),
                ],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
        .map_err(store_error)
    }

    async fn remove_account(&self, id: &AccountId) -> Result<(), AccountError> {
        let id = id.to_string();
        self.run(move |conn| {
            conn.execute("DELETE FROM accounts WHERE id = ?1", [id])
                .map_err(backend)?;
            Ok(())
        })
        .await
        .map_err(store_error)
    }

    async fn own_clients(&self) -> Result<Vec<OwnClient>, AccountError> {
        self.run(|conn| {
            let mut stmt = conn
                .prepare_cached(
                    "SELECT provider, client_id, has_secret FROM account_clients \
                     ORDER BY provider",
                )
                .map_err(backend)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, bool>(2)?,
                    ))
                })
                .map_err(backend)?;
            let mut out = Vec::new();
            for row in rows {
                let (provider, client_id, has_secret) = row.map_err(backend)?;
                out.push(OwnClient {
                    provider: ProviderId::parse(&provider)
                        .map_err(|e| corrupt("provider", &provider, e))?,
                    client_id,
                    has_secret,
                });
            }
            Ok(out)
        })
        .await
        .map_err(store_error)
    }

    async fn put_own_client(&self, client: &OwnClient) -> Result<(), AccountError> {
        let c = client.clone();
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO account_clients (provider, client_id, has_secret) \
                 VALUES (?1, ?2, ?3) ON CONFLICT (provider) DO UPDATE SET \
                 client_id = excluded.client_id, has_secret = excluded.has_secret",
                params![c.provider.as_str(), c.client_id, c.has_secret],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
        .map_err(store_error)
    }

    async fn remove_own_client(&self, provider: &ProviderId) -> Result<(), AccountError> {
        let provider = provider.to_string();
        self.run(move |conn| {
            conn.execute(
                "DELETE FROM account_clients WHERE provider = ?1",
                [provider],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
        .map_err(store_error)
    }
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
