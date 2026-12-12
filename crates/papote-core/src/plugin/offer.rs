//! `offer`: the slots a plugin lets others fill (wiki: Plugin manifest, 5. Offering a slot).
//!
//! Read strictly since the core serves them ([`super::slot_call`]): an unknown key, kind,
//! `accepts` or context type refuses the manifest. The full id of an offer is
//! `<owner id>.<name>`; only the owner may call its contributors ([`super::slot_call`], a
//! `data` slot) or list them ([`super::slot_list`], a `view` slot, whose `entry` declares what
//! a contribution carries beyond the fields every one has).

use super::names::check_entry_id;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use ts_rs::TS;

/// How the contributors of one slot combine (wiki: Plugin runtime, When several plugins fill
/// one slot).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SlotKind {
    /// Every contributor, merged by priority.
    Many,
    /// One contributor, the person's choice (per `by` value).
    One,
    /// Each contributor runs on the previous one's output.
    Chain,
    /// An owner-named item menu: `shell.menu` entries placed at the full id; never called.
    Menu,
}

/// What a contribution to a slot is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SlotAccepts {
    /// A view drawn in the contributor's worker; the core calls nothing.
    View,
    /// Data from a `handler` of the contributor, reached through `slot.call`.
    Data,
}

/// The type of one field of a slot's `context`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ContextType {
    /// A JSON string.
    String,
    /// `true` or `false`.
    Bool,
    /// Any JSON number.
    Number,
    /// A JSON number without a fraction.
    Integer,
    /// A JSON object.
    Object,
    /// A JSON array.
    Array,
}

impl ContextType {
    /// Whether `v` is of this type.
    pub fn holds(self, v: &Value) -> bool {
        match self {
            ContextType::String => v.is_string(),
            ContextType::Bool => v.is_boolean(),
            ContextType::Number => v.is_number(),
            ContextType::Integer => v.is_i64() || v.is_u64(),
            ContextType::Object => v.is_object(),
            ContextType::Array => v.is_array(),
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            ContextType::String => "string",
            ContextType::Bool => "bool",
            ContextType::Number => "number",
            ContextType::Integer => "integer",
            ContextType::Object => "object",
            ContextType::Array => "array",
        }
    }
}

/// One entry of `offer`, keyed by the slot's bare name.
///
/// Invariants once parsed: `accepts` is set unless the kind is `menu`, where it is absent;
/// `by` is only on `one` and `chain` and names a `string` field of `context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct OfferEntry {
    /// How its contributors combine.
    pub kind: SlotKind,
    /// A view or data; absent on a `menu`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub accepts: Option<SlotAccepts>,
    /// The fields the owner passes on every call, by name. A `slot.call`'s `args` must carry
    /// each, of its type; a chain step's result too, since it is the next step's `args`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, ContextType>>", optional)]
    pub context: BTreeMap<String, ContextType>,
    /// On `one` and `chain`: the context field the person's choice is made per (`language`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub by: Option<String>,
    /// On a `view` slot: the fields a contribution may carry beyond the ones every view
    /// contribution has (`id`, `title`, `icon`, `view`, `when`, `priority`), by name, with
    /// their type (the Dashboard's `description`, `width`, `height`). Every one is optional
    /// in a contribution; one of the wrong type leaves that contribution out of `slot.list`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, EntryType>>", optional)]
    pub entry: BTreeMap<String, EntryType>,
}

/// The type of one `entry` field: one type, or a list of the types it may have (the
/// Dashboard's `height`, `"fit"` or a number of rows: `["integer", "string"]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum EntryType {
    /// Exactly this type.
    One(ContextType),
    /// Any of these, at least one, none twice.
    AnyOf(Vec<ContextType>),
}

impl EntryType {
    /// Whether `v` is of this type, or of one of these.
    pub fn holds(&self, v: &Value) -> bool {
        match self {
            EntryType::One(t) => t.holds(v),
            EntryType::AnyOf(ts) => ts.iter().any(|t| t.holds(v)),
        }
    }

    /// How it reads in a message: `integer`, or `integer or string`.
    pub fn describe(&self) -> String {
        match self {
            EntryType::One(t) => t.name().to_owned(),
            EntryType::AnyOf(ts) => ts.iter().map(|t| t.name()).collect::<Vec<_>>().join(" or "),
        }
    }

    fn check(&self) -> Result<(), String> {
        let EntryType::AnyOf(ts) = self else {
            return Ok(());
        };
        if ts.is_empty() {
            return Err("an empty list of types".into());
        }
        if ts.iter().enumerate().any(|(i, t)| ts[..i].contains(t)) {
            return Err("a type listed twice".into());
        }
        Ok(())
    }
}

/// The fields every view contribution has, read by the core: an `entry` field may not take
/// one of these names, nor one the core gives a meaning elsewhere (`handler`, `for`, `live`,
/// the ordering keys).
pub const RESERVED_ENTRY_FIELDS: [&str; 12] = [
    "id",
    "title",
    "icon",
    "view",
    "when",
    "priority",
    "before",
    "after",
    "conflicts",
    "handler",
    "for",
    "live",
];

impl OfferEntry {
    /// Whether `slot.call` may call this slot's contributors: `data`, not a menu.
    pub fn is_callable(&self) -> bool {
        self.kind != SlotKind::Menu && self.accepts == Some(SlotAccepts::Data)
    }

    /// Checks that `value` carries every `context` field, each of its type (other fields are
    /// allowed: the owner may pass more than the slot declares).
    pub fn check_context(&self, value: &Map<String, Value>) -> Result<(), String> {
        for (field, ty) in &self.context {
            match value.get(field) {
                None => return Err(format!("lacks the context field {field:?}")),
                Some(v) if !ty.holds(v) => {
                    return Err(format!("{field:?} is not a {}", ty.name()));
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        match (self.kind, self.accepts) {
            (SlotKind::Menu, Some(_)) => return Err("a menu takes no `accepts`".into()),
            (SlotKind::Menu, None) => {}
            (_, None) => return Err("needs `accepts` (`view` or `data`)".into()),
            (_, Some(_)) => {}
        }
        for field in self.context.keys() {
            check_entry_id(field).map_err(|e| format!("context: {e}"))?;
        }
        if let Some(by) = &self.by {
            if !matches!(self.kind, SlotKind::One | SlotKind::Chain) {
                return Err("`by` is for `one` and `chain` slots".into());
            }
            if self.context.get(by) != Some(&ContextType::String) {
                return Err(format!("`by` {by:?} must name a string field of `context`"));
            }
        }
        if !self.entry.is_empty() && self.accepts != Some(SlotAccepts::View) {
            return Err("`entry` is for `view` slots".into());
        }
        for (field, ty) in &self.entry {
            check_entry_id(field).map_err(|e| format!("entry: {e}"))?;
            if RESERVED_ENTRY_FIELDS.contains(&field.as_str()) {
                return Err(format!(
                    "entry: {field:?} is a field every contribution has; name another"
                ));
            }
            ty.check().map_err(|e| format!("entry[{field:?}]: {e}"))?;
        }
        Ok(())
    }

    /// Whether `slot.list` lists this slot's contributors: a `view` slot, not a menu.
    pub fn is_listed(&self) -> bool {
        self.kind != SlotKind::Menu && self.accepts == Some(SlotAccepts::View)
    }
}

/// A slot's bare name: segments of lowercase letters, digits, `-` and `_`, joined by `.`
/// (`editor.gutter`, `tree-row`).
pub fn check_slot_name(name: &str) -> Result<(), String> {
    if name.split('.').all(|s| check_entry_id(s).is_ok()) && name.len() <= 128 {
        Ok(())
    } else {
        Err(format!(
            "slot name {name:?} must be segments of lowercase letters, digits, '-' and '_' \
             joined by '.', at most 128 characters"
        ))
    }
}

/// Reads `offer` as written in the manifest; any fault names the slot.
pub fn parse(raw: BTreeMap<String, Value>) -> Result<BTreeMap<String, OfferEntry>, String> {
    raw.into_iter()
        .map(|(name, v)| {
            let at = |e: String| format!("offer[{name:?}]: {e}");
            check_slot_name(&name).map_err(at)?;
            let entry: OfferEntry = serde_json::from_value(v).map_err(|e| at(e.to_string()))?;
            entry.check().map_err(at)?;
            Ok((name, entry))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(v: Value) -> Result<OfferEntry, String> {
        let mut map = parse(BTreeMap::from([("editor.gutter".to_owned(), v)]))?;
        map.remove("editor.gutter").ok_or_else(|| "lost".into())
    }

    #[test]
    fn reads_the_files_offers() -> Result<(), String> {
        let g = one(json!({ "kind": "many", "accepts": "data", "context": { "path": "string" } }))?;
        assert!(g.is_callable());
        let f = one(json!({ "kind": "one", "accepts": "data",
            "context": { "language": "string" }, "by": "language" }))?;
        assert_eq!(f.by.as_deref(), Some("language"));
        let m = one(json!({ "kind": "menu", "context": { "path": "string", "dir": "bool" } }))?;
        assert!(!m.is_callable());
        assert!(!one(json!({ "kind": "many", "accepts": "view" }))?.is_callable());
        Ok(())
    }

    #[test]
    fn refuses_what_breaks_a_rule() {
        let bad = |v: Value| one(v).err().unwrap_or_default();
        assert!(bad(json!({ "kind": "many" })).contains("accepts"));
        assert!(bad(json!({ "kind": "menu", "accepts": "data" })).contains("menu"));
        assert!(bad(json!({ "kind": "some", "accepts": "data" })).contains("unknown variant"));
        assert!(bad(json!({ "kind": "many", "accepts": "data", "extra": 1 })).contains("extra"));
        let by_many = bad(json!({ "kind": "many", "accepts": "data",
            "context": { "language": "string" }, "by": "language" }));
        assert!(by_many.contains("`by`"), "{by_many}");
        let by_missing = bad(json!({ "kind": "one", "accepts": "data", "by": "language" }));
        assert!(by_missing.contains("string field"), "{by_missing}");
        let ty = bad(json!({ "kind": "many", "accepts": "data", "context": { "p": "path" } }));
        assert!(ty.contains("unknown variant"), "{ty}");
        let name = parse(BTreeMap::from([(
            "Editor".to_owned(),
            json!({ "kind": "menu" }),
        )]));
        assert!(name.is_err());
    }

    /// The Dashboard's offer of the wiki's manifest sketch, with its `entry` fields.
    #[test]
    fn reads_the_dashboard_offer_with_its_entry_fields() -> Result<(), String> {
        let o = one(json!({ "kind": "many", "accepts": "view",
            "context": { "instance": "string", "dashboard": "string", "columns": "number",
                "rows": "string", "config": "object" },
            "entry": { "description": "string", "width": "integer",
                "height": ["integer", "string"] } }))?;
        assert!(o.is_listed() && !o.is_callable());
        assert_eq!(o.entry["width"], EntryType::One(ContextType::Integer));
        let height = &o.entry["height"];
        assert!(height.holds(&json!(3)) && height.holds(&json!("fit")));
        assert!(!height.holds(&json!(true)) && !height.holds(&json!(1.5)));
        assert_eq!(height.describe(), "integer or string");
        // It serializes back as written, so the shell's binding reads the same shape.
        let back = serde_json::to_value(&o).map_err(|e| e.to_string())?;
        assert_eq!(back["entry"]["height"], json!(["integer", "string"]));
        assert_eq!(back["entry"]["width"], json!("integer"));
        // A slot without `entry` keeps its old shape.
        let plain = serde_json::to_value(one(json!({ "kind": "many", "accepts": "view" }))?)
            .map_err(|e| e.to_string())?;
        assert_eq!(plain, json!({ "kind": "many", "accepts": "view" }));
        Ok(())
    }

    #[test]
    fn refuses_an_entry_that_breaks_a_rule() {
        let bad = |entry: Value| {
            one(json!({ "kind": "many", "accepts": "view", "entry": entry }))
                .err()
                .unwrap_or_default()
        };
        let data = one(json!({ "kind": "many", "accepts": "data",
            "entry": { "width": "integer" } }));
        assert!(data.is_err_and(|e| e.contains("`entry` is for `view` slots")));
        let menu = one(json!({ "kind": "menu", "entry": { "width": "integer" } }));
        assert!(menu.is_err_and(|e| e.contains("`entry` is for `view` slots")));
        for reserved in ["id", "title", "view", "when", "priority", "handler", "live"] {
            let e = bad(json!({ reserved: "string" }));
            assert!(e.contains("every contribution has"), "{reserved}: {e}");
        }
        assert!(bad(json!({ "Width": "integer" })).contains("entry:"));
        assert!(bad(json!({ "width": "size" })).contains("did not match"));
        assert!(bad(json!({ "width": [] })).contains("empty list"));
        let twice = bad(json!({ "width": ["integer", "integer"] }));
        assert!(twice.contains("twice"), "{twice}");
        assert!(bad(json!({ "width": [["integer"]] })).contains("did not match"));
    }

    #[test]
    fn checks_a_context() -> Result<(), String> {
        let o = one(json!({ "kind": "chain", "accepts": "data",
            "context": { "path": "string", "rev": "integer" } }))?;
        let ok = json!({ "path": "a.rs", "rev": 4, "text": "fn" });
        assert_eq!(o.check_context(ok.as_object().ok_or("obj")?), Ok(()));
        let missing = json!({ "path": "a.rs" });
        let e = o.check_context(missing.as_object().ok_or("obj")?);
        assert!(e.is_err_and(|e| e.contains("\"rev\"")));
        let wrong = json!({ "path": "a.rs", "rev": 1.5 });
        let e = o.check_context(wrong.as_object().ok_or("obj")?);
        assert!(e.is_err_and(|e| e.contains("integer")));
        Ok(())
    }
}
