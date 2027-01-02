//! The bell's sink: every event goes on to the hub as it is, and the bell's own also reach the
//! push service: a new entry is offered to its sender (never waited on), an entry read,
//! settled or dismissed is not pushed if it was not yet. Every entry passes here, whichever kind raised it
//! (a `notify`, a turn, a plugin's notice through [`crate::notifications::NoticeBell`]).

use super::Push;
use papote_core::notification::{
    Notification, NotificationsDismissed, NotificationsRead, NotificationsSettled,
};
use papote_core::plugin::activity::Activity;
use papote_core::plugin::event::PluginEvent;
use papote_core::plugin::links_changed::LinksChanged;
use papote_core::turn_ended::TurnEnded;
use papote_core::view::{EventSink, Notice, PatchOp, Topic};
use std::sync::Arc;

/// Forwards to `inner`, telling `push` of the bell's changes.
pub(crate) struct PushTap {
    inner: Arc<dyn EventSink>,
    push: Push,
}

impl PushTap {
    pub(crate) fn new(inner: Arc<dyn EventSink>, push: Push) -> Self {
        Self { inner, push }
    }
}

impl EventSink for PushTap {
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
        self.inner.notice(notice);
    }

    fn turn_ended(&self, ended: TurnEnded) {
        self.inner.turn_ended(ended);
    }

    fn notification(&self, notification: Notification) {
        // The hub first: the windows hear of it before anything else is done with it.
        self.inner.notification(notification.clone());
        self.push.offer(notification);
    }

    fn notifications_read(&self, read: NotificationsRead) {
        self.push.forget(&read.ids);
        self.inner.notifications_read(read);
    }

    fn notifications_settled(&self, settled: NotificationsSettled) {
        self.push.forget(&settled.ids);
        self.inner.notifications_settled(settled);
    }

    fn notifications_dismissed(&self, dismissed: NotificationsDismissed) {
        // As a read: a push not sent yet for a removed entry is not sent.
        self.push.forget(&dismissed.ids);
        self.inner.notifications_dismissed(dismissed);
    }
}
