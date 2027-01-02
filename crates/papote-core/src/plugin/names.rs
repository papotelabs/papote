//! Name rules of plugins (wiki: Plugin manifest, Names: bare inside, prefixed outside).
//!
//! Inside a plugin names are bare (`roll_dice`); outside they are `<plugin>.<name>`, and on the
//! wire to a model `<plugin>__<name>`, which provider APIs accept (`^[a-zA-Z0-9_-]{1,64}$`).
//! Hence the *proposed* limits: plugin id ≤ 24, tool name ≤ 38, never `__` or `.`.

use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Longest plugin id.
pub const MAX_PLUGIN_ID: usize = 24;
/// Longest tool name, so `<plugin>__<tool>` fits in 64 characters.
pub const MAX_TOOL_NAME: usize = 38;
/// Longest contribution id, card kind or handler name.
pub const MAX_NAME: usize = 64;
/// Ids no plugin may take: the core's (`papote`, and `shell` and `conversation`, the owners of
/// its slots), and `own`, the source of the person's own presets ([`crate::presets::OWN`]): a
/// plugin `own` would give its presets the ids (`own.<entry>`) of the person's own; and `mcp`,
/// the owner of the MCP links' secrets ([`crate::link::LINK_OWNER`]), so no plugin reads them;
/// and `account`, the owner of the connected accounts' tokens and client secrets
/// ([`crate::accounts::ACCOUNT_OWNER`]), likewise; and `workspaces`, the id `papote.guide`
/// answers with Papote's use cases ([`crate::housekeeping::WORKSPACES_GUIDE_ID`]).
pub const RESERVED_IDS: [&str; 7] = [
    "papote",
    "shell",
    "conversation",
    "own",
    "mcp",
    "account",
    "workspaces",
];
/// Prefix of the key a refused manifest is listed under, `folder:<name>` (wiki: Plugin
/// runtime, As built in the MVP: the plugin host). Ids never hold `:`, so such a key can never
/// equal a plugin's id, and a broken folder cannot take a valid plugin's calls.
pub const REFUSED_KEY_PREFIX: &str = "folder:";

/// The key of a refused manifest found in the folder named `folder`.
pub fn refused_key(folder: &str) -> String {
    format!("{REFUSED_KEY_PREFIX}{folder}")
}

/// Lowercase letters, digits, `-`, `_`, never `__`, 1 to `max` characters.
fn bare(kind: &str, text: &str, max: usize) -> Result<(), String> {
    if text.is_empty() || text.len() > max {
        return Err(format!("{kind} {text:?} must be 1 to {max} characters"));
    }
    if !text
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(format!(
            "{kind} {text:?} may hold only lowercase letters, digits, '-' and '_'"
        ));
    }
    if text.contains("__") {
        return Err(format!("{kind} {text:?} must not contain \"__\""));
    }
    Ok(())
}

/// A plugin's id: bare, at most 24 characters, not reserved.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct PluginId(String);

impl PluginId {
    /// Checks the rules.
    pub fn parse(id: &str) -> Result<Self, String> {
        bare("plugin id", id, MAX_PLUGIN_ID)?;
        if RESERVED_IDS.contains(&id) {
            return Err(format!("plugin id {id:?} is reserved for Papote"));
        }
        Ok(Self(id.to_owned()))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for PluginId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// The core's own id as an owner of grants, Activity entries and refusals.
pub const CORE_ID: &str = "papote";

/// Who holds a grant, made a use or was refused: a plugin, or the core itself (`papote`, for
/// its command tool `papote.run_trimmed`). A [`PluginId`] never is `papote` (it is reserved),
/// so the two never mix up; records written before this type existed hold plugin ids, which
/// read back unchanged. On the wire it is the plain id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct GrantOwner(String);

impl GrantOwner {
    /// The core itself.
    pub fn core() -> Self {
        Self(CORE_ID.to_owned())
    }

    /// `papote`, or a valid plugin id.
    pub fn parse(id: &str) -> Result<Self, String> {
        if id == CORE_ID {
            return Ok(Self::core());
        }
        PluginId::parse(id).map(Self::from)
    }

    /// Whether it is the core.
    pub fn is_core(&self) -> bool {
        self.0 == CORE_ID
    }

    /// The plugin it is; `None` for the core.
    pub fn plugin(&self) -> Option<PluginId> {
        (!self.is_core()).then(|| PluginId(self.0.clone()))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<PluginId> for GrantOwner {
    fn from(id: PluginId) -> Self {
        Self(id.0)
    }
}

impl From<&PluginId> for GrantOwner {
    fn from(id: &PluginId) -> Self {
        Self(id.0.clone())
    }
}

impl PartialEq<PluginId> for GrantOwner {
    fn eq(&self, other: &PluginId) -> bool {
        self.0 == other.0
    }
}

impl fmt::Display for GrantOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for GrantOwner {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// A tool's bare name, as the plugin's MCP server lists it.
pub fn check_tool_name(name: &str) -> Result<(), String> {
    bare("tool name", name, MAX_TOOL_NAME)
}

/// A contribution's bare `id` (unique within plugin and slot).
pub fn check_entry_id(id: &str) -> Result<(), String> {
    bare("id", id, MAX_NAME)
}

/// The grammar of a declared secret's id, as the manifest reader says it when it refuses one.
pub const SECRET_ID_RULE: &str =
    "a letter, then letters (either case), digits, '-' or '_', at most 64 characters";

/// A declared secret's id (`permissions.secrets`): an ASCII letter, then ASCII letters of either
/// case, digits, `-` or `_`, 1 to [`MAX_NAME`] characters. Uppercase is allowed so that a
/// `"type": "secret"` setting, whose key must equal the id, can be camelCase as the other
/// setting keys are (`githubToken`); two ids of one plugin that differ only by case are
/// refused by the manifest reader. Every such id is one a `secret:<plugin>/<id>` reference and
/// the store's key can name ([`crate::secret_store::valid_secret_id`] is wider).
pub fn check_secret_id(id: &str) -> Result<(), String> {
    let mut chars = id.chars();
    let ok = id.len() <= MAX_NAME
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(format!("secret id {id:?} must be {SECRET_ID_RULE}"))
    }
}

/// A card kind: lowercase letters, digits, `-`, `_`, `.` (the wiki's example is `wiki.page`).
pub fn check_card_kind(kind: &str) -> Result<(), String> {
    let ok = (1..=MAX_NAME).contains(&kind.len())
        && kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "card kind {kind:?} must be 1 to {MAX_NAME} lowercase letters, digits, '-', '_' or '.'"
        ))
    }
}

/// A handler: the name of a JSON-RPC method on the plugin's backend. Letters, digits, `_`,
/// `.`, starting with a letter. `initialize`, `ping` and every name with `/` (MCP's own
/// methods) are refused, so a view cannot reach the protocol through a handler.
pub fn check_handler(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let ok = name.len() <= MAX_NAME
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if !ok {
        return Err(format!(
            "handler {name:?} must start with a letter and hold only letters, digits, '_' and '.'"
        ));
    }
    if matches!(name, "initialize" | "ping") {
        return Err(format!("handler {name:?} is a protocol method"));
    }
    Ok(())
}

/// A file inside the plugin folder: relative, `/`-separated, no `..`, no empty segment.
pub fn check_relative_path(path: &str) -> Result<(), String> {
    let path = path.strip_prefix("./").unwrap_or(path);
    let bad = path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..");
    if bad {
        Err(format!(
            "path {path:?} must be relative to the plugin folder, '/'-separated, without '..'"
        ))
    } else {
        Ok(())
    }
}

/// A view: a relative path to a JavaScript module (`.js` or `.mjs`).
pub fn check_view_path(path: &str) -> Result<(), String> {
    check_relative_path(path)?;
    if path.ends_with(".js") || path.ends_with(".mjs") {
        Ok(())
    } else {
        Err(format!("view {path:?} must be a .js or .mjs module"))
    }
}

/// An icon: a Lucide name (`dices`) or the path of the plugin's own `.svg`.
pub fn check_icon(icon: &str) -> Result<(), String> {
    if icon.contains('/') || icon.ends_with(".svg") {
        check_relative_path(icon)?;
        if icon.ends_with(".svg") {
            return Ok(());
        }
        return Err(format!("icon {icon:?}: a path must end in .svg"));
    }
    if is_lucide_name(icon) {
        Ok(())
    } else {
        Err(format!(
            "icon {icon:?} must be a Lucide name or a .svg path"
        ))
    }
}

/// Longest Lucide icon name a manifest or an agent file may give.
pub const MAX_ICON_NAME: usize = 64;

/// Whether `name` has a Lucide icon name's shape (`dices`, `layout-dashboard`, `arrow-down-0-1`):
/// lowercase letters or digits in words joined by single `-`, 1 to [`MAX_ICON_NAME`]
/// characters. Only the shape: whether Lucide has the icon is the shell's to know, which draws
/// a placeholder for one it lacks.
pub fn is_lucide_name(name: &str) -> bool {
    name.len() <= MAX_ICON_NAME
        && name.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// `demo` and `roll_dice` → `demo__roll_dice`.
pub fn tool_wire_name(plugin: &PluginId, tool: &str) -> String {
    format!("{plugin}__{tool}")
}

/// A character that changes the direction text is drawn in: the bidi embeddings, overrides
/// and isolates (U+202A–202E, U+2066–2069) and the marks (U+200E, U+200F, U+061C). Text a
/// plugin gives that holds one can read other than it is ("Trojan source"), so every check of
/// a plugin's display text refuses them with this one rule.
pub fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_ids() {
        assert!(PluginId::parse("demo").is_ok());
        assert!(PluginId::parse("my-plugin_2").is_ok());
        for bad in [
            "",
            "Demo",
            "a.b",
            "a__b",
            "papote",
            "shell",
            "conversation",
            "mcp",
        ] {
            assert!(PluginId::parse(bad).is_err(), "{bad}");
        }
        assert!(PluginId::parse(&"a".repeat(25)).is_err());
    }

    #[test]
    fn an_owner_is_a_plugin_or_the_core() {
        let core = GrantOwner::parse("papote").unwrap();
        assert!(core.is_core() && core.plugin().is_none());
        let git = GrantOwner::parse("git").unwrap();
        assert_eq!(git.plugin(), Some(PluginId::parse("git").unwrap()));
        assert_eq!(git, PluginId::parse("git").unwrap());
        for bad in ["shell", "conversation", "A", ""] {
            assert!(GrantOwner::parse(bad).is_err(), "{bad}");
        }
        let read: GrantOwner = serde_json::from_str("\"papote\"").unwrap();
        assert_eq!(read, core);
        assert!(serde_json::from_str::<GrantOwner>("\"shell\"").is_err());
    }

    #[test]
    fn tool_names_fit_the_wire() {
        assert!(check_tool_name(&"t".repeat(MAX_TOOL_NAME)).is_ok());
        assert!(check_tool_name(&"t".repeat(MAX_TOOL_NAME + 1)).is_err());
        let id = PluginId::parse(&"p".repeat(MAX_PLUGIN_ID)).unwrap();
        assert_eq!(tool_wire_name(&id, &"t".repeat(MAX_TOOL_NAME)).len(), 64);
    }

    #[test]
    fn paths_stay_inside() {
        assert!(check_view_path("views/tab.js").is_ok());
        assert!(check_view_path("./views/tab.mjs").is_ok());
        for bad in [
            "../x.js",
            "/x.js",
            "a\\b.js",
            "C:/x.js",
            "a//b.js",
            "views/tab.ts",
        ] {
            assert!(check_view_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn handlers_and_icons() {
        assert!(check_handler("status").is_ok());
        assert!(check_handler("dice.roll").is_ok());
        for bad in ["tools/call", "initialize", "1x", ""] {
            assert!(check_handler(bad).is_err(), "{bad}");
        }
        assert!(check_icon("dices").is_ok());
        assert!(check_icon("icons/die.svg").is_ok());
        assert!(check_icon("Dices").is_err());
        assert!(check_icon("icons/die.png").is_err());
    }

    #[test]
    fn lucide_names_are_dashed_lowercase_words() {
        for good in ["settings", "layout-dashboard", "arrow-down-0-1", "x"] {
            assert!(is_lucide_name(good), "{good}");
        }
        let long = "a".repeat(MAX_ICON_NAME + 1);
        for bad in [
            "",
            "-x",
            "x-",
            "a--b",
            "Settings",
            "lay out",
            "a_b",
            "a.b",
            long.as_str(),
        ] {
            assert!(!is_lucide_name(bad), "{bad}");
        }
        assert!(is_lucide_name(&"a".repeat(MAX_ICON_NAME)));
    }
}
