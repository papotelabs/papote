//! The fake [`EventSink`]: it records what the engine publishes, for tests to read back.

use super::lock;
use crate::plugin::event::PluginEvent;
use crate::plugin::links_changed::LinksChanged;
use crate::view::{EventSink, PatchOp, Topic};
use std::sync::Mutex;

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
    dismissals: Mutex<Vec<crate::notification::NotificationsDismissed>>,
    notices: Mutex<Vec<crate::view::Notice>>,
    turns_ended: Mutex<Vec<crate::turn_ended::TurnEnded>>,
    gone: Mutex<Vec<Topic>>,
}

impl RecordingSink {
    /// The topics told gone so far, in order.
    pub fn gone_topics(&self) -> Vec<Topic> {
        lock(&self.gone).clone()
    }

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

    /// The dismissals sent so far.
    pub fn dismissals(&self) -> Vec<crate::notification::NotificationsDismissed> {
        lock(&self.dismissals).clone()
    }

    /// The notices sent so far.
    pub fn notices(&self) -> Vec<crate::view::Notice> {
        lock(&self.notices).clone()
    }

    /// The `turn.ended` events sent so far.
    pub fn turns_ended(&self) -> Vec<crate::turn_ended::TurnEnded> {
        lock(&self.turns_ended).clone()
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

    fn gone(&self, topic: &Topic) {
        lock(&self.gone).push(topic.clone());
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

    fn notifications_dismissed(&self, dismissed: crate::notification::NotificationsDismissed) {
        lock(&self.dismissals).push(dismissed);
    }

    fn notice(&self, notice: crate::view::Notice) {
        lock(&self.notices).push(notice);
    }

    fn turn_ended(&self, ended: crate::turn_ended::TurnEnded) {
        lock(&self.turns_ended).push(ended);
    }
}
