//! The person's bell over the API (wiki: MVP scope): the methods
//! `notifications.list`, `notifications.markRead`, `notifications.markAllRead` and
//! `notifications.dismiss`, and the sink that turns a plugin's `notice` into a bell entry too.
//!
//! What reaches the connections: each new entry as the notification `notification`, each
//! change of read state as `notifications.read`, each `needs-you` whose card settled as
//! `notifications.settled`, each removal as `notifications.dismissed`, all to **every**
//! connection that said
//! `hello`, whatever it watches ([`crate::hub::Hub`]).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::{ConversationId, NotificationId, WorkspaceSlug};
use papote_core::notification::{
    DismissPlace, DismissScope, NewNotification, Notification, NotificationKind, Notifications,
    NotificationsDismissed, NotificationsRead, NotificationsSettled, ReadScope,
};
use papote_core::plugin::activity::Activity;
use papote_core::plugin::event::PluginEvent;
use papote_core::plugin::links_changed::LinksChanged;
use papote_core::store::StoreError;
use papote_core::view::{EventSink, Notice, PatchOp, Topic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use ts_rs::TS;

/// `notifications.list` params: a page of the bell, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct NotificationsListParams {
    /// Only those older than this one: the next page after the oldest one shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub before: Option<NotificationId>,
    /// At most this many: 50 when absent, never more than 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<u32>,
}

/// `notifications.markRead` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct NotificationsMarkReadParams {
    /// The notifications read; those already read or no longer kept are passed over.
    pub ids: Vec<NotificationId>,
}

/// `notifications.markAllRead` params: the entries matching every field given, all of them
/// when none is. `conversation` is what opening a conversation reads: its unread entries the
/// shell has not loaded (past the newest page) included.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct NotificationsMarkAllReadParams {
    /// Only this workspace's; every one, in a workspace or outside any, when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
    /// Only this conversation's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation: Option<ConversationId>,
}

/// `notifications.dismiss` params: the entries to remove for good. Exactly one of `ids`,
/// `conversation` and `through` is given; none or several is refused, so an empty call can
/// never clear the bell: clearing it names the newest entry the person saw (`through`), and an
/// entry raised after it stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct NotificationsDismissParams {
    /// These entries; those no longer kept are passed over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ids: Option<Vec<NotificationId>>,
    /// Every entry of this conversation, read or unread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation: Option<ConversationId>,
    /// Every entry, read or unread, raised no later than this one (ids sort by time): the
    /// newest one the person saw, which need not be kept any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub through: Option<NotificationId>,
    /// Only with `through`: only this workspace's entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
    /// Only with `through`: only the entries outside any workspace. Refused with `workspace`;
    /// `false` when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub outside_workspaces: bool,
}

impl NotificationsDismissParams {
    /// What to remove; why not when the params name nothing, several things, or narrow a
    /// `through` they do not give.
    pub fn scope(self) -> Result<DismissScope, &'static str> {
        let place = match (self.workspace, self.outside_workspaces) {
            (Some(_), true) => return Err("workspace and outsideWorkspaces exclude each other"),
            (Some(w), false) => DismissPlace::Workspace(w),
            (None, true) => DismissPlace::OutsideWorkspaces,
            (None, false) => DismissPlace::Everywhere,
        };
        if self.through.is_none() && place != DismissPlace::Everywhere {
            return Err("workspace and outsideWorkspaces are only taken with through");
        }
        match (self.ids, self.conversation, self.through) {
            (Some(ids), None, None) => Ok(DismissScope::Ids(ids)),
            (None, Some(conversation), None) => Ok(DismissScope::Conversation(conversation)),
            (None, None, Some(through)) => Ok(DismissScope::Through { through, place }),
            (None, None, None) => Err(
                "notifications.dismiss takes one of ids, conversation and through; none was given",
            ),
            _ => Err("notifications.dismiss takes only one of ids, conversation and through"),
        }
    }
}

fn internal(e: StoreError) -> RpcError {
    RpcError::new(codes::INTERNAL, e.to_string())
}

impl App {
    /// `notifications.*` methods; `None` for another method.
    pub(crate) async fn call_notification_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "notifications.list" => self.notifications_list(params).await,
            "notifications.markRead" => self.notifications_mark_read(params).await,
            "notifications.markAllRead" => self.notifications_mark_all_read(params).await,
            "notifications.dismiss" => self.notifications_dismiss(params).await,
            _ => return None,
        })
    }

    async fn notifications_dismiss(&self, params: Value) -> Result<Value, RpcError> {
        let p: NotificationsDismissParams = parse_params(params)?;
        let scope = p
            .scope()
            .map_err(|why| RpcError::new(codes::INVALID_PARAMS, why))?;
        let dismissed = self.notifications.dismiss(&scope).await.map_err(internal)?;
        to_json(&dismissed)
    }

    async fn notifications_list(&self, params: Value) -> Result<Value, RpcError> {
        let p: NotificationsListParams = parse_params(params)?;
        let page = self
            .notifications
            .list(p.before.as_ref(), p.limit)
            .await
            .map_err(internal)?;
        to_json(&page)
    }

    async fn notifications_mark_read(&self, params: Value) -> Result<Value, RpcError> {
        let p: NotificationsMarkReadParams = parse_params(params)?;
        let read: NotificationsRead = self
            .notifications
            .mark_read(&p.ids)
            .await
            .map_err(internal)?;
        to_json(&read)
    }

    async fn notifications_mark_all_read(&self, params: Value) -> Result<Value, RpcError> {
        let p: NotificationsMarkAllReadParams = parse_params(params)?;
        let read = self
            .notifications
            .mark_all_read(&ReadScope {
                workspace: p.workspace,
                conversation: p.conversation,
            })
            .await
            .map_err(internal)?;
        to_json(&read)
    }
}

/// The sink of the refusal desk: every event goes to `inner` (the hub) as it is, and a
/// `notice` also becomes a bell entry of kind `notice`, saved on a task of its own since a
/// sink must not wait (outside a tokio runtime it only reaches the hub).
pub struct NoticeBell {
    inner: Arc<dyn EventSink>,
    bell: Arc<Notifications>,
}

impl NoticeBell {
    /// Forwards to `inner`, keeping notices in `bell`.
    pub fn new(inner: Arc<dyn EventSink>, bell: Arc<Notifications>) -> Self {
        Self { inner, bell }
    }
}

/// The bell entry of a `notice`.
pub fn notice_entry(notice: &Notice) -> NewNotification {
    NewNotification {
        workspace: Some(notice.workspace.clone()),
        body: notice.body.clone(),
        refused: notice.refused.clone(),
        secret_store_locked: notice.secret_store_locked,
        program_missing: notice.program_missing.clone(),
        ..NewNotification::new(NotificationKind::Notice, notice.title.clone())
    }
}

impl EventSink for NoticeBell {
    fn publish(&self, topic: &Topic, ops: Vec<PatchOp>) {
        self.inner.publish(topic, ops);
    }

    fn gone(&self, topic: &Topic) {
        self.inner.gone(topic);
    }

    fn plugin_event(&self, event: PluginEvent) {
        self.inner.plugin_event(event);
    }

    fn plugin_activity(&self, activity: Activity) {
        self.inner.plugin_activity(activity);
    }

    fn links_changed(&self, event: LinksChanged) {
        self.inner.links_changed(event);
    }

    fn notice(&self, notice: Notice) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let (bell, entry) = (self.bell.clone(), notice_entry(&notice));
            runtime.spawn(async move {
                if let Err(e) = bell.raise(entry).await {
                    eprintln!("papote-server: a notice was not kept in the bell: {e}");
                }
            });
        }
        self.inner.notice(notice);
    }

    fn notification(&self, notification: Notification) {
        self.inner.notification(notification);
    }

    fn notifications_read(&self, read: NotificationsRead) {
        self.inner.notifications_read(read);
    }

    fn notifications_settled(&self, settled: NotificationsSettled) {
        self.inner.notifications_settled(settled);
    }

    fn notifications_dismissed(&self, dismissed: NotificationsDismissed) {
        self.inner.notifications_dismissed(dismissed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::fakes::{CountingIds, FakeClock, RecordingSink};
    use papote_core::notification::fake::MemoryNotificationStore;

    #[tokio::test]
    async fn a_notice_reaches_the_hub_and_is_kept_in_the_bell() {
        let hub = Arc::new(RecordingSink::default());
        let store = Arc::new(MemoryNotificationStore::default());
        let bell = Arc::new(Notifications::new(
            store.clone(),
            hub.clone(),
            Arc::new(FakeClock::default()),
            Arc::new(CountingIds::default()),
        ));
        let sink = NoticeBell::new(hub.clone(), bell);
        sink.notice(Notice {
            workspace: WorkspaceSlug::parse("dev").unwrap(),
            title: "Git could not connect to https://h.org".into(),
            body: Some("It is not among its permissions.".into()),
            refused: None,
            secret_store_locked: false,
            program_missing: None,
        });
        // The entry is saved on a task of its own.
        for _ in 0..100 {
            if !hub.notifications().is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
        let sent = hub.notifications();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].kind, NotificationKind::Notice);
        assert_eq!(sent[0].workspace.as_ref().map(|w| w.as_str()), Some("dev"));
        assert_eq!(sent[0].conversation, None);
        assert_eq!(store.all(), sent);
    }

    #[test]
    fn a_notice_entry_keeps_the_actions_the_toast_offered() {
        let missing = papote_core::plugin::missing_program::MissingProgram {
            plugin: papote_core::plugin::names::PluginId::parse("files").unwrap(),
            program: "rg".into(),
            reason: "rg has no usable recorded path".into(),
        };
        let notice = Notice {
            workspace: WorkspaceSlug::parse("dev").unwrap(),
            title: "Files could not run rg".into(),
            body: None,
            refused: None,
            secret_store_locked: true,
            program_missing: Some(missing.clone()),
        };
        let entry = notice_entry(&notice);
        assert!(entry.secret_store_locked);
        assert_eq!(entry.program_missing, Some(missing));
    }
}
