//! Running a plugin's `shell.command`, `shell.menu` item or `shell.search` provider for the
//! shell. Unlike a view's `call`, the shell names the **entry**, not a handler: the core reads
//! the entry from the plugin's manifest, calls its handler with the params the slot defines,
//! and checks what comes back that the shell will act on (a command's or menu item's `route`,
//! [`super::super::slot_route`]).

use super::super::PluginError;
use super::super::in_force::InForce;
use super::super::manifest::Manifest;
use super::super::slot_route::route_of;
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use serde_json::{Map, Value, json};

/// Longest `locale` tag accepted (BCP 47's practical limit for language-script-region-variant).
pub const MAX_LOCALE: usize = 35;
/// Most results the shell may ask one provider for.
pub const MAX_SEARCH_LIMIT: u32 = 50;

/// What a command's or menu item's handler answered.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotAnswer {
    /// The handler's result, as is.
    pub value: Value,
    /// The address to follow (`/w/<ws>/<tab>/…?…`), checked, when the handler gave a `route`.
    pub route: Option<String>,
}

/// One palette query for one provider, as the shell sends it.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchQuery {
    /// The text typed.
    pub query: String,
    /// Rises with each query; the provider echoes it.
    pub seq: u64,
    /// Results wanted, 1 to [`MAX_SEARCH_LIMIT`].
    pub limit: u32,
    /// The shell's facts (`{ route }`), passed as is.
    pub context: Map<String, Value>,
    /// The person's language, a BCP 47 tag (`fr`, `en-GB`); absent when the shell did not say.
    pub locale: Option<String>,
}

impl PluginGateway {
    /// Runs `command`, a `shell.command` with a `handler`, called with
    /// `{ workspace, command, context }`. A command with a `link` is refused (the shell
    /// follows the link itself).
    pub async fn run_command(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        command: &str,
        context: Map<String, Value>,
    ) -> Result<SlotAnswer, GatewayError> {
        let manifest = self.added_manifest(workspace, plugin).await?;
        let entry = manifest
            .contribute
            .commands
            .iter()
            .find(|c| c.id == command)
            .ok_or_else(|| undeclared(format!("command {command:?} of {plugin}")))?;
        let handler = entry.handler.clone().ok_or_else(|| {
            PluginError::Invalid(format!(
                "command {command:?} of {plugin} opens a link: the shell follows it"
            ))
        })?;
        let args = json!({ "workspace": workspace, "command": command, "context": context });
        self.answer(workspace, &manifest, &handler, args).await
    }

    /// Runs the menu `item`, a `shell.menu` entry with a `handler`, called with
    /// `{ workspace, place, context, item }`. An item that runs a command goes through
    /// [`PluginGateway::run_command`]; a submenu item does nothing itself: both are refused.
    pub async fn run_menu_item(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        item: &str,
        place: &str,
        context: Map<String, Value>,
    ) -> Result<SlotAnswer, GatewayError> {
        let manifest = self.added_manifest(workspace, plugin).await?;
        let entry = manifest
            .contribute
            .menus
            .iter()
            .find(|m| m.id == item)
            .ok_or_else(|| undeclared(format!("menu item {item:?} of {plugin}")))?;
        let Some(handler) = entry.handler.clone() else {
            let why = match &entry.command {
                Some(c) => format!("runs the command {c:?}: run that command"),
                None => "opens a submenu".to_owned(),
            };
            return Err(
                PluginError::Invalid(format!("menu item {item:?} of {plugin} {why}")).into(),
            );
        };
        let args =
            json!({ "workspace": workspace, "place": place, "context": context, "item": item });
        self.answer(workspace, &manifest, &handler, args).await
    }

    /// Asks the `shell.search` `provider` for `q`, called with
    /// `{ workspace, query, seq, limit, context, locale? }`. The answer is the shell's to read.
    pub async fn search(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        provider: &str,
        q: SearchQuery,
    ) -> Result<Value, GatewayError> {
        if !(1..=MAX_SEARCH_LIMIT).contains(&q.limit) {
            return Err(PluginError::Invalid(format!(
                "limit {} is not 1 to {MAX_SEARCH_LIMIT}",
                q.limit
            ))
            .into());
        }
        if let Some(locale) = &q.locale {
            check_locale(locale).map_err(PluginError::Invalid)?;
        }
        let manifest = self.added_manifest(workspace, plugin).await?;
        let entry = manifest
            .contribute
            .search
            .iter()
            .find(|s| s.id == provider)
            .ok_or_else(|| undeclared(format!("search provider {provider:?} of {plugin}")))?;
        let mut args = json!({ "workspace": workspace, "query": q.query, "seq": q.seq,
            "limit": q.limit, "context": q.context });
        if let (Some(locale), Some(obj)) = (q.locale, args.as_object_mut()) {
            obj.insert("locale".into(), Value::String(locale));
        }
        Ok(self
            .host
            .call_handler(workspace, plugin, &entry.handler, args)
            .await?)
    }

    /// Calls `handler` and reads the `route` of its answer.
    async fn answer(
        &self,
        workspace: &WorkspaceSlug,
        manifest: &Manifest,
        handler: &str,
        args: Value,
    ) -> Result<SlotAnswer, GatewayError> {
        let plugin = manifest.id.as_str();
        let value = self
            .host
            .call_handler(workspace, plugin, handler, args)
            .await?;
        let route = route_of(&value, workspace, manifest).map_err(|why| {
            PluginError::Protocol(format!(
                "{plugin} answered a route Papote cannot open: {why}"
            ))
        })?;
        Ok(SlotAnswer { value, route })
    }

    /// The manifest of `plugin`, added to `workspace`.
    async fn added_manifest(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<Manifest, GatewayError> {
        self.check(workspace).await?;
        let found = self.host.found();
        let Some(manifest) = found.get(plugin) else {
            return Err(match found.refused.get(plugin) {
                Some(fault) => PluginError::Unavailable(fault.clone()),
                None => PluginError::not_found(
                    NotFoundReason::UnknownPlugin,
                    format!("plugin {plugin}"),
                ),
            }
            .into());
        };
        let added = self.store.added_plugins(workspace).await?;
        let Some(grant) = added.iter().find(|g| g.plugin.as_str() == plugin) else {
            return Err(PluginError::not_found(
                NotFoundReason::NotAdded,
                format!("plugin {plugin} in {workspace}"),
            )
            .into());
        };
        // A plugin held back (given to another copy) fills no slot: it says why.
        self.host.check_in_force(grant)?;
        Ok(manifest.clone())
    }
}

fn undeclared(what: String) -> PluginError {
    PluginError::not_found(NotFoundReason::Undeclared, what)
}

/// A BCP 47 tag's shape: a 2 to 8 letter language, then `-` and 1 to 8 letters or digits per
/// subtag, at most [`MAX_LOCALE`] characters. Whether the subtags are registered is not checked.
pub fn check_locale(locale: &str) -> Result<(), String> {
    let mut parts = locale.split('-');
    let language = parts.next().unwrap_or_default();
    let ok = locale.len() <= MAX_LOCALE
        && (2..=8).contains(&language.len())
        && language.chars().all(|c| c.is_ascii_alphabetic())
        && parts
            .all(|p| (1..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()));
    if ok {
        Ok(())
    } else {
        Err(format!("locale {locale:?} is not a BCP 47 tag"))
    }
}

#[cfg(test)]
#[path = "gateway_slots_tests.rs"]
mod tests;
