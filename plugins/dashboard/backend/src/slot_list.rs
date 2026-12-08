//! The core's `slot.list` answer as the backend reads it (`SlotListAnswer` in Papote's
//! `bindings/`; wiki: Dashboard plugin › How the dashboard learns the list), and where a panel
//! `<plugin>.<id>` stands in it. The answer is read leniently: an entry of another shape is left
//! out, and `plugins`, `withheld`, `notAdded` and `errors` read as empty when absent.

use crate::model::{self, Height};
use crate::tools::Offered;
use serde_json::Value;

/// An added plugin: its id and display name.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotPlugin {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Default)]
pub struct SlotList {
    /// Offered now, as the core sent them (`{ plugin, id, title?, entry, … }`).
    contributions: Vec<Value>,
    /// Added plugins that failed: `(plugin, message)`.
    unavailable: Vec<(String, String)>,
    /// Entries the core cannot use: `(plugin, contribution, message)`.
    errors: Vec<(String, String, String)>,
    /// Every added plugin, in the order added.
    pub plugins: Vec<SlotPlugin>,
    /// Entries not offered now: `(plugin, id, reason)`; `reason` is `when` today.
    withheld: Vec<(String, String, String)>,
    /// Plugins the core knows that are not added: only to name a panel of one.
    not_added: Vec<SlotPlugin>,
}

/// Where a saved or asked-for panel stands, in the spec's order.
#[derive(Debug, PartialEq)]
pub enum Standing {
    NotAdded,
    Failed(String),
    Offered(Offered),
    /// Not offered now: its `when` is false (later also the person's toggle).
    Withheld,
    /// Its entry is one the core cannot use, with the core's reason.
    Broken(String),
    NotOffered,
}

fn objects(v: &Value) -> impl Iterator<Item = &serde_json::Map<String, Value>> {
    v.as_array().into_iter().flatten().filter_map(Value::as_object)
}

fn text(o: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    o.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The `{ id, name }` entries of a list; a blank name reads as the id.
fn named(v: &Value) -> Vec<SlotPlugin> {
    objects(v)
        .filter_map(|p| {
            let id = text(p, "id")?;
            let name = text(p, "name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| id.clone());
            Some(SlotPlugin { id, name })
        })
        .collect()
}

impl SlotList {
    pub fn parse(v: &Value) -> SlotList {
        let contributions = objects(&v["contributions"])
            .filter(|c| text(c, "plugin").is_some() && text(c, "id").is_some())
            .map(|c| Value::Object(c.clone()))
            .collect();
        let unavailable = objects(&v["unavailable"])
            .filter_map(|u| Some((text(u, "plugin")?, text(u, "message").unwrap_or_default())))
            .collect();
        let errors = objects(&v["errors"])
            .filter_map(|e| {
                Some((
                    text(e, "plugin")?,
                    text(e, "contribution").unwrap_or_default(),
                    text(e, "message").unwrap_or_default(),
                ))
            })
            .collect();
        let plugins = named(&v["plugins"]);
        let not_added = named(&v["notAdded"]);
        let withheld = objects(&v["withheld"])
            .filter_map(|w| Some((text(w, "plugin")?, text(w, "id")?, text(w, "reason").unwrap_or_else(|| "when".into()))))
            .collect();
        SlotList {
            contributions,
            unavailable,
            errors,
            plugins,
            withheld,
            not_added,
        }
    }

    /// A plugin's display name, from `plugins` then `notAdded`; its id when neither names it.
    pub fn name<'a>(&'a self, plugin: &'a str) -> &'a str {
        self.plugins
            .iter()
            .chain(&self.not_added)
            .find(|p| p.id == plugin)
            .map_or(plugin, |p| p.name.as_str())
    }

    /// Where `<plugin>.<panel>` stands: not added, failed, offered (with its defaults, the
    /// entry's sizes checked: 1-4 columns, fit or 1-8 rows), withheld, broken, or not offered.
    pub fn standing(&self, plugin: &str, panel: &str) -> Standing {
        if !self.plugins.iter().any(|p| p.id == plugin) {
            return Standing::NotAdded;
        }
        if let Some((_, message)) = self.unavailable.iter().find(|(p, _)| p == plugin) {
            return Standing::Failed(message.clone());
        }
        if let Some(c) = self.contributions.iter().find(|c| c["plugin"] == plugin && c["id"] == panel) {
            let entry = &c["entry"];
            let width = entry["width"].as_u64().filter(|w| (1..=4).contains(w)).unwrap_or(2) as u32;
            let height = Height::parse(&entry["height"]).unwrap_or(Height::Fit);
            let title = model::fit_title(c["title"].as_str().unwrap_or(""), panel);
            return Standing::Offered(Offered { title, width, height });
        }
        if self.withheld.iter().any(|(p, id, _)| p == plugin && id == panel) {
            return Standing::Withheld;
        }
        if let Some((_, _, message)) = self.errors.iter().find(|(p, c, _)| p == plugin && c == panel) {
            return Standing::Broken(message.clone());
        }
        Standing::NotOffered
    }

    /// `<plugin>.<panel>`'s defaults when offered now, else why not, in words for the model.
    pub fn offer(&self, plugin: &str, panel: &str) -> Result<Offered, String> {
        let name = self.name(plugin);
        let what = format!("{plugin}.{panel} is not a panel offered in this workspace");
        match self.standing(plugin, panel) {
            Standing::Offered(o) => Ok(o),
            Standing::NotAdded => Err(format!("{what}: the {name} plugin is not added here.")),
            Standing::Failed(why) => Err(format!("{what}: the {name} plugin did not load: {why}")),
            Standing::Withheld => Err(format!("{what}: it is switched off in the {name} plugin's settings.")),
            Standing::Broken(why) => Err(format!("{what}: the {name} plugin's entry for it is broken: {why}")),
            Standing::NotOffered => Err(format!("{what}: the {name} plugin lends no such panel.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list() -> SlotList {
        SlotList::parse(&json!({
            "contributions": [{ "plugin": "runner", "id": "runs", "title": "Runs", "view": "p.js", "priority": 0, "entry": { "width": 9, "height": 3 } }],
            "unavailable": [{ "plugin": "git", "reason": "failed", "message": "exit code 101" }],
            "errors": [{ "plugin": "runner", "contribution": "old", "message": "\"width\" must be integer" }],
            "plugins": [{ "id": "dashboard", "name": "Dashboard" }, { "id": "runner", "name": "Runner" }, { "id": "git", "name": "Git" }],
            "withheld": [{ "plugin": "runner", "id": "svn", "reason": "when" }],
            "notAdded": [{ "id": "demo", "name": "Demo" }]
        }))
    }

    #[test]
    fn a_panel_stands_where_the_spec_orders_it() {
        let l = list();
        assert_eq!(l.standing("github", "prs"), Standing::NotAdded);
        assert_eq!(l.standing("git", "branch"), Standing::Failed("exit code 101".into()));
        assert_eq!(
            l.standing("runner", "runs"),
            Standing::Offered(Offered {
                title: "Runs".into(),
                width: 2,
                height: Height::Rows(3)
            })
        );
        assert_eq!(l.standing("runner", "svn"), Standing::Withheld);
        assert_eq!(l.standing("runner", "old"), Standing::Broken("\"width\" must be integer".into()));
        assert_eq!(l.standing("runner", "gone"), Standing::NotOffered);
    }

    #[test]
    fn refusals_name_the_plugin_by_its_display_name() {
        let l = list();
        assert!(l.offer("runner", "svn").unwrap_err().contains("switched off in the Runner plugin's settings"));
        assert!(l.offer("git", "branch").unwrap_err().contains("the Git plugin did not load: exit code 101"));
        assert!(l.offer("github", "prs").unwrap_err().contains("the github plugin is not added"));
        assert!(l.offer("demo", "rolls").unwrap_err().contains("the Demo plugin is not added"));
        assert_eq!(l.standing("demo", "rolls"), Standing::NotAdded);
    }

    #[test]
    fn a_contributor_s_long_or_odd_title_is_cut_and_cleaned_not_refused() {
        let title = |t: Value| {
            let l = SlotList::parse(&json!({
                "contributions": [{ "plugin": "runner", "id": "runs", "title": t, "view": "p.js", "priority": 0, "entry": {} }],
                "plugins": [{ "id": "runner", "name": "Runner" }]
            }));
            l.offer("runner", "runs").unwrap().title
        };
        let long = title(json!("R".repeat(300)));
        assert_eq!(long.chars().count(), 200);
        assert!(crate::model::clean_title(&long).is_ok());
        assert_eq!(title(json!("Runs\u{7}\nnow")), "Runs  now");
        assert_eq!(title(json!(" \u{1b} ")), "runs");
        assert_eq!(title(json!(4)), "runs");
    }

    #[test]
    fn an_older_answer_without_the_new_fields_reads_them_as_empty() {
        let l = SlotList::parse(&json!({ "contributions": [{ "plugin": "runner", "id": "runs" }], "unavailable": [] }));
        assert!(l.plugins.is_empty());
        assert_eq!(l.standing("runner", "runs"), Standing::NotAdded);
        let junk = SlotList::parse(&json!({ "plugins": [3, { "id": "x", "name": " " }], "withheld": "no" }));
        assert_eq!(
            junk.plugins,
            vec![SlotPlugin {
                id: "x".into(),
                name: "x".into()
            }]
        );
    }
}
