//! `papote.list_permissions` and `papote.request_permission` (wiki: Permissions and approval
//! levels › 7): an agent reads what a plugin may reach, with the size and origin of each item and
//! the conversation's approval level, and asks ahead for an item (a value or a glob) to be added
//! to a plugin's Granted list.
//!
//! The request is the act `plugin.grant:<plugin>:<item>`, judged by the agent's approval level as
//! step ③ of an access is: Allow adds it with no card, Ask holds the call on the gate's card (a
//! `confirmation` card, `source: "gate"`), Deny refuses it. Before any card the item must parse,
//! the plugin be added to the workspace, the item not be granted already and not blocked.
//!
//! Papote itself (`papote`) has no permissions of its own (spec: Approval levels per workspace):
//! its tools, `papote.run_trimmed`'s programs and hosts included, are judged by the workspace's
//! approval level and Always deny list alone; both tools say so ([`CORE_JUDGED`]).

use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::permission_items::{
    Act, ApprovalLevel, Decision, Item, Kind, Permissions as ItemLists, RiskSizes, Size,
    locked_rules,
};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::names::{CORE_ID, GrantOwner};
use crate::plugin::permissions::check_network;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the read tool.
pub const LIST_PERMISSIONS: &str = "papote.list_permissions";
/// Dotted name of the request tool.
pub const REQUEST_PERMISSION: &str = "papote.request_permission";

/// The longest `reason` kept.
pub const REASON_MAX: usize = 500;

/// What both tools answer about `papote`: Papote keeps no permissions of its own.
pub const CORE_JUDGED: &str = "Papote has no permissions of its own: its tools, the programs \
and hosts of papote.run_trimmed included, are judged by this workspace's approval level alone, \
after its Always deny list (refused with no card). Nothing can be added to `papote`. Only the \
person changes the levels and Always deny, in Settings › Agents & models › Approval levels.";

/// Description of `papote.list_permissions`.
pub const LIST_PERMISSIONS_DESCRIPTION: &str = "What a plugin's code may reach in this \
workspace: its Granted items with their size and where each came from, and its Blocked items \
(refused at once); and this conversation's approval level with its rules, which says what you \
may do without asking: the first rule that matches an act answers it (allow, ask on a card, \
deny), the `lockedRulesFirst` rows first, then this workspace's `alwaysDeny` items (refused \
with no card), then the level's, `everythingElse` last. `plugin` is a plugin id; absent: every \
plugin added here. Papote's own tools (`papote.run_trimmed`'s programs and hosts included) have \
no permissions: the level and `alwaysDeny` alone answer them.";

/// Description of `papote.request_permission`.
pub const REQUEST_PERMISSION_DESCRIPTION: &str = "Asks for an item to be added to a plugin's \
Granted list: before you call a tool that needs it, when a result says the plugin lacks it (a \
source read again, a refusal), or for a glob (`network:https://*.docker.io`) that one access \
would not ask for. `item` is `kind:target` (`network:https://quay.io`, `program:git`, \
`files.write:${workspace}/out`); `reason` says why, and is shown to the person. Your approval \
level decides: it may add the item at once, ask the person on a card, or refuse. It is refused \
when the plugin is not added here, when the item is already granted, and, with no card, when \
the person blocked it: only then, or when your level refuses, is it for the person to add in \
the plugin's settings. One item per call. A file item applies once the plugin restarts \
(papote__restart_plugin). What a tool reaches while it runs is asked for by Papote itself: do \
not ask ahead for what already works. Papote itself (`papote`) has no permissions to add: its \
tools are judged by your approval level alone.";

/// The `inputSchema` of `papote.list_permissions`.
pub fn list_permissions_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "plugin": {
                "type": "string",
                "description": "A plugin id. Absent: every plugin added here."
            }
        },
        "additionalProperties": false
    })
}

/// The `inputSchema` of `papote.request_permission`.
pub fn request_permission_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "plugin": { "type": "string", "description": "The plugin's id." },
            "item": {
                "type": "string",
                "description": "`kind:target`, a value or a glob: program, files.read, files.write, files.cache, network, page, embed, secret or capability."
            },
            "reason": { "type": "string", "description": "Why the plugin needs it: shown to the person." }
        },
        "required": ["plugin", "item", "reason"],
        "additionalProperties": false
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListInput {
    #[serde(default)]
    plugin: Option<String>,
}

/// Checks a `papote.list_permissions` call: the owner it names, or `None` for all.
///
/// # Errors
/// An `invalid params` sentence for an unknown key or an id that is none.
pub fn parse_list(input: &Value) -> Result<Option<String>, String> {
    let empty = json!({});
    let input = if input.is_null() { &empty } else { input };
    let i: ListInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    if let Some(plugin) = &i.plugin {
        check_owner(plugin)?;
    }
    Ok(i.plugin)
}

/// A checked `papote.request_permission` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRequest {
    /// The plugin's id; never [`CORE_ID`], which has nothing to add ([`CORE_JUDGED`]).
    pub plugin: String,
    /// What is asked: a value or a glob of a kind a plugin may be granted.
    pub item: Item,
    /// Why, as the agent wrote it, cut to [`REASON_MAX`] characters.
    pub reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestInput {
    plugin: String,
    item: String,
    reason: String,
}

fn check_owner(plugin: &str) -> Result<(), String> {
    GrantOwner::parse(plugin)
        .map(|_| ())
        .map_err(|e| format!("invalid params: plugin: {e}"))
}

/// Whether a plugin may be granted an item of `kind`: what its code reaches. The rest of the
/// kinds are acts a level judges (a tool, a settings change), not permissions.
pub(crate) fn grantable(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Program
            | Kind::FilesRead
            | Kind::FilesWrite
            | Kind::FilesCache
            | Kind::Network
            | Kind::Page
            | Kind::Embed
            | Kind::Secret
            | Kind::Capability
    )
}

/// Checks a `papote.request_permission` call: the owner is a plugin id, the item parses and is
/// one a plugin may be granted, the reason is given.
///
/// # Errors
/// An `invalid params` sentence naming the field; [`CORE_JUDGED`] for `papote`, which has no
/// permissions to add.
pub fn parse_request(input: &Value) -> Result<PermissionRequest, String> {
    let i: RequestInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    check_owner(&i.plugin)?;
    if i.plugin == CORE_ID {
        return Err(CORE_JUDGED.to_owned());
    }
    let item = Item::parse(&i.item).map_err(|e| format!("invalid params: item: {e}"))?;
    if !grantable(item.kind()) {
        return Err(format!(
            "invalid params: item: {item} is not something a plugin is granted ({} is judged by \
             your approval level, not given to a plugin)",
            item.kind()
        ));
    }
    if item.kind() == Kind::Secret && !item.target().starts_with(&format!("{}/", i.plugin)) {
        return Err(format!(
            "invalid params: item: a plugin's secret is written secret:{}/<name>",
            i.plugin
        ));
    } else if item.kind() == Kind::Network && item.is_glob() {
        // What a manifest may ask for, and so what the runner and the proxy enforce.
        check_network(item.target()).map_err(|e| format!("invalid params: item: {item}: {e}"))?;
    }
    let reason = i.reason.trim();
    if reason.is_empty() {
        return Err("invalid params: reason: say why the plugin needs it".into());
    }
    Ok(PermissionRequest {
        plugin: i.plugin,
        item,
        reason: reason.chars().take(REASON_MAX).collect(),
    })
}

/// Where an item stands against an owner's lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Granted already: something in Granted covers all of it (a value: the most precise
    /// item that covers it grants it).
    Granted,
    /// The person blocked it: Blocked covers it.
    Blocked,
    /// In neither list.
    Open,
}

/// Where `item`, a value or a glob, stands against `granted` and `blocked`. A value is judged as
/// an access is (the most precise item wins, a tie goes to Blocked); a glob is Blocked when a
/// blocked item covers all of it, Granted when a granted item does.
pub fn standing(item: &Item, granted: &[Item], blocked: &[Item]) -> Standing {
    if let Ok(act) = Act::new(item.clone()) {
        let lists = ItemLists {
            granted: granted.to_vec(),
            blocked: blocked.to_vec(),
        };
        return match lists.decide(&act) {
            Decision::Granted => Standing::Granted,
            Decision::Blocked => Standing::Blocked,
            Decision::NotListed => Standing::Open,
        };
    }
    if blocked.iter().any(|b| b.covers(item)) {
        Standing::Blocked
    } else if granted.iter().any(|g| g.covers(item)) {
        Standing::Granted
    } else {
        Standing::Open
    }
}

/// The gate card's data for a request the level asks about.
pub fn confirmation(request: &PermissionRequest, size: Size) -> ConfirmationData {
    let who = format!("`{}`", request.plugin);
    let reason: String = request.reason.lines().map(|l| format!("> {l}\n")).collect();
    let applies = if request.item.kind().is_files() {
        "\n\nA file item applies once the plugin reloads."
    } else {
        ""
    };
    let action: String = format!("Add a permission to {}", request.plugin)
        .chars()
        .take(ACTION_MAX)
        .collect();
    ConfirmationData {
        source: ConfirmSource::Gate,
        action,
        details: format!(
            "{who} would be able to: **{}** ({} permission, `{}`). The agent gave this reason, \
             in its own words:\n\n{reason}{applies}",
            request.item.words(),
            size,
            request.item,
        ),
        why: ConfirmWhy::GrantsReach,
        tool: Some(REQUEST_PERMISSION.to_owned()),
        host: None,
        first_use: false,
        plugin: None,
        target: None,
        warnings: Vec::new(),
        type_to_confirm: None,
        choices: Vec::new(),
        plans: None,
    }
}

/// One item of a list, with its size and, for Granted, where it came from.
pub struct Listed {
    /// The item as written.
    pub item: Item,
    /// Who or what added it; `None` for Blocked.
    pub origin: Option<GrantOrigin>,
}

/// What one owner's lists hold, for [`listing`].
pub struct OwnerLists {
    /// A plugin id.
    pub owner: String,
    /// Granted, in order.
    pub granted: Vec<Listed>,
    /// Blocked.
    pub blocked: Vec<Item>,
}

/// The text `papote.list_permissions` answers: each owner's Granted and Blocked items, and the
/// conversation's level with its rules and its workspace's Always deny list, with a line saying
/// that Papote's own tools have no lists ([`CORE_JUDGED`]).
///
/// # Errors
/// A sentence for the model when a part cannot be written as JSON, rather than a list that
/// silently lacks it.
pub fn listing(
    owners: &[OwnerLists],
    (level, always_deny): (&ApprovalLevel, &[Item]),
    sizes: &RiskSizes,
) -> Result<String, String> {
    let unwritable = |e: serde_json::Error| format!("the permissions could not be written: {e}");
    let owners: Vec<Value> = owners
        .iter()
        .map(|o| {
            let granted: Vec<Value> = o
                .granted
                .iter()
                .map(|g| {
                    let mut v = json!({
                        "item": g.item.to_string(),
                        "says": g.item.words(),
                        "size": sizes.size_of(&g.item).to_string(),
                    });
                    if let (Some(origin), Some(map)) = (&g.origin, v.as_object_mut()) {
                        map.insert("origin".into(), serde_json::to_value(origin)?);
                    }
                    Ok(v)
                })
                .collect::<Result<_, serde_json::Error>>()?;
            let blocked: Vec<String> = o.blocked.iter().map(Item::to_string).collect();
            Ok(json!({ "plugin": o.owner, "granted": granted, "blocked": blocked }))
        })
        .collect::<Result<_, serde_json::Error>>()
        .map_err(unwritable)?;
    let level = serde_json::to_value(level).map_err(unwritable)?;
    // The two rows no level stores, since none can change them: without them a level that
    // allows `plugin.grant:*` would read as adding a large item with no card.
    let locked = serde_json::to_value(locked_rules()).map_err(unwritable)?;
    let denied: Vec<String> = always_deny.iter().map(Item::to_string).collect();
    let all = json!({
        "permissions": owners,
        "papote": CORE_JUDGED,
        "lockedRulesFirst": locked,
        "alwaysDeny": denied,
        "approvalLevel": level,
    });
    serde_json::to_string_pretty(&all).map_err(unwritable)
}

/// The text of a request that was applied.
pub fn granted_text(request: &PermissionRequest, changed: bool, asked: bool) -> String {
    let mut text = if changed {
        format!("Granted: {} for {}.", request.item, request.plugin)
    } else {
        format!("Already granted: {} for {}.", request.item, request.plugin)
    };
    if request.item.kind().is_files() {
        text.push_str(
            " A file item applies once the plugin restarts: call papote__restart_plugin.",
        );
    }
    if !asked {
        text.push_str(" (Not asked: your approval level lets this through.)");
    }
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    fn req(plugin: &str, item: &str) -> Result<PermissionRequest, String> {
        parse_request(&json!({ "plugin": plugin, "item": item, "reason": "to pull an image" }))
    }

    #[test]
    fn a_request_names_a_plugin_an_item_and_a_reason() {
        let r = req("docker", "network:https://quay.io").unwrap();
        assert_eq!(r.plugin, "docker");
        assert_eq!(r.item.to_string(), "network:https://quay.io");
        assert!(
            req("docker", "network:https://*.docker.io")
                .unwrap()
                .item
                .is_glob()
        );
        assert!(parse_request(&json!({ "plugin": "docker", "item": "program:git" })).is_err());
        let blank = json!({ "plugin": "docker", "item": "program:git", "reason": "  " });
        assert!(parse_request(&blank).unwrap_err().contains("reason"));
        let extra = json!({ "plugin": "docker", "item": "program:git", "reason": "x", "y": 1 });
        assert!(parse_request(&extra).is_err());
    }

    #[test]
    fn an_item_that_is_not_a_permission_is_refused() {
        assert!(req("docker", "nonsense").is_err());
        assert!(
            req("docker", "tool:git.push")
                .unwrap_err()
                .contains("not something")
        );
        assert!(
            req("docker", "plugin.grant:docker:program:git")
                .unwrap_err()
                .contains("not something")
        );
        assert!(req("Bad Id", "program:git").is_err());
    }

    #[test]
    fn a_network_glob_for_a_plugin_is_a_leading_wildcard_label_as_in_a_manifest() {
        assert!(req("gh", "network:https://*.githubusercontent.com").is_ok());
        assert!(req("gh", "network:https://*.blob.core.windows.net").is_ok());
        for (bad, says) in [
            ("network:*", "a wildcard entry is"),
            ("network:https://*", "whole first label"),
            ("network:https://*.com", "two labels"),
            ("network:https://*.co.uk", "public suffix"),
            ("network:tcp://*.example.com:22", "tcp:// takes no wildcard"),
        ] {
            let fault = req("gh", bad).unwrap_err();
            assert!(fault.contains(says), "{bad}: {fault}");
        }
        // An exact host is read as before.
        assert!(req("gh", "network:https://api.github.com").is_ok());
    }

    #[test]
    fn papote_has_no_permissions_to_ask_for() {
        for item in ["program:cargo", "network:https://crates.io", "program:*"] {
            let refused = req("papote", item).unwrap_err();
            assert_eq!(refused, CORE_JUDGED, "{item}");
        }
        assert!(CORE_JUDGED.contains("Settings › Agents & models › Approval levels"));
    }

    #[test]
    fn a_secret_is_the_plugins_own() {
        assert!(req("git", "secret:git/token").is_ok());
        assert!(req("git", "secret:docker/token").is_err());
    }

    #[test]
    fn the_card_says_what_it_lets_happen_and_the_agents_reason() {
        let r = req("docker", "network:https://quay.io").unwrap();
        let data = confirmation(&r, Size::Small);
        assert_eq!(data.source, ConfirmSource::Gate);
        assert_eq!(data.tool.as_deref(), Some(REQUEST_PERMISSION));
        assert_eq!(data.why, ConfirmWhy::GrantsReach);
        assert!(data.details.contains("quay.io"), "{}", data.details);
        assert!(
            data.details.contains("> to pull an image"),
            "{}",
            data.details
        );
    }

    #[test]
    fn an_item_stands_against_the_lists_as_an_access_does() {
        let item = |t: &str| Item::parse(t).unwrap();
        let granted = [item("network:https://*.docker.io"), item("program:git")];
        let blocked = [item("network:https://evil.docker.io")];
        let at = |t: &str| standing(&item(t), &granted, &blocked);
        assert_eq!(at("program:git"), Standing::Granted);
        assert_eq!(at("program:cargo"), Standing::Open);
        assert_eq!(at("network:https://hub.docker.io"), Standing::Granted);
        assert_eq!(at("network:https://evil.docker.io"), Standing::Blocked);
        assert_eq!(at("network:https://*.docker.io"), Standing::Granted);
        assert_eq!(at("network:https://*.example.org"), Standing::Open);
        assert_eq!(
            standing(&item("program:*"), &granted, &[item("program:*")]),
            Standing::Blocked
        );
    }

    #[test]
    fn the_list_takes_no_other_key() {
        assert_eq!(parse_list(&json!({})).unwrap(), None);
        assert_eq!(parse_list(&Value::Null).unwrap(), None);
        assert_eq!(
            parse_list(&json!({ "plugin": "papote" }))
                .unwrap()
                .as_deref(),
            Some("papote")
        );
        assert!(parse_list(&json!({ "x": 1 })).is_err());
    }
}
