//! `when`: the small structured condition of a contribution (wiki: Plugin manifest, `when`).
//!
//! Known facts, all ANDed, no expression strings. **The shell evaluates it**: `file` (the open
//! file) and `context` (the item a menu opened on) are facts only the shell has, and the wiki
//! gives `setting` to the shell too (Plugin manifest, Stored values). The one fact the shell
//! cannot learn, whether a path exists in the workspace folder, the core supplies with the
//! plugin's view (`PluginView::workspace_has`), from [`When::workspace_paths`].

use super::names::check_relative_path;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// `when`: known facts, all ANDed. Passed to the shell as written; the shell evaluates it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct When {
    /// The open file matches this glob.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<String>,
    /// Every listed path exists in the workspace: relative to its folder, `/`-separated; a
    /// trailing `/` asks for a folder. The core says which exist (`PluginView::workspaceHas`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace_has: Option<Vec<String>>,
    /// Each named setting of this plugin has that value. Every key must be declared in the
    /// manifest's `settings`. The shell compares each with the plugin's `settings.values` in
    /// its view (JSON equality); a key with no value there makes the fact false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "Record<string, unknown>")]
    pub setting: Option<BTreeMap<String, Value>>,
    /// `shell.menu` only: each named fact of the item the menu opened on matches (a string is
    /// a glob, a boolean must be equal). Refused on every other slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub context: Option<BTreeMap<String, ContextFact>>,
}

/// One fact of `when.context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum ContextFact {
    /// The fact must equal this boolean (`"dir": false`).
    Flag(bool),
    /// The fact, a string, must match this glob (`"path"` against `src/**` or `*.rs`).
    Glob(String),
}

impl When {
    /// The paths `workspaceHas` names; empty when it has none.
    pub fn workspace_paths(&self) -> &[String] {
        self.workspace_has.as_deref().unwrap_or_default()
    }

    /// The settings `setting` names.
    pub fn setting_keys(&self) -> impl Iterator<Item = &str> {
        self.setting
            .iter()
            .flat_map(|s| s.keys().map(String::as_str))
    }

    /// Checks the shape: not empty, no empty glob or name, workspace paths inside the folder,
    /// `context` only where `menu` allows it.
    pub(super) fn check(&self, menu: bool) -> Result<(), String> {
        let empty = self.file.is_none()
            && self.workspace_has.is_none()
            && self.setting.is_none()
            && self.context.is_none();
        if empty {
            return Err("`when` is empty".into());
        }
        if self.file.as_deref().is_some_and(|f| f.trim().is_empty()) {
            return Err("`when.file` is empty".into());
        }
        if let Some(paths) = &self.workspace_has {
            if paths.is_empty() {
                return Err("`when.workspaceHas` is empty".into());
            }
            for p in paths {
                check_relative_path(p.strip_suffix('/').unwrap_or(p))
                    .map_err(|e| format!("`when.workspaceHas`: {e}"))?;
            }
        }
        if self.setting.as_ref().is_some_and(BTreeMap::is_empty) {
            return Err("`when.setting` is empty".into());
        }
        match &self.context {
            Some(_) if !menu => Err("`when.context` is for `shell.menu` only".into()),
            Some(c) if c.is_empty() => Err("`when.context` is empty".into()),
            Some(c) => match c.iter().find(|(k, v)| {
                k.trim().is_empty() || matches!(v, ContextFact::Glob(g) if g.trim().is_empty())
            }) {
                Some((k, _)) => Err(format!("`when.context`: {k:?} has an empty name or glob")),
                None => Ok(()),
            },
            None => Ok(()),
        }
    }
}

/// Checks an optional `when` (`menu`: the entry is a `shell.menu` item, which may use
/// `context`).
pub(super) fn check_when(when: Option<&When>, menu: bool) -> Result<(), String> {
    when.map_or(Ok(()), |w| w.check(menu))
}
