//! `papote.restart_plugin` ([`crate::restart_plugin`]): the plugin is looked up among those
//! added to the workspace, the turn's level judges the act, and the restart goes through the
//! gateway, as the shell's **Reload** does. A call the level asks about is held on the gate's
//! `confirmation` card; once confirmed, every check is made again.
//!
//! No call of the calling turn can be under way in the plugin: a turn, a called agent's
//! included, runs its calls one at a time, so only other conversations' calls, a view's or a
//! status item's are cut, as **Reload** cuts them.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use crate::card::CardBody;
use crate::confirm;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::{Act, Size, State, Verdict};
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::plugin::view::PluginState;
use crate::restart_plugin::{
    RESTART_PLUGIN, RESTART_PLUGIN_ACT, confirmation, denied, no_process, not_added, not_started,
    parse_restart_plugin, restarted,
};
use serde_json::Value;

impl Engine {
    /// `papote.restart_plugin` in the workspace `ws`, judged as [`RESTART_PLUGIN_ACT`] by the
    /// turn's level: Allow restarts at once, Ask shows the gate's card, Deny refuses. Refused
    /// before any card: bad params, a plugin not added there, one with no backend.
    pub(super) async fn restart_plugin_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let (plugin, before) = match self.restart_target(ws, input).await {
            Ok(target) => target,
            Err(e) => return ToolStep::error(e),
        };
        let native = self.has_native_backend(ws, &plugin).await;
        match self.restart_verdict(run, native).state {
            State::Deny => ToolStep::error(denied(&plugin)),
            State::Allow => self.restart_plugin(run, ws, &plugin, before, false).await,
            State::Ask => {
                let data = confirmation(&plugin, before);
                let text = confirm::fallback(&data);
                let card = self.new_card(
                    &run.turn,
                    Some(id.clone()),
                    CardBody::Confirmation(data),
                    text,
                );
                ToolStep::Show(Box::new(card))
            }
        }
    }

    /// Runs a `papote.restart_plugin` call the person confirmed on the gate's card. The checks
    /// are made again: the plugin may have been removed, or have stopped, while the card waited.
    pub(super) async fn apply_restart_plugin_call(&self, run: &Run, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return ToolStep::error(format!("unknown tool: {RESTART_PLUGIN}"));
        };
        match self.restart_target(ws, input).await {
            Ok((plugin, before)) => self.restart_plugin(run, ws, &plugin, before, true).await,
            Err(e) => ToolStep::error(e),
        }
    }

    /// The plugin a call names, as the workspace's record of added plugins holds it, and the
    /// state of its process now; the error is the result text.
    async fn restart_target(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<(PluginId, Option<PluginState>), String> {
        let asked = parse_restart_plugin(input)?;
        let added = self
            .ports
            .store
            .added_plugins(ws)
            .await
            .map_err(|e| e.to_string())?;
        let Some(grant) = added.iter().find(|g| g.plugin.as_str() == asked) else {
            let ids: Vec<PluginId> = added.into_iter().map(|g| g.plugin).collect();
            return Err(not_added(&asked, &ids));
        };
        // A plugin held back (given to another copy) is not started again: it says why.
        if let Some(why) = crate::plugin::in_force::InForce::held_back(&*self.ports.plugins, grant)
        {
            return Err(format!(
                "{} is held back in this workspace: {why}",
                grant.plugin
            ));
        }
        let plugin = grant.plugin.clone();
        let before = self.plugin_state(ws, &plugin);
        if before == Some(PluginState::NoBackend) {
            return Err(no_process(&plugin));
        }
        Ok((plugin, before))
    }

    /// What `run`'s level says about the restart act. A restart of a plugin with a native
    /// backend starts a program that runs as the person with no sandbox, so it is large
    /// whatever the table says; any other restart is sized by the table (small unless the
    /// person adds a row). A large one only Everything else allows asks on every level that
    /// asks at all, as any large core tool does ([`Engine::large_needs_card`]).
    fn restart_verdict(&self, run: &Run, native: bool) -> Verdict {
        let Ok(act) = Act::parse(RESTART_PLUGIN_ACT) else {
            return self.judge(run, RESTART_PLUGIN_ACT);
        };
        let here = run.level_here();
        let mut size = run.sizes.size_of(act.item());
        if native {
            size = size.max(Size::Large);
        }
        let verdict = here.level.decide_item(act.item(), &here.always_deny, size);
        if self.large_needs_card(run, &verdict, size) {
            Verdict {
                state: State::Ask,
                ..verdict
            }
        } else {
            verdict
        }
    }

    /// Whether `plugin`, as the workspace's record holds it, has a native backend. A record
    /// that cannot be read counts as native: the stricter size.
    async fn has_native_backend(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> bool {
        match self.ports.store.added_plugins(ws).await {
            Ok(added) => added
                .iter()
                .find(|g| g.plugin == *plugin)
                .is_none_or(|g| g.backend == BackendKind::Native),
            Err(_) => true,
        }
    }

    /// The state of `plugin`'s process in `ws`, as the host shows it now; `None` when its
    /// snapshot does not list the plugin.
    fn plugin_state(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<PluginState> {
        self.ports
            .plugins
            .snapshot(ws)
            .get(plugin.as_str())
            .map(|view| view.state)
    }

    /// Restarts `plugin` through the gateway and words the result: that it started again, or
    /// the start failure **Reload** would report. A restart grants nothing: when the plugin's
    /// manifest asks for more than its grant here, the result ends with each such item and
    /// how it is granted at `run`'s level ([`Engine::gaps_note`]).
    async fn restart_plugin(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        before: Option<PluginState>,
        asked: bool,
    ) -> ToolStep {
        match self.gateway.restart(ws, plugin.as_str()).await {
            Ok(()) => {
                let after = self.plugin_state(ws, plugin);
                let mut text = restarted(plugin, before, after, asked);
                if let Some(note) = self.gaps_note(run, ws, plugin.as_str()).await {
                    text.push('\n');
                    text.push_str(&note);
                }
                ToolStep::ok(text)
            }
            Err(e) => ToolStep::error(not_started(plugin, before, &e.to_string())),
        }
    }
}
