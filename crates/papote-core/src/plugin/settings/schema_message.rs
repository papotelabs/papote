//! The refusal of a value as the settings page shows it under the field: the field's label (its
//! `title`, else its key), plain words, the unit when the schema has one, never a regular
//! expression.

use super::SettingSchema;
use serde_json::Value;

impl SettingSchema {
    /// Like [`SettingSchema::check`], but the error is a sentence for the person, naming the
    /// field by its `title` (the `key` when it has none).
    pub fn check_labeled(&self, key: &str, value: &Value) -> Result<(), String> {
        let label = self.label(key);
        self.check(value)
            .map_err(|why| self.sentence(label, value, why))
    }

    /// The field's name for the person: its `title`, else `key`.
    pub(crate) fn label<'a>(&'a self, key: &'a str) -> &'a str {
        self.title
            .as_deref()
            .filter(|t| !t.is_empty())
            .unwrap_or(key)
    }

    fn sentence(&self, label: &str, value: &Value, why: String) -> String {
        let unit = self
            .unit
            .as_deref()
            .filter(|u| !u.is_empty())
            .map(|u| format!(" {u}"))
            .unwrap_or_default();
        if let Some(n) = value.as_f64() {
            let out_of_range =
                self.minimum.is_some_and(|m| n < m) || self.maximum.is_some_and(|m| n > m);
            if out_of_range {
                return match (self.minimum, self.maximum) {
                    (Some(min), Some(max)) => {
                        format!("{label} must be from {min} to {max}{unit}.")
                    }
                    (Some(min), None) => format!("{label} must be at least {min}{unit}."),
                    (None, Some(max)) => format!("{label} must be at most {max}{unit}."),
                    (None, None) => format!("{label}: {why}."),
                };
            }
        }
        // A failing array item is worded by the item's own schema, so its pattern stays hidden.
        if let (Some(items), Some(list)) = (&self.items, value.as_array())
            && let Some((index, inner)) = why
                .strip_prefix("item ")
                .and_then(|rest| rest.split_once(": "))
                .and_then(|(n, inner)| Some((n.parse::<usize>().ok()?, inner)))
            && let Some(item) = list.get(index)
        {
            return items.sentence(&format!("{label}: item {index}"), item, inner.to_owned());
        }
        if let (Some(p), Some(s)) = (&self.pattern, value.as_str())
            && !p.is_match(s)
        {
            return format!("{label} has a character or a format that is not allowed.");
        }
        match why.as_str() {
            "not one of the values allowed" | "not one of the choices" => {
                format!("{label} must be one of the choices offered.")
            }
            _ => format!("{label}: {why}."),
        }
    }
}
