//! The access tokens the [`super::AccountService`] served, in memory (design: Connected accounts
//! › 4.5): each account's own, and those narrowed to a grant's scopes ([`super::narrow`]).
//!
//! **Lock wins over a read under way.** Each read notes where the cache stood when it began
//! ([`TokenCache::mark`]). A Lock since then ([`TokenCache::forget_all`]) makes what the read got
//! neither kept nor served ([`AccountError::Locked`]); an account forgotten since (sign-out,
//! reconnect, *needs sign-in*) keeps it out of the cache, though the read is answered.

use super::access::AccessToken;
use super::ports::AccountError;
use crate::ids::AccountId;
use crate::secret_store::SecretText;
use crate::time::Timestamp;
use std::collections::HashMap;

/// The tokens served. Narrowed ones are keyed by the account and the scopes' values, sorted.
#[derive(Default)]
pub(super) struct TokenCache {
    /// Bumped by each Lock.
    generation: u64,
    /// Bumped per account each time it is forgotten.
    forgotten: HashMap<AccountId, u64>,
    full: HashMap<AccountId, AccessToken>,
    narrowed: HashMap<(AccountId, Vec<String>), AccessToken>,
}

/// Where the [`TokenCache`] stood for one account when a read began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Mark {
    generation: u64,
    forgotten: u64,
}

impl TokenCache {
    /// Where the cache stands for `id` now.
    pub(super) fn mark(&self, id: &AccountId) -> Mark {
        Mark {
            generation: self.generation,
            forgotten: self.forgotten.get(id).copied().unwrap_or_default(),
        }
    }

    /// Whether what a read begun at `mark` got may be kept. [`AccountError::Locked`] when the
    /// store was locked since: it is not served either.
    fn may_keep(&self, id: &AccountId, mark: Mark) -> Result<bool, AccountError> {
        if self.generation != mark.generation {
            return Err(AccountError::Locked);
        }
        Ok(self.mark(id).forgotten == mark.forgotten)
    }

    /// `id`'s own token, when fresh at `now`.
    pub(super) fn full_at(&self, id: &AccountId, now: Timestamp) -> Option<AccessToken> {
        self.full.get(id).filter(|t| t.fresh_at(now)).cloned()
    }

    /// The token of `id` narrowed to `scopes`, when fresh at `now`.
    pub(super) fn narrowed_at(
        &self,
        id: &AccountId,
        scopes: &[String],
        now: Timestamp,
    ) -> Option<AccessToken> {
        self.narrowed
            .get(&(id.clone(), scopes.to_vec()))
            .filter(|t| t.fresh_at(now))
            .cloned()
    }

    /// Keeps `token`, `id`'s own, got by a read begun at `mark`.
    pub(super) fn keep_full(
        &mut self,
        id: &AccountId,
        mark: Mark,
        token: &AccessToken,
    ) -> Result<(), AccountError> {
        if self.may_keep(id, mark)? {
            self.full.insert(id.clone(), token.clone());
        }
        Ok(())
    }

    /// Keeps `token`, `id`'s narrowed to `scopes`, got by a read begun at `mark`.
    pub(super) fn keep_narrowed(
        &mut self,
        id: &AccountId,
        scopes: Vec<String>,
        mark: Mark,
        token: &AccessToken,
    ) -> Result<(), AccountError> {
        if self.may_keep(id, mark)? {
            self.narrowed.insert((id.clone(), scopes), token.clone());
        }
        Ok(())
    }

    /// Forgets every token: the store was locked.
    pub(super) fn forget_all(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.full.clear();
        self.narrowed.clear();
    }

    /// Forgets `id`'s tokens, its own and those narrowed.
    pub(super) fn forget(&mut self, id: &AccountId) {
        let n = self.forgotten.entry(id.clone()).or_default();
        *n = n.wrapping_add(1);
        self.full.remove(id);
        self.narrowed.retain(|(a, _), _| a != id);
    }

    /// Drops every token of `id` whose value is `sent`.
    pub(super) fn reject(&mut self, id: &AccountId, sent: &SecretText) {
        if self.full.get(id).is_some_and(|t| t.value == *sent) {
            self.full.remove(id);
        }
        self.narrowed
            .retain(|(a, _), t| !(a == id && t.value == *sent));
    }
}
