//! Which view may attach a terminal widget to a plugin's sessions (wiki: Terminal widget, Where
//! the bytes live; Terminal plugin, step 9 of the build order).
//!
//! The shell names the workspace, the plugin and the view from where it mounted the
//! `ui-terminal` node, never from a prop, as it names the view of a `plugin.call`. The rules:
//!
//! - the plugin is added to the workspace, and its grant there holds `permissions.host:
//!   ["terminal"]` (the grant its backend's `terminal.*` requests need);
//! - the view is one its manifest declares (else `-32602`, as `plugin.call` answers);
//! - the **connection** asking shows a view of that plugin in that workspace: it opened one
//!   (`plugin.viewOpened`) and has not closed it. A connection that shows none of the plugin's
//!   views has no widget of it either.
//!
//! The session itself must be that plugin's in that workspace; the server checks it when it
//! looks the session up, in the plugin's own registry. A view does not need `actsForPerson`:
//! a Dashboard panel lent by the plugin shows its sessions too, and what the person types goes
//! through the seat, which the core records as the person's.

use super::{GatewayError, PluginGateway, views};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::plugin::host::HostCapability;
use crate::plugin::view_ref::ViewRef;

/// What [`may_attach`] judges, as the server reads it at the attach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachFacts {
    /// The plugin is added to the workspace.
    pub added: bool,
    /// Its grant there holds `terminal`.
    pub granted: bool,
    /// `Err` (why) when the manifest declares no such view, or the plugin is not found.
    pub declared: Result<(), String>,
    /// The connection asking has a view of the plugin open in the workspace.
    pub shown: bool,
}

/// Why a widget may not attach, by the JSON-RPC error it becomes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AttachRefusal {
    /// A view the manifest does not declare: `-32602`, as `plugin.call` answers.
    #[error("{0}")]
    Invalid(String),
    /// The plugin is not added to the workspace: `-32001`, reason `not-added`.
    #[error("{1}")]
    NotFound(NotFoundReason, String),
    /// Not this view's to show: no grant, or no view of the plugin open on this connection.
    /// `-32001`, as a session of another plugin is (the wire does not tell them apart).
    #[error("{0}")]
    NotYours(String),
}

/// Whether `view` of `plugin` in `workspace` may attach a widget to the plugin's sessions.
pub fn may_attach(
    workspace: &WorkspaceSlug,
    plugin: &str,
    view: &ViewRef,
    facts: &AttachFacts,
) -> Result<(), AttachRefusal> {
    if !facts.added {
        return Err(AttachRefusal::NotFound(
            NotFoundReason::NotAdded,
            format!("plugin {plugin} is not added to workspace {workspace}"),
        ));
    }
    facts
        .declared
        .clone()
        .map_err(|why| AttachRefusal::Invalid(format!("plugin {plugin}: {why}")))?;
    if !facts.granted {
        return Err(AttachRefusal::NotYours(format!(
            "plugin {plugin} is not granted the terminal (permissions.host: [\"terminal\"]) in \
             workspace {workspace}, so its views show no terminal"
        )));
    }
    if !facts.shown {
        return Err(AttachRefusal::NotYours(format!(
            "this window shows no view of plugin {plugin} in workspace {workspace}, so {view} \
             may not attach to its terminals"
        )));
    }
    Ok(())
}

impl PluginGateway {
    /// Whether the connection `owner`, showing `view` of `plugin` in `workspace`, may attach a
    /// terminal widget to the plugin's sessions there ([`may_attach`]). The outer error is the
    /// store's, or a workspace that does not exist.
    pub async fn may_attach_terminal(
        &self,
        owner: u64,
        workspace: &WorkspaceSlug,
        plugin: &str,
        view: &ViewRef,
    ) -> Result<Result<(), AttachRefusal>, GatewayError> {
        self.check(workspace).await?;
        // A plugin held back (given to another copy) attaches no terminal.
        let grant = (self.added_in_force(workspace).await?.into_iter())
            .find(|g| g.plugin.as_str() == plugin);
        let declared = match self.host.found().get(plugin) {
            Some(manifest) => manifest.contribute.acts_for_person(view).map(|_| ()),
            None => Err(format!("plugin {plugin} is not found")),
        };
        let facts = AttachFacts {
            added: grant.is_some(),
            granted: grant.is_some_and(|g| g.permissions.host.contains(&HostCapability::Terminal)),
            declared,
            shown: views::shows(&self.views, owner, workspace, plugin),
        };
        Ok(may_attach(workspace, plugin, view, &facts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> AttachFacts {
        AttachFacts {
            added: true,
            granted: true,
            declared: Ok(()),
            shown: true,
        }
    }

    fn judge(facts: &AttachFacts) -> Result<(), AttachRefusal> {
        let ws = WorkspaceSlug::parse("dev").expect("slug");
        let view = ViewRef::parse("shell.tab:terminal").expect("view");
        may_attach(&ws, "terminal", &view, facts)
    }

    #[test]
    fn an_added_granted_declared_and_shown_view_may_attach() {
        assert_eq!(judge(&facts()), Ok(()));
    }

    #[test]
    fn each_missing_fact_is_refused_with_its_code() {
        let not_added = judge(&AttachFacts {
            added: false,
            ..facts()
        });
        assert!(matches!(
            not_added,
            Err(AttachRefusal::NotFound(NotFoundReason::NotAdded, _))
        ));
        let undeclared = judge(&AttachFacts {
            declared: Err("no view shell.tab:x".into()),
            ..facts()
        });
        assert!(matches!(undeclared, Err(AttachRefusal::Invalid(_))));
        let ungranted = judge(&AttachFacts {
            granted: false,
            ..facts()
        });
        assert!(matches!(ungranted, Err(AttachRefusal::NotYours(m)) if m.contains("granted")));
        let unseen = judge(&AttachFacts {
            shown: false,
            ..facts()
        });
        assert!(matches!(unseen, Err(AttachRefusal::NotYours(m)) if m.contains("shows no view")));
    }
}
