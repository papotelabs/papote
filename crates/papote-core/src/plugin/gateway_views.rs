//! The plugin views open in the shell, which keep their plugin from its idle stop
//! ([`super::super::PluginHost::set_idle_stop`]).
//!
//! The shell says when a view opens and closes (`plugin.viewOpened`, `plugin.viewClosed`). Each
//! is held by an **owner**, the connection that opened it, so that a window closed or a socket
//! dropped without its `viewClosed` releases its views ([`PluginGateway::release_views`]); else
//! a plugin would never stop again until the server does.

use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use std::sync::{Arc, Mutex, MutexGuard};

/// The views open: owner, workspace and plugin, once per view.
pub(super) type OpenViews = Arc<Mutex<Vec<(u64, WorkspaceSlug, String)>>>;

/// Most views one owner may hold at once: a shell opens tens; past this a leak, not a view.
pub const MAX_OPEN_VIEWS: usize = 1_000;

/// Whether `owner` has a view of `plugin` open in `workspace`: what lets its terminal widgets
/// attach (`gateway_terminal.rs`).
pub(super) fn shows(
    views: &OpenViews,
    owner: u64,
    workspace: &WorkspaceSlug,
    plugin: &str,
) -> bool {
    lock(views)
        .iter()
        .any(|(o, w, p)| *o == owner && w == workspace && p == plugin)
}

fn lock(views: &OpenViews) -> MutexGuard<'_, Vec<(u64, WorkspaceSlug, String)>> {
    views.lock().unwrap_or_else(|p| p.into_inner())
}

impl PluginGateway {
    /// A view of `plugin` in `workspace` opened, held by `owner` (a connection's id). Only the
    /// workspace is checked: the plugin is recorded as named, added there or not (a view only
    /// counts as open; it starts nothing). More than [`MAX_OPEN_VIEWS`] for one owner is
    /// refused.
    ///
    /// The check awaits, so a call under way when its connection ends records its view after
    /// [`PluginGateway::release_views`] ran: the server calls that again once the
    /// connection's requests in flight are done, which releases it.
    pub async fn view_opened(
        &self,
        owner: u64,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<(), GatewayError> {
        self.check(workspace).await?;
        {
            let mut views = lock(&self.views);
            if views.iter().filter(|(o, _, _)| *o == owner).count() >= MAX_OPEN_VIEWS {
                return Err(crate::plugin::PluginError::Invalid(format!(
                    "at most {MAX_OPEN_VIEWS} views may be open at once"
                ))
                .into());
            }
            views.push((owner, workspace.clone(), plugin.to_owned()));
        }
        self.host.view_opened(workspace, plugin);
        Ok(())
    }

    /// One view of `plugin` in `workspace` that `owner` opened closed. A close with none open
    /// changes nothing (a close after the owner's views were released).
    pub fn view_closed(&self, owner: u64, workspace: &WorkspaceSlug, plugin: &str) {
        let found = {
            let mut views = lock(&self.views);
            let at = views
                .iter()
                .position(|(o, w, p)| *o == owner && w == workspace && p == plugin);
            at.map(|i| views.swap_remove(i)).is_some()
        };
        if found {
            self.host.view_closed(workspace, plugin);
        }
    }

    /// How many views are open now, over every owner: what keeps plugins from their idle
    /// stop on the shell's side (the server's tests check a closed connection left none).
    pub fn open_views(&self) -> usize {
        lock(&self.views).len()
    }

    /// Closes every view `owner` still holds: its connection ended. Called at the end and
    /// again once the connection's requests in flight finished ([`PluginGateway::view_opened`]).
    pub fn release_views(&self, owner: u64) {
        let gone: Vec<(u64, WorkspaceSlug, String)> = {
            let mut views = lock(&self.views);
            let (gone, kept) = views.drain(..).partition(|(o, _, _)| *o == owner);
            *views = kept;
            gone
        };
        for (_, workspace, plugin) in gone {
            self.host.view_closed(&workspace, &plugin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dev, setup_with};
    use crate::fakes::block_on;
    use serde_json::json;

    #[test]
    fn views_are_counted_per_owner_and_released_with_it() {
        let s = setup_with(vec![
            json!({ "id": "tools", "name": "Tools", "version": "1.0.0",
            "api": 1 }),
        ]);
        block_on(s.gateway.view_opened(1, &dev(), "tools")).unwrap();
        block_on(s.gateway.view_opened(1, &dev(), "tools")).unwrap();
        block_on(s.gateway.view_opened(2, &dev(), "tools")).unwrap();
        assert_eq!(s.plugins.open_views(&dev(), "tools"), 3);
        s.gateway.view_closed(1, &dev(), "tools");
        // A close that matches nothing open changes nothing.
        s.gateway.view_closed(3, &dev(), "tools");
        assert_eq!(s.plugins.open_views(&dev(), "tools"), 2);
        s.gateway.release_views(1);
        assert_eq!(s.plugins.open_views(&dev(), "tools"), 1);
        s.gateway.release_views(2);
        assert_eq!(s.plugins.open_views(&dev(), "tools"), 0);
    }
}
