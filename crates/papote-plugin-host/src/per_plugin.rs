//! One `Arc<T>` per workspace and plugin, made on first use: the terminals' session registries
//! ([`crate::terminal_link::Terminals`]) and the tables of runs ([`crate::run_link::RunTables`])
//! are each one of these. A held value is compared by identity ([`PerPlugin::is_current`]), so
//! something that finished after its plugin was removed knows to end what it started.

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};

type Key = (WorkspaceSlug, PluginId);

/// The values of every workspace and plugin.
pub(crate) struct PerPlugin<T>(Mutex<HashMap<Key, Arc<T>>>);

impl<T> Default for PerPlugin<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T> PerPlugin<T> {
    fn lock(&self) -> MutexGuard<'_, HashMap<Key, Arc<T>>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The value of `plugin` in `ws`, made with `make` on first use.
    pub(crate) fn get_or(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        make: impl FnOnce() -> T,
    ) -> Arc<T> {
        self.lock()
            .entry((ws.clone(), plugin.clone()))
            .or_insert_with(|| Arc::new(make()))
            .clone()
    }

    /// The value of `plugin` in `ws`, when it has one. Never makes one.
    pub(crate) fn existing(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<Arc<T>> {
        self.lock().get(&(ws.clone(), plugin.clone())).cloned()
    }

    /// Whether `held` is still the value of `plugin` in `ws`.
    pub(crate) fn is_current(&self, ws: &WorkspaceSlug, plugin: &PluginId, held: &Arc<T>) -> bool {
        self.lock()
            .get(&(ws.clone(), plugin.clone()))
            .is_some_and(|now| Arc::ptr_eq(now, held))
    }

    /// The values of every plugin in `ws`, with their plugin. Never makes one.
    pub(crate) fn of_workspace(&self, ws: &WorkspaceSlug) -> Vec<(PluginId, Arc<T>)> {
        self.lock()
            .iter()
            .filter(|((w, _), _)| w == ws)
            .map(|((_, plugin), value)| (plugin.clone(), value.clone()))
            .collect()
    }

    /// Takes the value of `plugin` in `ws` out, for its caller to end.
    pub(crate) fn take(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<Arc<T>> {
        self.lock().remove(&(ws.clone(), plugin.clone()))
    }

    /// Takes every value out, for its caller to end.
    pub(crate) fn take_all(&self) -> Vec<Arc<T>> {
        self.lock().drain().map(|(_, v)| v).collect()
    }

    /// Runs `end(ws, plugin)` as [`end_soon`] does, only when `plugin` has a value in `ws`:
    /// without one, nothing can have started there.
    pub(crate) fn end_soon<Fut>(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        end: impl FnOnce(WorkspaceSlug, PluginId) -> Fut,
    ) where
        Fut: Future<Output = ()> + Send + 'static,
    {
        if self.existing(ws, plugin).is_some() {
            end_soon(end(ws.clone(), plugin.clone()));
        }
    }
}

/// Ends each of `all` with `end`, all at once, and waits for every one.
pub(crate) async fn end_each<T, F, Fut>(all: Vec<Arc<T>>, end: F)
where
    F: Fn(Arc<T>) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut ends = tokio::task::JoinSet::new();
    for value in all {
        ends.spawn(end(value));
    }
    while ends.join_next().await.is_some() {}
}

/// Runs `end` on the caller's runtime, not waited for: the host's list of added plugins
/// changes in a function that does not wait. Nothing without a runtime, where nothing can have
/// started.
pub(crate) fn end_soon(end: impl Future<Output = ()> + Send + 'static) {
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(end);
    }
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_value_is_made_once_and_is_current_until_taken() {
        let all = PerPlugin::<u32>::default();
        let (ws, plugin) = (
            WorkspaceSlug::parse("dev").unwrap(),
            PluginId::parse("p").unwrap(),
        );
        assert!(all.existing(&ws, &plugin).is_none());
        let first = all.get_or(&ws, &plugin, || 1);
        let again = all.get_or(&ws, &plugin, || 2);
        assert!(Arc::ptr_eq(&first, &again));
        assert!(all.is_current(&ws, &plugin, &first));
        assert!(all.take(&ws, &plugin).is_some());
        assert!(!all.is_current(&ws, &plugin, &first));
        let made = all.get_or(&ws, &plugin, || 3);
        assert_eq!(*made, 3);
        let other = WorkspaceSlug::parse("other").unwrap();
        all.get_or(&other, &plugin, || 4);
        let mine = all.of_workspace(&ws);
        assert_eq!(mine.len(), 1);
        assert_eq!((&mine[0].0, *mine[0].1), (&plugin, 3));
        all.take(&other, &plugin);
        assert_eq!(all.take_all().len(), 1);
        assert!(all.existing(&ws, &plugin).is_none());
    }

    #[tokio::test]
    async fn ending_soon_runs_only_where_a_value_exists() {
        let all = PerPlugin::<u32>::default();
        let (ws, plugin) = (
            WorkspaceSlug::parse("dev").unwrap(),
            PluginId::parse("p").unwrap(),
        );
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let ended = |tx: tokio::sync::mpsc::UnboundedSender<(WorkspaceSlug, PluginId)>| {
            move |ws, plugin| async move {
                tx.send((ws, plugin)).unwrap();
            }
        };
        all.end_soon(&ws, &plugin, ended(tx.clone()));
        assert!(rx.try_recv().is_err(), "no value: nothing ends");
        all.get_or(&ws, &plugin, || 1);
        all.end_soon(&ws, &plugin, ended(tx));
        assert_eq!(rx.recv().await, Some((ws, plugin)));
    }
}
