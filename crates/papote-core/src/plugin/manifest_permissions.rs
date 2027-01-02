//! The manifest's `permissions` and `tools` keys (wiki: Permissions and approval levels › 3,
//! Manifest): `permissions` is a list of items the plugin requests, `tools` a map of its tools
//! to their size. The older shapes, an object of `files`, `programs`, `network`… and a list of
//! tool names with a `confirm` map, are still read and converted, each with a warning on the
//! details page.

use super::ConfirmReason;
use crate::permission_items::request::{Request, block_of, read, requests_of};
use crate::permission_items::{Kind, Size};
use crate::plugin::names::check_tool_name;
use crate::plugin::permissions::{Permissions, ToolHome};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The separate `programs` key: how to run a program, not what is allowed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawPrograms {
    /// The person's tool folders a program is given, by program name.
    #[serde(default)]
    homes: BTreeMap<String, Vec<ToolHome>>,
}

/// One tool of the `tools` map.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTool {
    #[serde(default)]
    size: Option<Size>,
    /// Essential: its definition is sent at the start of a request even to an agent whose
    /// `upfrontTools` does not name it ([`crate::agent_file::mark_deferred`]).
    #[serde(default)]
    upfront: bool,
}

/// The `tools` key as written, in the order written: a list of names (the older form) or a map
/// of names to [`RawTool`]. Read in order, since the add card lists the tools as the plugin does.
#[derive(Debug, Default)]
pub(super) struct RawTools(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for RawTools {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = RawTools;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a map of tools, or a list of tool names")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<RawTools, A::Error> {
                let mut out = Vec::new();
                while let Some((name, entry)) = map.next_entry::<String, Value>()? {
                    out.push((name, entry));
                }
                Ok(RawTools(out))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<RawTools, A::Error> {
                let mut out = Vec::new();
                while let Some(name) = seq.next_element::<String>()? {
                    out.push((name, Value::Null));
                }
                Ok(RawTools(out))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// What the manifest requests, as the block the sandbox and the cards read and as requests.
///
/// # Errors
/// The first fault, as a sentence naming the key.
pub(super) fn read_permissions(
    plugin: &str,
    value: Value,
    programs: Option<RawPrograms>,
    warnings: &mut Vec<String>,
) -> Result<(Permissions, Vec<Request>), String> {
    match value {
        Value::Null => {
            let homes = programs.map(|p| p.homes);
            if homes.as_ref().is_some_and(|h| !h.is_empty()) {
                return Err("programs.homes names a program `permissions` does not request".into());
            }
            Ok((Permissions::default(), Vec::new()))
        }
        Value::Array(list) => {
            let requests = read(plugin, &list)?;
            let homes = programs.map(|p| p.homes).filter(|h| !h.is_empty());
            for program in homes.iter().flat_map(|h| h.keys()) {
                let asked = requests
                    .iter()
                    .any(|r| r.item.kind() == Kind::Program && r.item.target() == program);
                if !asked {
                    return Err(format!(
                        "programs.homes: {program:?} is not a program `permissions` requests"
                    ));
                }
            }
            let block = block_of(plugin, &requests, homes);
            Ok((block, requests))
        }
        Value::Object(_) => {
            if programs.is_some() {
                return Err(
                    "programs: with the older `permissions` object, programs.homes goes inside \
                     it (permissions.programs.homes)"
                        .into(),
                );
            }
            let block: Permissions =
                serde_json::from_value(value).map_err(|e| format!("permissions: {e}"))?;
            warnings.push(
                "permissions: written as an object; read as a list of items. Write a list \
                 (`\"permissions\": [\"program:git\", …]`)."
                    .to_owned(),
            );
            let requests = requests_of(plugin, &block);
            Ok((block, requests))
        }
        other => Err(format!("permissions: a list of items, not {other}")),
    }
}

/// What [`read_tools`] gives: the tool names in the order written, their sizes, the marks, and
/// the tools marked `upfront`.
pub(super) type ReadTools = (
    Vec<String>,
    BTreeMap<String, Size>,
    BTreeMap<String, ConfirmReason>,
    BTreeSet<String>,
);

/// The tools: their names, their declared sizes, the `confirm` marks (read from the older
/// `confirm` map, or made from the sizes: a medium tool is `changes-workspace`, a large one
/// `hard-to-undo` unless `confirm` gave another reason), and those marked `upfront`.
///
/// # Errors
/// The first fault, as a sentence naming the key.
pub(super) fn read_tools(
    tools: RawTools,
    confirm: BTreeMap<String, ConfirmReason>,
    warnings: &mut Vec<String>,
) -> Result<ReadTools, String> {
    let (names, mut sizes, upfront) = read_declared_tools(tools)?;
    for tool in names.iter().chain(confirm.keys()) {
        check_tool_name(tool).map_err(|e| format!("tools: {e}"))?;
    }
    for (tool, reason) in &confirm {
        let size = size_from_confirm(sizes.get(tool).copied(), reason);
        warnings.push(format!(
            "confirm.{tool}: replaced by tools.{tool}.size; read as {}",
            match size {
                Size::Small => "small",
                Size::Medium => "medium",
                Size::Large => "large",
            }
        ));
        sizes.insert(tool.clone(), size);
    }
    let marks = sizes
        .iter()
        .filter_map(|(tool, size)| Some((tool.clone(), mark_of(*size, confirm.get(tool))?)))
        .collect();
    Ok((names, sizes, marks, upfront))
}

/// The tool names in the order written, the sizes they declare and those marked `upfront`.
type Declared = (Vec<String>, BTreeMap<String, Size>, BTreeSet<String>);

/// [`Declared`] as `tools` writes it.
fn read_declared_tools(tools: RawTools) -> Result<Declared, String> {
    let mut names: Vec<String> = Vec::new();
    let mut sizes: BTreeMap<String, Size> = BTreeMap::new();
    let mut upfront = BTreeSet::new();
    for (name, entry) in tools.0 {
        if names.contains(&name) {
            return Err(format!("tools: {name:?} is listed twice"));
        }
        if !entry.is_null() {
            let tool: RawTool =
                serde_json::from_value(entry).map_err(|e| format!("tools.{name}: {e}"))?;
            if let Some(size) = tool.size {
                sizes.insert(name.clone(), size);
            }
            if tool.upfront {
                upfront.insert(name.clone());
            }
        }
        names.push(name);
    }
    Ok((names, sizes, upfront))
}

/// The size a `confirm` reason makes of a tool: the larger of what it says and the declared size.
fn size_from_confirm(declared: Option<Size>, reason: &ConfirmReason) -> Size {
    let from_reason = match reason {
        ConfirmReason::ChangesWorkspace => Size::Medium,
        _ => Size::Large,
    };
    declared.map_or(from_reason, |s| s.max(from_reason))
}

/// The `confirm` mark a size makes: none for a small tool.
fn mark_of(size: Size, confirmed: Option<&ConfirmReason>) -> Option<ConfirmReason> {
    match size {
        Size::Small => None,
        Size::Medium => Some(ConfirmReason::ChangesWorkspace),
        Size::Large => Some(match confirmed {
            Some(ConfirmReason::ChangesWorkspace) | None => ConfirmReason::HardToUndo,
            Some(other) => *other,
        }),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use serde_json::json;

    /// `tools` as the manifest reader gets it from the text.
    fn raw(value: Value) -> RawTools {
        serde_json::from_str(&value.to_string()).unwrap()
    }

    #[test]
    fn the_tools_keep_the_order_the_plugin_wrote_them_in() {
        let text = r#"{ "zeta": {}, "alpha": { "size": "large" }, "mid": null }"#;
        let tools: RawTools = serde_json::from_str(text).unwrap();
        let (names, sizes, _, _) = read_tools(tools, BTreeMap::new(), &mut Vec::new()).unwrap();
        assert_eq!(names, ["zeta", "alpha", "mid"]);
        assert_eq!(sizes.len(), 1);
        let twice: Result<RawTools, _> = serde_json::from_str(r#"{ "a": {}, "a": {} }"#);
        let twice = twice.map(|t| read_tools(t, BTreeMap::new(), &mut Vec::new()));
        assert!(matches!(twice, Ok(Err(e)) if e.contains("listed twice")));
    }

    #[test]
    fn a_list_reads_as_requests_and_as_the_block() {
        let mut warnings = Vec::new();
        let programs =
            serde_json::from_value(json!({ "homes": { "cargo": ["CARGO_HOME"] } })).unwrap();
        let (block, requests) = read_permissions(
            "rust",
            json!([{ "item": "program:cargo", "version": ">=1.80" }, "network:https://crates.io"]),
            Some(programs),
            &mut warnings,
        )
        .unwrap();
        assert!(warnings.is_empty());
        assert_eq!(requests.len(), 2);
        assert_eq!(block.programs.always, ["cargo>=1.80"]);
        assert_eq!(block.network, ["https://crates.io"]);
        assert_eq!(block.programs.homes_of("cargo"), [ToolHome::CargoHome]);
    }

    #[test]
    fn the_older_object_is_read_and_warned_about() {
        let mut warnings = Vec::new();
        let (block, requests) = read_permissions(
            "git",
            json!({ "programs": { "always": ["git>=2.40"] }, "network": ["https://github.com"] }),
            None,
            &mut warnings,
        )
        .unwrap();
        assert_eq!(block.network, ["https://github.com"]);
        assert_eq!(requests.len(), 2);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("permissions:"));
        let homes = serde_json::from_value(json!({ "homes": {} })).unwrap();
        assert!(read_permissions("git", json!({}), Some(homes), &mut Vec::new()).is_err());
        assert!(read_permissions("git", json!("x"), None, &mut Vec::new()).is_err());
        assert!(read_permissions("git", json!({ "bogus": 1 }), None, &mut Vec::new()).is_err());
    }

    #[test]
    fn homes_of_a_program_not_requested_are_refused() {
        let homes =
            serde_json::from_value(json!({ "homes": { "cargo": ["CARGO_HOME"] } })).unwrap();
        let refused =
            read_permissions("rust", json!(["program:git"]), Some(homes), &mut Vec::new());
        assert!(refused.unwrap_err().contains("programs.homes"));
    }

    #[test]
    fn a_map_of_tools_gives_names_and_sizes_and_the_marks_follow_the_sizes() {
        let mut warnings = Vec::new();
        let (names, sizes, marks, upfront) = read_tools(
            raw(json!({ "push": { "size": "large" }, "commit": { "size": "medium" }, "status": {} })),
            BTreeMap::new(),
            &mut warnings,
        )
        .unwrap();
        assert!(warnings.is_empty());
        assert!(upfront.is_empty(), "none marked");
        assert_eq!(names, ["commit", "push", "status"]);
        assert_eq!(sizes.len(), 2, "status says nothing: small");
        assert_eq!(marks["push"], ConfirmReason::HardToUndo);
        assert_eq!(marks["commit"], ConfirmReason::ChangesWorkspace);
        assert!(!marks.contains_key("status"));
        let refused = |value: Value| read_tools(raw(value), BTreeMap::new(), &mut Vec::new());
        assert!(refused(json!({ "x": { "size": "huge" } })).is_err());
        assert!(refused(json!({ "x": { "why": 1 } })).is_err());
        assert!(refused(json!({ "bad name": {} })).is_err());
        assert!(serde_json::from_str::<RawTools>("[1]").is_err());
        assert!(serde_json::from_str::<RawTools>("\"x\"").is_err());
    }

    #[test]
    fn a_list_of_names_and_a_confirm_map_are_read_as_sizes_with_a_warning_each() {
        let mut warnings = Vec::new();
        let confirm = BTreeMap::from([
            ("drop".to_owned(), ConfirmReason::HardToUndo),
            ("write".to_owned(), ConfirmReason::ChangesWorkspace),
            ("share".to_owned(), ConfirmReason::GrantsReach),
        ]);
        let (names, sizes, marks, _) =
            read_tools(raw(json!(["drop", "list"])), confirm, &mut warnings).unwrap();
        assert_eq!(names, ["drop", "list"]);
        assert_eq!(sizes["drop"], Size::Large);
        assert_eq!(sizes["write"], Size::Medium);
        assert_eq!(sizes["share"], Size::Large);
        assert_eq!(
            marks["share"],
            ConfirmReason::GrantsReach,
            "the reason is kept"
        );
        assert_eq!(warnings.len(), 3);
        assert!(warnings.iter().all(|w| w.starts_with("confirm.")));
    }

    #[test]
    fn a_tool_marked_upfront_is_read_beside_its_size() {
        let (names, sizes, _, upfront) = read_tools(
            raw(json!({
                "read": { "upfront": true },
                "write": { "size": "medium", "upfront": true },
                "delete": { "size": "large", "upfront": false },
                "list": {}
            })),
            BTreeMap::new(),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(names.len(), 4);
        assert_eq!(sizes["write"], Size::Medium, "the size still reads");
        let marked: Vec<&str> = upfront.iter().map(String::as_str).collect();
        assert_eq!(marked, ["read", "write"]);
        let refused = read_tools(
            raw(json!({ "read": { "upfront": "yes" } })),
            BTreeMap::new(),
            &mut Vec::new(),
        );
        assert!(refused.unwrap_err().starts_with("tools.read:"));
    }
}
