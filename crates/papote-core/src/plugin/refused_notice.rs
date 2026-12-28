//! A refusal told outside any turn ([`super::refused_desk`]): the title of its notice, and
//! what the desk asks about the plugin first. A notice stands alone in a toast and in the
//! bell, so it names the plugin as the person knows it and says in plain words what it could
//! not do. An item the manifest marks `optional` is offered unticked on the add card: a plugin
//! that tries it anyway (Codex looking for `codex`) is refused as the person chose, so no
//! notice tells them; Activity still lists it.

use super::activity::FileAccess;
use super::names::PluginId;
use super::refused::{Refusal, RefusedResource};
use crate::permission_items::Item;
use crate::permission_items::request::Request;

/// What the desk asks about a plugin before it tells the person of a refusal. The desk is fed
/// by the plugin host's event sink and must not wait: an implementation answers from memory,
/// never from the store, and takes no lock the host may hold while it reports an activity.
pub trait PluginFacts: Send + Sync {
    /// The plugin's name as its manifest says it (`Git`); `None` when the plugin is unknown.
    fn name(&self, plugin: &PluginId) -> Option<String>;

    /// Whether the plugin's manifest asks for `item` as optional ([`is_optional`]); `false`
    /// when the plugin is unknown.
    fn is_optional(&self, plugin: &PluginId, item: &Item) -> bool;
}

/// The notice's title: what the plugin named `name` could not do, with no final full stop.
pub fn title(refusal: &Refusal, name: &str) -> String {
    let target = refusal.target.as_str();
    let did = match (refusal.resource, refusal.access) {
        (RefusedResource::Program, _) => "run",
        (RefusedResource::Network, _) => "connect to",
        (RefusedResource::File, Some(FileAccess::Read)) => "read",
        (RefusedResource::File, _) => "write",
        // `secret:<plugin>/<id>`: the id alone, the plugin being named already.
        (RefusedResource::Secret, _) => {
            let id = target.rsplit_once('/').map_or(target, |(_, id)| id);
            return format!("{name} could not read its secret {id}");
        }
    };
    format!("{name} could not {did} {target}")
}

/// Whether `requests` (a manifest's) ask for `item` as optional: an `optional` request covers
/// it, a glob included ([`Item::covers`]), and no required one does.
pub fn is_optional(requests: &[Request], item: &Item) -> bool {
    let mut covering = requests.iter().filter(|r| r.item.covers(item)).peekable();
    covering.peek().is_some() && covering.all(|r| r.optional)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission_items::request::read;
    use serde_json::json;

    #[test]
    fn a_title_says_in_plain_words_what_the_plugin_could_not_do() {
        use RefusedResource::{File, Network, Program, Secret};
        let told = |resource, target: &str, access| {
            let plugin = crate::plugin::names::GrantOwner::parse("gemini").unwrap();
            let target = target.to_owned();
            title(
                &Refusal {
                    plugin,
                    resource,
                    target,
                    access,
                },
                "Gemini",
            )
        };
        let (read, write) = (Some(FileAccess::Read), Some(FileAccess::Write));
        assert_eq!(told(Program, "gemini", None), "Gemini could not run gemini");
        assert_eq!(
            told(Network, "tcp://a.org:22", None),
            "Gemini could not connect to tcp://a.org:22"
        );
        assert_eq!(
            told(Secret, "secret:gemini/key", None),
            "Gemini could not read its secret key"
        );
        assert_eq!(told(File, "/w/a", write), "Gemini could not write /w/a");
        assert_eq!(told(File, "/w/a", read), "Gemini could not read /w/a");
    }

    #[test]
    fn an_item_is_optional_when_only_optional_requests_cover_it() {
        let optional = |item: &str| json!({ "item": item, "optional": true });
        let asked = [
            optional("program:codex-*"),
            optional("program:node"),
            json!("program:n*"),
        ];
        let requests = read("codex", &asked).unwrap();
        let is = |item: &str| is_optional(&requests, &Item::parse(item).unwrap());
        assert!(is("program:codex-beta"), "an optional glob covers it");
        assert!(!is("program:node"), "a required glob covers it too");
        assert!(!is("program:rg"), "not listed");
    }
}
