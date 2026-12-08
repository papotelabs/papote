//! Fakes of the core's ports, for tests here and in other crates (feature `fakes`).

use crate::agent_default::AgentDefault;
use crate::card::Card;
use crate::conversation::{Conversation, Turn, TurnStatus, Workspace};
use crate::ids::{CardId, ConversationId, IdGen, MessageId, RunId, WorkspaceSlug};
use crate::message::Message;
use crate::plugin::added::PluginGrant;
use crate::plugin::event::PluginEvent;
use crate::plugin::links_changed::LinksChanged;
use crate::store::{ChangeSet, DeletedConversation, Store, StoreError};
use crate::time::{Clock, Timestamp};
use crate::view::{EventSink, PatchOp, Topic};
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
#[path = "fakes_provider.rs"]
mod provider;
#[path = "fakes_workspaces.rs"]
mod workspaces;

pub use provider::{FAKE_PRICE, Script, ScriptedProvider};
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
}

/// Records every published op and every plugin event, in order.
#[derive(Debug, Default)]
pub struct RecordingSink {
    ops: Mutex<Vec<(Topic, PatchOp)>>,
    events: Mutex<Vec<PluginEvent>>,
    activities: Mutex<Vec<crate::plugin::activity::Activity>>,
    links_changed: Mutex<Vec<LinksChanged>>,
    bell: Mutex<Vec<crate::notification::Notification>>,
    reads: Mutex<Vec<crate::notification::NotificationsRead>>,
    settles: Mutex<Vec<crate::notification::NotificationsSettled>>,
    notices: Mutex<Vec<crate::view::Notice>>,
}

impl RecordingSink {
    /// The `linksChanged` relayed so far.
    pub fn links_changed(&self) -> Vec<LinksChanged> {
        lock(&self.links_changed).clone()
    }

    /// The bell's notifications sent so far.
    pub fn notifications(&self) -> Vec<crate::notification::Notification> {
        lock(&self.bell).clone()
    }

    /// The read changes sent so far.
    pub fn reads(&self) -> Vec<crate::notification::NotificationsRead> {
        lock(&self.reads).clone()
    }

    /// The settled cards sent so far.
    pub fn settles(&self) -> Vec<crate::notification::NotificationsSettled> {
        lock(&self.settles).clone()
    }

    /// The notices sent so far.
    pub fn notices(&self) -> Vec<crate::view::Notice> {
        lock(&self.notices).clone()
    }

    /// Everything published so far.
    pub fn ops(&self) -> Vec<(Topic, PatchOp)> {
        lock(&self.ops).clone()
    }

    /// The plugin events relayed so far.
    pub fn events(&self) -> Vec<PluginEvent> {
        lock(&self.events).clone()
    }

    /// The plugin activities reported so far.
    pub fn activities(&self) -> Vec<crate::plugin::activity::Activity> {
        lock(&self.activities).clone()
    }

    /// The text appended to `topic`, joined.
    pub fn appended(&self, topic: &Topic) -> String {
        lock(&self.ops)
            .iter()
            .filter(|(t, _)| t == topic)
            .filter_map(|(_, op)| match op {
                PatchOp::Append { text, .. } => Some(text.as_str()),
                PatchOp::Set { .. } => None,
            })
            .collect()
    }
}

impl EventSink for RecordingSink {
    fn publish(&self, topic: &Topic, ops: Vec<PatchOp>) {
        lock(&self.ops).extend(ops.into_iter().map(|op| (topic.clone(), op)));
    }

    fn plugin_event(&self, event: PluginEvent) {
        lock(&self.events).push(event);
    }

    fn plugin_activity(&self, activity: crate::plugin::activity::Activity) {
        lock(&self.activities).push(activity);
    }

    fn links_changed(&self, event: LinksChanged) {
        lock(&self.links_changed).push(event);
    }

    fn notification(&self, notification: crate::notification::Notification) {
        lock(&self.bell).push(notification);
    }

    fn notifications_read(&self, read: crate::notification::NotificationsRead) {
        lock(&self.reads).push(read);
    }

    fn notifications_settled(&self, settled: crate::notification::NotificationsSettled) {
        lock(&self.settles).push(settled);
    }

    fn notice(&self, notice: crate::view::Notice) {
        lock(&self.notices).push(notice);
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
}

impl Tables {
    /// Not pending deletion.
    fn shown(&self, id: &ConversationId) -> bool {
        !self.deleted.contains_key(id)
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
            .filter(|c| c.workspace.as_ref() == Some(slug) && t.shown(&c.id))
            .cloned()
            .collect())
    }
    async fn all_conversations(&self) -> Result<Vec<Conversation>, StoreError> {
        let t = lock(&self.tables);
        Ok(t.conversations
            .values()
            .filter(|c| t.shown(&c.id))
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
        for c in changes.conversations {
            touched.push(c.id.clone());
            t.conversations.insert(c.id.clone(), c);
        }
        for (conv, m) in changes.messages_removed {
            t.messages.remove(m.as_str());
            touched.push(conv);
        }
        for m in changes.messages {
            touched.push(m.conversation_id.clone());
            t.messages.insert(m.id.to_string(), m);
        }
        for id in touched {
            t.count_messages(&id);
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
        let mut t = lock(&self.tables);
        t.deleted.remove(id);
        t.conversations.remove(id);
        t.messages.retain(|_, m| &m.conversation_id != id);
        t.turns.retain(|_, r| &r.conversation_id != id);
        t.cards.retain(|_, k| &k.conversation_id != id);
        t.feedback.retain(|(c, _), _| c != id);
        t.attachments.purge_conversation(id);
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
