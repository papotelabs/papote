//! The gateway's load at start and its **Add** ([`PluginGateway::add_plan`],
//! [`PluginGateway::add`]): each grant records the copy of its plugin it was given to
//! ([`PluginGrant::place`]), the one the person was shown. A child of [`super`].

use super::super::added::{AddPlan, ChangeRefusal, PluginGrant, PluginRef, plan_add};
use super::super::grant_place::{GrantPlace, GrantedPlaces};
use super::{GatewayError, PluginError, PluginGateway};
use crate::ids::WorkspaceSlug;
use std::path::PathBuf;

impl PluginGateway {
    /// Tells the host what is added to each workspace, and its folder, from the store. Called
    /// once at start, before serving: until then the host has nothing added anywhere. The
    /// records are read as they are, but for two completions made once per grant:
    ///
    /// - a grant saved by an earlier Papote, which records no copy ([`PluginGrant::place`]
    ///   `None`), is given the place of the copy of its plugin found now (refused at this
    ///   start included: a plugin left out by this Papote's range is still where it was), or
    ///   [`GrantPlace::Unknown`] when none is: an upgrade never stops a plugin that ran;
    /// - a grant saved before updates were pinned, whose plugin's files an older Papote
    ///   updated: those are accepted once ([`PluginGateway::accept_earlier_updates`]).
    ///
    /// Each workspace is saved when it changed, then told to the host. A store failure of one
    /// workspace is answered once the others are loaded: its grants are told to the host as
    /// completed for this run, and the store keeps them as they were, to be completed again at
    /// the next start.
    pub async fn load(&self) -> Result<(), GatewayError> {
        let mut failed = None;
        for workspace in self.store.workspaces().await? {
            let slug = &workspace.slug;
            let mut added = match self.store.added_plugins(slug).await {
                Ok(added) => added,
                Err(e) => {
                    failed = failed.or(Some(e.into()));
                    continue;
                }
            };
            let placed = self.place_earlier_grants(&mut added);
            let accepted = self.accept_earlier_updates(&mut added).await;
            if (placed || accepted)
                && let Err(e) = self.store.set_added_plugins(slug, added.clone()).await
            {
                failed = failed.or(Some(e.into()));
            }
            self.host
                .set_workspace_folder(slug, workspace.folder.as_ref().map(PathBuf::from));
            self.host
                .set_idle_stop(slug, workspace.settings.plugin_idle_stop());
            self.host.set_added(slug, added);
        }
        failed.map_or(Ok(()), Err)
    }

    /// Gives each grant of `added` that records no copy yet the place of the copy of its
    /// plugin found now, or [`GrantPlace::Unknown`]. Returns whether one was given.
    fn place_earlier_grants(&self, added: &mut [PluginGrant]) -> bool {
        let mut placed = false;
        for grant in added.iter_mut().filter(|g| g.place.is_none()) {
            let now = self.host.place_of(grant.plugin.as_str());
            grant.place = Some(now.unwrap_or(GrantPlace::Unknown));
            placed = true;
        }
        placed
    }

    /// The copies every workspace's grants were given to, by plugin id: what a new source's id
    /// must not be, since a grant given to a copy installed from a source fits a copy installed
    /// from any source of that id ([`super::super::grant_place::fits`]). A store failure fails
    /// it, rather than answer a list that may miss the grant at stake.
    pub async fn granted_places(&self) -> Result<GrantedPlaces, GatewayError> {
        let mut places = GrantedPlaces::new();
        for workspace in self.store.workspaces().await? {
            for grant in self.store.added_plugins(&workspace.slug).await? {
                let id = grant.plugin.to_string();
                places.entry(id).or_default().extend(grant.place);
            }
        }
        Ok(places)
    }

    /// What adding `plugin` would add, with everything each would be granted, and the digest
    /// of its backend and the place of the copy the person is shown; nothing changes.
    pub async fn add_plan(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<AddPlan, GatewayError> {
        self.check(workspace).await?;
        let added = self.store.added_plugins(workspace).await?;
        let found = self.host.found();
        let plan = plan_add(&found, &added, plugin)?;
        let mut shown = AddPlan::of(&plan, &self.host.place(Some(workspace)));
        for (planned, m) in shown.plugins.iter_mut().zip(&plan) {
            let requirements = super::super::added::program_requirements(&m.permissions);
            planned.program_checks = self.check_programs(&requirements).await;
        }
        self.pin_components(&mut shown, &plan).await;
        Ok(shown)
    }

    /// Adds `plugin` to the workspace, with the plugins its `requires` needs that are not
    /// there yet, granting each the permissions its manifest asks for. Returns the ids added,
    /// requirements first. The plugins start on demand.
    ///
    /// `shown` is the plan the person confirmed ([`PluginGateway::add_plan`], or an
    /// add-plugin card's): unless what adding would add and grant now is exactly it (the
    /// plugins, their order, id, name, version, description and permissions), the add is
    /// refused with [`ChangeRefusal::Changed`], so one **Add** never grants more than the
    /// person saw. So it is when the plan pinned a backend digest or a copy's place and the
    /// copy found now is another. Each grant records the place of the copy added
    /// ([`PluginGrant::place`]). There is no add without a plan.
    pub async fn add(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        shown: &AddPlan,
    ) -> Result<Vec<String>, GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let found = self.host.found();
        let plan = plan_add(&found, &added, plugin)?;
        if !shown.same_grants(&AddPlan::of(&plan, &self.host.place(Some(workspace)))) {
            return Err(ChangeRefusal::Changed(PluginRef::of(&found, plugin)).into());
        }
        let now = self.clock.now();
        let ids = plan.iter().map(|m| m.id.to_string()).collect();
        for m in &plan {
            let mut grant = PluginGrant::of(m, now);
            let planned = shown.plugins.iter().find(|p| p.id == m.id.as_str());
            // What the person left unticked is not granted, and not asked again by an update or
            // a start (dismissed); it must be something it requested.
            let declined = planned.map_or(&[][..], |p| p.declined.as_slice());
            let mut left = Vec::new();
            for text in declined {
                let item = crate::permission_items::Item::parse(text)
                    .map_err(|e| PluginError::Invalid(format!("declined {text}: {e}")))?;
                // An account request is never granted at add: declining it changes nothing.
                let account =
                    item.is_account_request() && m.requests.iter().any(|r| r.item == item);
                if !account && !grant.remove_granted(&item) {
                    return Err(PluginError::Invalid(format!(
                        "{} does not request {text}: it cannot be left unticked",
                        m.id
                    ))
                    .into());
                }
                if !account {
                    left.push(item);
                }
            }
            grant.dismiss(left);
            // The copy the person was shown, or the add is refused: another one took its id.
            grant.place = self.host.place_of(m.id.as_str());
            if let Some(shown_place) = planned.and_then(|p| p.place.as_ref())
                && grant.place.as_ref() != Some(shown_place)
            {
                return Err(ChangeRefusal::Changed(PluginRef::of(&found, m.id.as_str())).into());
            }
            self.record_programs(&mut grant).await;
            let pinned = planned.and_then(|p| p.component_sha256.as_deref());
            self.record_component(m, &mut grant, pinned).await?;
            added.push(grant);
        }
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.publish_entry(workspace).await;
        Ok(ids)
    }
}
