//! Fakes of the core's ports, for tests here and in other crates (feature `fakes`).

use crate::agent_default::AgentDefault;
use crate::card::Card;
use crate::conversation::{Conversation, Turn, TurnStatus, Workspace};
use crate::ids::{CardId, ConversationId, IdGen, MessageId, RunId, WorkspaceSlug};
use crate::message::Message;
use crate::plugin::added::PluginGrant;
use crate::store::{ChangeSet, DeletedConversation, Store, StoreError};
use crate::time::{Clock, Timestamp};
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Wake, Waker};

#[path = "fakes_attachments.rs"]
mod attachments;
#[path = "fakes_presets.rs"]
mod presets;
#[path = "fakes_prompt_texts.rs"]
mod prompt_texts;
#[path = "fakes_provider.rs"]
mod provider;
#[path = "fakes_sink.rs"]
mod sink;
#[path = "fakes_workspaces.rs"]
mod workspaces;

pub use attachments::{BytesFault, MemoryFileStaging, MemoryFolderFiles};
pub use provider::{FAKE_PRICE, Script, ScriptedProvider};
pub use sink::RecordingSink;
pub use workspaces::FakeWorkspaceFolders;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A test that panicked while holding the lock already failed; keep going with the data.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Runs a future to completion on this thread. The core's tests need no runtime: the fakes
/// never wait on IO.
pub fn block_on<F: Future>(fut: F) -> F::Output {
    struct ThreadWaker(std::thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut fut = pin!(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(out) => return out,
            Poll::Pending => std::thread::park(),
        }
    }
}

/// A clock that starts at a fixed time and moves one millisecond per reading.
#[derive(Debug)]
pub struct FakeClock(AtomicI64);

impl Default for FakeClock {
    fn default() -> Self {
        Self(AtomicI64::new(1_767_225_600_000))
    }
}

impl FakeClock {
    /// Moves the clock `ms` milliseconds on, as time passing between two readings.
    pub fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.fetch_add(1, Ordering::SeqCst))
    }
}

/// Ids from a counter: `00…01`, `00…02`, … (digits are valid Crockford base32).
#[derive(Debug, Default)]
pub struct CountingIds(AtomicU64);

impl IdGen for CountingIds {
    fn ulid(&self) -> String {
        format!("{:026}", self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }

    /// The counter's next value, big-endian in the low bytes: deterministic, never random.
    fn secret_bytes(&self) -> Option<[u8; 16]> {
        let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
        Some(u128::from(n).to_be_bytes())
    }
}

#[derive(Debug, Default)]
struct Tables {
    workspaces: BTreeMap<WorkspaceSlug, Workspace>,
    conversations: BTreeMap<ConversationId, Conversation>,
    messages: BTreeMap<String, Message>,
    turns: BTreeMap<RunId, Turn>,
    cards: BTreeMap<CardId, Card>,
    /// Ratings, by conversation and target key.
    feedback: BTreeMap<(ConversationId, String), crate::feedback::Feedback>,
    added_plugins: BTreeMap<WorkspaceSlug, Vec<PluginGrant>>,
    agent_defaults: BTreeMap<(WorkspaceSlug, String), AgentDefault>,
    general_agent_defaults: BTreeMap<WorkspaceSlug, AgentDefault>,
    /// The person's prepared-conversation presets.
    presets: BTreeMap<(WorkspaceSlug, crate::presets::PresetId), crate::presets::PresetChange>,
    /// Conversations pending deletion, with when they were deleted.
    deleted: BTreeMap<ConversationId, Timestamp>,
    /// Attachments, with their bytes.
    attachments: attachments::Attachments,
    /// The instruction texts kept, by fingerprint.
    prompt_texts: BTreeMap<String, Arc<str>>,
}

impl Tables {
    /// Not pending deletion.
    fn shown(&self, id: &ConversationId) -> bool {
        !self.deleted.contains_key(id)
    }

    /// In the listings: not pending deletion, and no automation's hidden run.
    fn listed(&self, conv: &Conversation) -> bool {
        self.shown(&conv.id) && conv.automation.is_none()
    }

    /// Sets the header's message count from the messages held, as the SQLite store does.
    fn count_messages(&mut self, id: &ConversationId) {
        let held = self
            .messages
            .values()
            .filter(|m| &m.conversation_id == id)
            .count();
        if let Some(conv) = self.conversations.get_mut(id) {
            conv.message_count = u32::try_from(held).unwrap_or(u32::MAX);
        }
    }
}

/// A store in memory. `commits` counts the transactions, to check "saved after every step".
#[derive(Debug, Default)]
pub struct MemoryStore {
    tables: Mutex<Tables>,
    commits: AtomicU64,
    /// When set, `workspaces()` fails: a store error in the middle of a change.
    fail_workspaces: std::sync::atomic::AtomicBool,
    /// When set, `commit` fails and saves nothing.
    fail_commits: std::sync::atomic::AtomicBool,
    /// [`MemoryStore::fail_workspace_deletes`] and [`MemoryStore::pause_reads`].
    knobs: workspaces::Knobs,
}

impl MemoryStore {
    /// Transactions so far.
    pub fn commits(&self) -> u64 {
        self.commits.load(Ordering::SeqCst)
    }

    /// Makes `workspaces()` fail (`true`) or read again (`false`).
    pub fn fail_workspaces(&self, on: bool) {
        self.fail_workspaces.store(on, Ordering::SeqCst);
    }

    /// Makes `commit` fail, saving nothing (`true`), or save again (`false`).
    pub fn fail_commits(&self, on: bool) {
        self.fail_commits.store(on, Ordering::SeqCst);
    }
}

#[async_trait]
impl Store for MemoryStore {
    async fn workspace(&self, slug: &WorkspaceSlug) -> Result<Option<Workspace>, StoreError> {
        let read = lock(&self.tables).workspaces.get(slug).cloned();
        self.knobs.pause().await;
        Ok(read)
    }
    async fn workspaces(&self) -> Result<Vec<Workspace>, StoreError> {
        if self.fail_workspaces.load(Ordering::SeqCst) {
            return Err(StoreError::Backend("workspaces: failing on purpose".into()));
        }
        Ok(lock(&self.tables).workspaces.values().cloned().collect())
    }
    async fn insert_workspace(&self, workspace: &Workspace) -> Result<bool, StoreError> {
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(lock(&self.tables).insert_workspace(workspace))
    }
    async fn delete_workspace(
        &self,
        slug: &WorkspaceSlug,
        at: Timestamp,
    ) -> Result<Option<Vec<Conversation>>, StoreError> {
        self.knobs.refuse_delete()?;
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(lock(&self.tables).delete_workspace(slug, at))
    }
    async fn conversation(&self, id: &ConversationId) -> Result<Option<Conversation>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.conversations.get(id).filter(|_| t.shown(id)).cloned())
    }
    async fn conversations(&self, slug: &WorkspaceSlug) -> Result<Vec<Conversation>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.conversations
            .values()
            .filter(|c| c.workspace.as_ref() == Some(slug) && t.listed(c))
            .cloned()
            .collect())
    }
    async fn all_conversations(&self) -> Result<Vec<Conversation>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.conversations
            .values()
            .filter(|c| t.listed(c))
            .cloned()
            .collect())
    }
    async fn messages(&self, id: &ConversationId) -> Result<Vec<Message>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.messages
            .values()
            .filter(|m| &m.conversation_id == id)
            .cloned()
            .collect())
    }
    async fn cards(&self, id: &ConversationId) -> Result<Vec<Card>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.cards
            .values()
            .filter(|c| &c.conversation_id == id)
            .cloned()
            .collect())
    }
    async fn feedback(
        &self,
        id: &ConversationId,
    ) -> Result<Vec<crate::feedback::Feedback>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.feedback
            .iter()
            .filter(|((c, _), _)| c == id)
            .map(|(_, f)| f.clone())
            .collect())
    }
    async fn card(&self, id: &CardId) -> Result<Option<Card>, StoreError> {
        Ok(lock(&self.tables).cards.get(id).cloned())
    }
    async fn turn(&self, id: &RunId) -> Result<Option<Turn>, StoreError> {
        Ok(lock(&self.tables).turns.get(id).cloned())
    }
    async fn turns(&self, id: &ConversationId) -> Result<Vec<Turn>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.turns
            .values()
            .filter(|r| &r.conversation_id == id)
            .cloned()
            .collect())
    }
    async fn turns_with_status(&self, status: TurnStatus) -> Result<Vec<Turn>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.turns
            .values()
            .filter(|r| r.status == status && t.shown(&r.conversation_id))
            .cloned()
            .collect())
    }
    async fn open_turn(&self, id: &ConversationId) -> Result<Option<Turn>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.turns
            .values()
            .filter(|r| &r.conversation_id == id)
            .filter(|r| matches!(r.status, TurnStatus::Running | TurnStatus::Waiting))
            .max_by(|a, b| a.id.cmp(&b.id))
            .cloned())
    }
    async fn commit(&self, changes: ChangeSet) -> Result<(), StoreError> {
        if self.fail_commits.load(Ordering::SeqCst) {
            return Err(StoreError::Backend("commit: failing on purpose".into()));
        }
        let mut t = lock(&self.tables);
        let removed: Vec<MessageId> = changes
            .messages_removed
            .iter()
            .filter(|(_, m)| t.messages.contains_key(m.as_str()))
            .map(|(_, m)| m.clone())
            .collect();
        // Checked before anything is written, so a refused tie leaves the whole commit unsaved;
        // the images of the messages deleted are free again for it.
        t.attachments.tie(&removed, &changes.attachments)?;
        for w in changes.workspaces {
            t.workspaces.insert(w.slug.clone(), w);
        }
        let mut touched: Vec<ConversationId> = Vec::new();
        for mut c in changes.conversations {
            touched.push(c.id.clone());
            // As the SQLite store does: a saved header never changes the items plugins attached.
            if let Some(saved) = t.conversations.get(&c.id) {
                c.meta = saved.meta.clone();
            }
            t.conversations.insert(c.id.clone(), c);
        }
        for (id, items) in changes.conversation_meta {
            if let Some(conv) = t.conversations.get_mut(&id) {
                conv.meta = items;
            }
        }
        for (conv, m) in changes.messages_removed {
            t.messages.remove(m.as_str());
            touched.push(conv);
        }
        // A text may lose its last name with a message removed, or one saved again with another
        // record.
        let mut unnamed = !removed.is_empty();
        for m in changes.messages {
            touched.push(m.conversation_id.clone());
            let id = m.id.to_string();
            let saved = t
                .messages
                .get(&id)
                .and_then(|old| old.prompt_sources.as_ref());
            unnamed |= saved.is_some_and(|record| Some(record) != m.prompt_sources.as_ref());
            t.messages.insert(id, m);
        }
        for id in touched {
            t.count_messages(&id);
        }
        t.keep_prompt_texts(changes.prompt_texts);
        if unnamed {
            t.sweep_prompt_texts();
        }
        for r in changes.turns {
            t.turns.insert(r.id.clone(), r);
        }
        for k in changes.cards {
            t.cards.insert(k.id.clone(), k);
        }
        for (conv, message) in changes.feedback_removed {
            t.feedback
                .remove(&(conv, crate::feedback::feedback_key(message.as_ref())));
        }
        for f in changes.feedback {
            t.feedback.insert((f.conversation_id.clone(), f.key()), f);
        }
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    async fn added_plugins(&self, slug: &WorkspaceSlug) -> Result<Vec<PluginGrant>, StoreError> {
        let read = lock(&self.tables)
            .added_plugins
            .get(slug)
            .cloned()
            .unwrap_or_default();
        self.knobs.pause().await;
        Ok(read)
    }
    async fn set_added_plugins(
        &self,
        slug: &WorkspaceSlug,
        added: Vec<PluginGrant>,
    ) -> Result<(), StoreError> {
        let mut t = lock(&self.tables);
        t.added_plugins.insert(slug.clone(), added);
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    async fn agent_defaults(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<String, AgentDefault>, StoreError> {
        Ok(lock(&self.tables)
            .agent_defaults
            .iter()
            .filter(|((s, _), _)| s == slug)
            .map(|((_, agent), d)| (agent.clone(), d.clone()))
            .collect())
    }
    async fn set_agent_default(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError> {
        let mut t = lock(&self.tables);
        let key = (slug.clone(), agent.to_owned());
        match default {
            Some(d) => t.agent_defaults.insert(key, d),
            None => t.agent_defaults.remove(&key),
        };
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    async fn general_agent_default(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<Option<AgentDefault>, StoreError> {
        Ok(lock(&self.tables).general_agent_defaults.get(slug).cloned())
    }
    async fn set_general_agent_default(
        &self,
        slug: &WorkspaceSlug,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError> {
        let mut t = lock(&self.tables);
        match default {
            Some(d) => t.general_agent_defaults.insert(slug.clone(), d),
            None => t.general_agent_defaults.remove(slug),
        };
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    async fn prepared_presets(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<crate::presets::PresetId, crate::presets::PresetChange>, StoreError> {
        let read = lock(&self.tables).presets_of(slug);
        self.knobs.pause().await;
        Ok(read)
    }
    async fn change_prepared_presets(
        &self,
        slug: &WorkspaceSlug,
        rows: crate::presets::PresetRows,
    ) -> Result<Vec<crate::presets::PresetId>, StoreError> {
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(lock(&self.tables).change_presets(slug, rows))
    }
    async fn mark_deleted(&self, id: &ConversationId, at: Timestamp) -> Result<(), StoreError> {
        let mut t = lock(&self.tables);
        if t.conversations.contains_key(id) {
            t.deleted.insert(id.clone(), at);
        }
        Ok(())
    }
    async fn unmark_deleted(
        &self,
        id: &ConversationId,
    ) -> Result<Option<Conversation>, StoreError> {
        let mut t = lock(&self.tables);
        if t.deleted.remove(id).is_none() {
            return Ok(None);
        }
        Ok(t.conversations.get(id).cloned())
    }
    async fn deleted_conversations(&self) -> Result<Vec<DeletedConversation>, StoreError> {
        let t = lock(&self.tables);
        let mut out: Vec<_> = t
            .deleted
            .iter()
            .filter_map(|(id, at)| {
                t.conversations.get(id).map(|c| DeletedConversation {
                    conversation: c.clone(),
                    deleted_at: *at,
                })
            })
            .collect();
        out.sort_by_key(|d| d.deleted_at);
        Ok(out)
    }
    async fn purge_conversation(&self, id: &ConversationId) -> Result<(), StoreError> {
        self.knobs.refuse_purge()?;
        let mut t = lock(&self.tables);
        t.deleted.remove(id);
        t.conversations.remove(id);
        t.messages.retain(|_, m| &m.conversation_id != id);
        t.turns.retain(|_, r| &r.conversation_id != id);
        t.cards.retain(|_, k| &k.conversation_id != id);
        t.feedback.retain(|(c, _), _| c != id);
        t.attachments.purge_conversation(id);
        t.sweep_prompt_texts();
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
