//! A refusal told outside any turn ([`super::refused_desk`]): the title and body of its notice,
//! and what the desk asks about the plugin first. A notice stands alone in a toast and in the
//! bell, so it names the plugin as the person knows it, says in plain words what it could not
//! do, and how to allow it, by what the plugin's page offers ([`Cure`]). An item the manifest
//! marks `optional` is offered unticked on the add card: a plugin that tries it anyway (Codex
//! looking for `codex`) is refused as the person chose, so no notice tells them; Activity
//! still lists it.

use super::activity::FileAccess;
use super::added::PluginGrant;
use super::names::PluginId;
use super::refused::{Refusal, RefusedResource};
use crate::ids::WorkspaceSlug;
use crate::permission_items::request::Request;
use crate::permission_items::{Act, Decision, Item};

/// What the desk asks about a plugin before it tells the person of a refusal. The desk is fed
/// by the plugin host's event sink and must not wait: an implementation answers from memory,
/// never from the store, and never waits on a lock the host may hold while it reports an
/// activity (it answers "not known" instead).
pub trait PluginFacts: Send + Sync {
    /// The plugin's name as its manifest says it (`Git`); `None` when the plugin is unknown.
    fn name(&self, plugin: &PluginId) -> Option<String>;

    /// Whether the plugin's manifest asks for `item` as optional ([`is_optional`]); `false`
    /// when the plugin is unknown.
    fn is_optional(&self, plugin: &PluginId, item: &Item) -> bool;

    /// Whether the plugin's manifest asks for `item`, optional or not ([`asks_for`]): its page
    /// then offers **Grant again** for it. `false` when the plugin is unknown.
    fn asks_for(&self, plugin: &PluginId, item: &Item) -> bool;

    /// Whether the plugin's Blocked list in `workspace` covers `item` ([`is_blocked`]); `false`
    /// when that cannot be known at once.
    fn is_blocked(&self, workspace: &WorkspaceSlug, plugin: &PluginId, item: &Item) -> bool;
}

/// How the person can allow what was refused, as far as the desk knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cure {
    /// The plugin's Blocked list covers it: **Unblock** on its page first; `asked` when its
    /// manifest asks for it, so that **Grant again** then grants it.
    Unblock {
        /// The manifest asks for it.
        asked: bool,
    },
    /// The manifest asks for it and the grant does not hold it: **Grant again** on its page.
    GrantAgain,
    /// Nothing on its page grants it (the manifest does not ask for it, or it is a folder):
    /// **Always allow** on the card an agent's tool call raises.
    Card,
}

/// What `facts` say can cure `refusal` in `workspace`; [`Cure::Card`] when nothing is known.
pub fn cure(facts: Option<&dyn PluginFacts>, workspace: &WorkspaceSlug, refusal: &Refusal) -> Cure {
    let known = (facts, refusal.plugin.plugin(), refusal.item());
    let (Some(facts), Some(plugin), Some(item)) = known else {
        return Cure::Card;
    };
    let asked = facts.asks_for(&plugin, &item);
    if facts.is_blocked(workspace, &plugin, &item) {
        Cure::Unblock { asked }
    } else if asked {
        Cure::GrantAgain
    } else {
        Cure::Card
    }
}

/// The notice's body: what the plugin named `name` is not allowed to do here, then how to allow
/// it, with the labels of the plugin's page (Settings › Plugins › `name`, What it may touch).
pub fn body(refusal: &Refusal, name: &str, cure: Cure) -> String {
    let target = refusal.target.as_str();
    let what = match (refusal.resource, refusal.access) {
        (RefusedResource::Program, _) => format!("run {target}"),
        (RefusedResource::Network, _) => format!("connect to {target}"),
        (RefusedResource::File, Some(FileAccess::Read)) => format!("read {target}"),
        (RefusedResource::File, _) => format!("write to {target}"),
        (RefusedResource::Secret, _) => format!("read its secret {}", secret_id(target)),
    };
    let page = format!("open {name}'s settings (Settings › Plugins › {name})");
    let how = match cure {
        Cure::GrantAgain => {
            format!("To allow it, {page} and press Grant again beside it under What it may touch.")
        }
        Cure::Unblock { asked: true } => format!(
            "It is blocked. To allow it, {page}, press Unblock beside it under What it may \
             touch, then Grant again."
        ),
        Cure::Unblock { asked: false } => format!(
            "It is blocked. To allow it, {page} and press Unblock beside it under What it may \
             touch: an agent's tool call that needs it then shows a card to allow it."
        ),
        Cure::Card => "To allow it, choose Always allow on the card shown when an agent's tool \
                       call needs it."
            .to_owned(),
    };
    format!("{name} is not allowed to {what} in this workspace. {how}")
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
            return format!("{name} could not read its secret {}", secret_id(target));
        }
    };
    format!("{name} could not {did} {target}")
}

/// The id of `secret:<plugin>/<id>`: the plugin is named already.
fn secret_id(target: &str) -> &str {
    target.rsplit_once('/').map_or(target, |(_, id)| id)
}

/// Whether `requests` (a manifest's) ask for `item`: a request covers it, a glob included.
pub fn asks_for(requests: &[Request], item: &Item) -> bool {
    requests.iter().any(|r| r.item.covers(item))
}

/// Whether `grant`'s Blocked list wins over its Granted list for `item`, as the lists decide
/// it. `false` for an item that is no single act (a glob).
pub fn is_blocked(grant: &PluginGrant, item: &Item) -> bool {
    Act::new(item.clone()).is_ok_and(|act| grant.decide(&act) == Decision::Blocked)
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
        assert!(asks_for(&requests, &Item::parse("program:node").unwrap()));
        assert!(asks_for(
            &requests,
            &Item::parse("program:codex-beta").unwrap()
        ));
        assert!(!asks_for(&requests, &Item::parse("program:rg").unwrap()));
    }

    fn refusal(resource: RefusedResource, target: &str, access: Option<FileAccess>) -> Refusal {
        Refusal {
            plugin: crate::plugin::names::GrantOwner::parse("gemini").unwrap(),
            resource,
            target: target.to_owned(),
            access,
        }
    }

    #[test]
    fn a_body_says_what_is_not_allowed_and_how_to_allow_it_by_kind() {
        use RefusedResource::{File, Network, Program, Secret};
        let page = "open Gemini's settings (Settings › Plugins › Gemini)";
        let body = |r: &Refusal, cure| body(r, "Gemini", cure);
        assert_eq!(
            body(&refusal(Program, "gemini", None), Cure::GrantAgain),
            format!(
                "Gemini is not allowed to run gemini in this workspace. To allow it, {page} and \
                 press Grant again beside it under What it may touch."
            )
        );
        assert_eq!(
            body(
                &refusal(Network, "https://a.org", None),
                Cure::Unblock { asked: true }
            ),
            format!(
                "Gemini is not allowed to connect to https://a.org in this workspace. It is \
                 blocked. To allow it, {page}, press Unblock beside it under What it may touch, \
                 then Grant again."
            )
        );
        assert_eq!(
            body(
                &refusal(Secret, "secret:gemini/key", None),
                Cure::Unblock { asked: false }
            ),
            format!(
                "Gemini is not allowed to read its secret key in this workspace. It is blocked. \
                 To allow it, {page} and press Unblock beside it under What it may touch: an \
                 agent's tool call that needs it then shows a card to allow it."
            )
        );
        let card = "To allow it, choose Always allow on the card shown when an agent's tool call \
                    needs it.";
        let write = refusal(File, "/w/a", Some(FileAccess::Write));
        assert_eq!(
            body(&write, Cure::Card),
            format!("Gemini is not allowed to write to /w/a in this workspace. {card}")
        );
        let read = refusal(File, "/w/a", Some(FileAccess::Read));
        assert!(body(&read, Cure::Card).starts_with("Gemini is not allowed to read /w/a "));
        for cure in [Cure::GrantAgain, Cure::Card, Cure::Unblock { asked: true }] {
            let said = body(&refusal(Program, "gemini", None), cure);
            assert!(
                !said.contains("emove"),
                "never suggests removing the plugin: {said}"
            );
        }
    }

    /// `gemini` asks for `program:node` and `network:https://a.org`; `https://a.org` and
    /// `program:curl` are blocked.
    struct Facts;

    impl PluginFacts for Facts {
        fn name(&self, _: &PluginId) -> Option<String> {
            Some("Gemini".into())
        }
        fn is_optional(&self, _: &PluginId, _: &Item) -> bool {
            false
        }
        fn asks_for(&self, _: &PluginId, item: &Item) -> bool {
            ["program:node", "network:https://a.org"].contains(&item.to_string().as_str())
        }
        fn is_blocked(&self, _: &WorkspaceSlug, _: &PluginId, item: &Item) -> bool {
            ["program:curl", "network:https://a.org"].contains(&item.to_string().as_str())
        }
    }

    #[test]
    fn the_cure_follows_what_the_page_offers() {
        use RefusedResource::{File, Network, Program};
        let ws = WorkspaceSlug::parse("main").unwrap();
        let cure_of = |r: &Refusal| cure(Some(&Facts), &ws, r);
        let asked_blocked = refusal(Network, "https://a.org", None);
        assert_eq!(cure_of(&asked_blocked), Cure::Unblock { asked: true });
        let blocked = refusal(Program, "curl", None);
        assert_eq!(cure_of(&blocked), Cure::Unblock { asked: false });
        assert_eq!(cure_of(&refusal(Program, "node", None)), Cure::GrantAgain);
        assert_eq!(cure_of(&refusal(Program, "rg", None)), Cure::Card);
        let file = refusal(File, "/w/a", Some(FileAccess::Write));
        assert_eq!(
            cure_of(&file),
            Cure::Card,
            "a folder has no item to ask about"
        );
        assert_eq!(cure(None, &ws, &blocked), Cure::Card, "nothing known");
    }

    #[test]
    fn an_item_is_blocked_when_the_lists_decide_so() {
        let mut grant = PluginGrant {
            plugin: PluginId::parse("gemini").unwrap(),
            version: "1.0.0".into(),
            permissions: Default::default(),
            items: Default::default(),
            program_paths: Default::default(),
            program_checks: Vec::new(),
            backend: crate::plugin::manifest::BackendKind::Wasm,
            component_sha256: None,
            added_at: crate::time::Timestamp(0),
            allowed_tools: Default::default(),
            power: false,
        };
        let item = |t: &str| Item::parse(t).unwrap();
        grant.grant_item(item("program:git"));
        grant.block_item(item("program:*"));
        assert!(is_blocked(&grant, &item("program:curl")));
        assert!(
            !is_blocked(&grant, &item("program:git")),
            "granted by value"
        );
        assert!(!is_blocked(&grant, &item("program:*")), "a glob is no act");
    }
}
