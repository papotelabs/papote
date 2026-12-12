//! The core's notifications (wiki: Core tools and cards › `papote.notify`): `papote.notify` and
//! `papote.request_restart` (dev loop only) show a `notification` card that waits for nobody,
//! within one rate limit; the person's press of its button is recorded on the card.

use super::Engine;
use super::EngineError;
use super::core_tools::failed;
use super::drive::Run;
use super::tools::ToolStep;
use crate::card::{Card, CardAnswer, CardBody, CardOutcome};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::notify::{
    self, NotificationData, NotificationOutcome, NotifyAction, RATE_LIMITED, command_parts,
    parse_notify, take_slot_of,
};
use crate::plugin::added::PluginGrant;
use crate::store::ChangeSet;
use serde_json::Value;

impl Engine {
    /// `papote.notify`: its card, once a command its button names is one the workspace offers.
    pub(super) fn notify(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
        added: &[PluginGrant],
    ) -> ToolStep {
        let data = match parse_notify(input) {
            Ok(data) => data,
            Err(e) => return failed(e),
        };
        if let Some(NotifyAction::Command { command, .. }) = &data.action
            && !self.command_offered(command, added, run.conv.workspace.as_ref())
        {
            return failed(format!("unknown command: {command}"));
        }
        self.show_notification(run, id, data, notify::SHOWN)
    }

    /// Shows a `notification` card answering the call `id` with `result`, within the rate limit
    /// that `papote.notify` and `papote.request_restart` share; the bell entry follows it
    /// ([`Engine::tell_notified`]).
    pub(super) fn show_notification(
        &self,
        run: &Run,
        id: &ToolCallId,
        data: NotificationData,
        result: &str,
    ) -> ToolStep {
        let fits = {
            let mut sent = self.notified.lock().unwrap_or_else(|p| p.into_inner());
            take_slot_of(&mut sent, &run.conv.id, self.ports.clock.now())
        };
        if !fits {
            return failed(RATE_LIMITED);
        }
        let text = notify::fallback(&data);
        let mut card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Notification(data),
            text,
        );
        card.status = None;
        ToolStep::Shown {
            content: result.into(),
            card: Box::new(card),
        }
    }

    /// Whether `<plugin>.<command>` is a `shell.command` of a plugin added to this workspace
    /// whose `when` holds, as far as the core can judge it (wiki: Core tools and cards,
    /// `papote.notify`): `workspaceHas` and `setting` read from the plugin's view in the
    /// workspace, as the shell reads them. `file` (the open file) is a fact of the shell only,
    /// which judges it again when the button is pressed.
    fn command_offered(
        &self,
        command: &str,
        added: &[PluginGrant],
        workspace: Option<&WorkspaceSlug>,
    ) -> bool {
        let Some((plugin, cmd)) = command_parts(command) else {
            return false;
        };
        if !added.iter().any(|g| g.plugin.as_str() == plugin) {
            return false;
        }
        let found = self.ports.plugins.found();
        let Some(entry) = found
            .get(plugin)
            .and_then(|m| m.contribute.commands.iter().find(|c| c.id == cmd))
        else {
            return false;
        };
        self.when_holds(plugin, entry.when.as_ref(), workspace)
    }

    /// Whether a contribution of `plugin` whose condition is `when` shows now in `workspace`, as
    /// far as the core can judge it: `workspaceHas` and `setting` read from the plugin's view in
    /// the workspace, as the shell reads them; `file` and `context` are facts of the shell only
    /// and pass here. No `when` holds; a `when` outside any workspace does not.
    pub(super) fn when_holds(
        &self,
        plugin: &str,
        when: Option<&crate::plugin::when::When>,
        workspace: Option<&WorkspaceSlug>,
    ) -> bool {
        let Some(when) = when else {
            return true;
        };
        let Some(workspace) = workspace else {
            return false;
        };
        let snapshot = self.ports.plugins.snapshot(workspace);
        let view = snapshot.get(plugin);
        let has = |path: &String| view.is_some_and(|v| v.workspace_has.get(path) == Some(&true));
        let value = |key: &String| {
            view.and_then(|v| v.settings.as_ref())
                .and_then(|s| s.values.get(key))
        };
        when.workspace_paths().iter().all(has)
            && when
                .setting
                .iter()
                .flatten()
                .all(|(key, wanted)| value(key) == Some(wanted))
    }

    /// The person pressed a notification's button: the shell ran its link or command, and the
    /// card's outcome becomes `{ pressed: true }`. Pressing again changes nothing. The card
    /// waits for nobody, so the conversation is not held.
    pub(super) async fn press_notification(
        &self,
        mut card: Card,
        answer: &CardAnswer,
    ) -> Result<(), EngineError> {
        let has_button = matches!(
            &card.body,
            CardBody::Notification(NotificationData {
                action: Some(_),
                ..
            })
        );
        if !matches!(answer, CardAnswer::Notification {}) {
            return Err(EngineError::Invalid(
                "this answer does not fit a notification card".into(),
            ));
        }
        if !has_button {
            return Err(EngineError::Invalid(
                "this notification has no button".into(),
            ));
        }
        if card.outcome.is_some() {
            return Ok(());
        }
        card.outcome = Some(CardOutcome::Notification(NotificationOutcome {
            pressed: true,
        }));
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(&card);
        Ok(())
    }
}
