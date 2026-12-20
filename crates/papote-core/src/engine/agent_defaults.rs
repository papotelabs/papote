//! Settings › Agents: reading and setting each agent's default provider, model, effort and
//! approval level in a workspace, and the workspace's general default. Applied by [`Engine::create_conversation`]; a conversation already created keeps
//! its own choice whatever the defaults become.

use super::agents::file_choice_in;
use super::{Engine, EngineError};
use crate::agent_default::{AgentDefault, AgentDefaultView, GeneralAgentDefaultView};
use crate::agent_file::FileChoice;
use crate::choice::{ChoiceError, ChoiceOptions};
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::tiers::TierTable;
use crate::view::{PatchOp, Topic};

impl Engine {
    /// Each available agent of workspace `slug`, with its default there and what a new
    /// conversation of it runs on now. The slug must exist.
    pub async fn agent_defaults(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<Vec<AgentDefaultView>, EngineError> {
        self.workspace(slug).await?;
        let mut saved = self.ports.store.agent_defaults(slug).await?;
        let general = self.ports.store.general_agent_default(slug).await?;
        let (agents, options) = self.agent_choices(Some(slug)).await?;
        let tiers = self.ports.providers.tiers();
        let mut rows = Vec::with_capacity(options.agents.len());
        for a in &options.agents {
            let file = file_choice_in(&agents, &a.name);
            rows.push(view(
                &options,
                &tiers,
                &a.name,
                &a.label,
                &file,
                saved.remove(&a.name),
                general.as_ref(),
            )?);
        }
        Ok(rows)
    }

    /// Workspace `slug`'s general agent default, and whether new conversations skip it because
    /// it names a provider or model no longer available. The slug must exist.
    pub async fn general_agent_default(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<GeneralAgentDefaultView, EngineError> {
        self.workspace(slug).await?;
        let saved = self.ports.store.general_agent_default(slug).await?;
        let options = self.choice_options_in(Some(slug)).await?;
        Ok(general_view(&options, saved))
    }

    /// Sets workspace `slug`'s general agent default, or clears it (`None`, or one that sets
    /// nothing). Checked like a conversation's choice: a provider not configured, a model its
    /// provider does not offer, or a model without a provider is [`EngineError::Invalid`], and
    /// nothing is written. Published at `["generalAgentDefault"]` on the workspace's topic
    /// (the whole default, `null` when cleared); the rows of [`Engine::agent_defaults`] follow
    /// it, so the shell lists them again.
    pub async fn set_general_agent_default(
        &self,
        slug: &WorkspaceSlug,
        default: Option<AgentDefault>,
    ) -> Result<GeneralAgentDefaultView, EngineError> {
        let _edit = self.edit_workspace(slug).await;
        self.write_general_agent_default(slug, default).await
    }

    /// [`Engine::set_general_agent_default`] for a caller that already holds the workspace.
    pub(super) async fn write_general_agent_default(
        &self,
        slug: &WorkspaceSlug,
        default: Option<AgentDefault>,
    ) -> Result<GeneralAgentDefaultView, EngineError> {
        self.workspace(slug).await?;
        let options = self.choice_options_in(Some(slug)).await?;
        let default = default.filter(|d| !d.is_empty());
        if let Some(d) = &default {
            options.check_general_default(d)?;
            if let Some(mode) = &d.approval_mode {
                let scope = crate::approval_levels::LevelScope::Workspace(slug.clone());
                self.ensure_level(&scope, mode).await?;
            }
        }
        self.ports
            .store
            .set_general_agent_default(slug, default.clone())
            .await?;
        self.ports.sink.publish(
            &Topic::Workspace(slug.clone()),
            vec![PatchOp::set(path!["generalAgentDefault"], &default)],
        );
        Ok(general_view(&options, default))
    }

    /// Sets agent `agent`'s default in workspace `slug`, or clears it (`None`, or one that
    /// sets nothing). A default is checked like a conversation's choice: an unknown agent, a
    /// provider not configured or a model its provider does not offer is
    /// [`EngineError::Invalid`], and nothing is written. Clearing needs no check beyond the
    /// agent being available or having a default saved, so a default left by an agent gone
    /// since can be removed. Published at `["agentDefaults", agent]` on the workspace's topic.
    ///
    /// Holds the workspace ([`Engine::edit_workspace`]) while it writes, as every writer of
    /// the agent defaults does, so `papote.set_agent_defaults`, which holds it from its read to
    /// its write, never saves over a change made in between.
    pub async fn set_agent_default(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
        default: Option<AgentDefault>,
    ) -> Result<AgentDefaultView, EngineError> {
        let _edit = self.edit_workspace(slug).await;
        self.write_agent_default(slug, agent, default).await
    }

    /// [`Engine::set_agent_default`] for a caller that already holds the workspace.
    pub(super) async fn write_agent_default(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
        default: Option<AgentDefault>,
    ) -> Result<AgentDefaultView, EngineError> {
        self.workspace(slug).await?;
        let (agents, options) = self.agent_choices(Some(slug)).await?;
        let default = default.filter(|d| !d.is_empty());
        let label = options
            .agents
            .iter()
            .find(|a| a.name == agent)
            .map(|a| a.label.clone());
        match &default {
            Some(d) => {
                options.check_default(agent, d)?;
                if let Some(mode) = &d.approval_mode {
                    let scope = crate::approval_levels::LevelScope::Workspace(slug.clone());
                    self.ensure_level(&scope, mode).await?;
                }
            }
            None if label.is_none() => {
                let saved = self.ports.store.agent_defaults(slug).await?;
                if !saved.contains_key(agent) {
                    return Err(ChoiceError::UnknownAgent {
                        agent: agent.to_owned(),
                        available: options
                            .agents
                            .iter()
                            .map(|a| a.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", "),
                    }
                    .into());
                }
            }
            None => {}
        }
        self.ports
            .store
            .set_agent_default(slug, agent, default.clone())
            .await?;
        self.ports.sink.publish(
            &Topic::Workspace(slug.clone()),
            vec![PatchOp::set(path!["agentDefaults", agent], &default)],
        );
        let label = label.unwrap_or_else(|| agent.to_owned());
        let file = file_choice_in(&agents, agent);
        let general = self.ports.store.general_agent_default(slug).await?;
        view(
            &options,
            &self.ports.providers.tiers(),
            agent,
            &label,
            &file,
            default,
            general.as_ref(),
        )
    }
}

/// The general default as `settings.generalAgentDefault` shows it.
fn general_view(options: &ChoiceOptions, saved: Option<AgentDefault>) -> GeneralAgentDefaultView {
    let unavailable = saved
        .as_ref()
        .is_some_and(|d| options.check_general_default(d).is_err());
    GeneralAgentDefaultView {
        default: saved.unwrap_or_default(),
        unavailable,
    }
}

/// One row of Settings › Agents.
fn view(
    options: &ChoiceOptions,
    tiers: &TierTable,
    name: &str,
    label: &str,
    file: &FileChoice,
    default: Option<AgentDefault>,
    general: Option<&AgentDefault>,
) -> Result<AgentDefaultView, EngineError> {
    let resolved = options
        .resolve_default(name, file, default.as_ref(), general, tiers)
        .ok_or(ChoiceError::NoProvider)?;
    Ok(AgentDefaultView {
        name: name.to_owned(),
        label: label.to_owned(),
        default,
        resolved: resolved.choice.into(),
        default_unavailable: resolved.default_unavailable,
        tier: resolved.tier,
        file_tier: file.tier,
    })
}
