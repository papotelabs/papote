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

use crate::confirm::{ACTION_MAX, ConfirmGrant, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::permission_items::account;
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
would not ask for; not while a result says to wait for the person's answer to a card already \
shown. `item` is `kind:target` (`network:https://quay.io`, `program:git`, \
`files.write:${workspace}/out`); `reason` says why, and is shown to the person. Your approval \
level decides: it may add the item at once, ask the person on a card, or refuse. It is refused \
when the plugin is not added here, when the item is already granted, and, with no card, when \
the person blocked it: only then, or when your level refuses, is it for the person to add in \
the plugin's settings, and you say which of the two. One item per call. A file item applies once the plugin restarts \
(papote__restart_plugin). What a tool reaches while it runs is asked for by Papote itself: do \
not ask ahead for what already works. Papote itself (`papote`) has no permissions to add: its \
tools are judged by your approval level alone. An account of the person (`account:google`, or \
one account `account:google/me@gmail.com`) is asked with the plugin's `scopes`, as its manifest \
declares them: granted all or none, never a token to you.";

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
                "description": "`kind:target`, a value or a glob: program, files.read, files.write, files.cache, network, page, embed, secret, capability, or account (`account:<provider>` or `account:<provider>/<account>`, never a glob)."
            },
            "scopes": {
                "type": "array",
                "items": { "type": "string" },
                "description": "For an account only: the scopes the plugin needs, as its manifest names them (`gmail.readonly`)."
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
    /// What is asked: a value or a glob of a kind a plugin may be granted. An account is one
    /// account or the request `account:<provider>`, which the engine resolves to one before
    /// the card.
    pub item: Item,
    /// For an account: the scopes asked, as the catalogue names them, granted all or none.
    /// Empty for any other kind.
    pub scopes: Vec<String>,
    /// Why, as the agent wrote it, cut to [`REASON_MAX`] characters.
    pub reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestInput {
    plugin: String,
    item: String,
    #[serde(default)]
    scopes: Option<Vec<String>>,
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
            | Kind::Account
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
    let scopes = match (item.kind(), i.scopes) {
        (Kind::Account, scopes) => account_scopes(&item, &scopes.unwrap_or_default())
            .map_err(|e| format!("invalid params: item: {e}"))?,
        (_, None) => Vec::new(),
        (_, Some(_)) => {
            return Err(format!(
                "invalid params: scopes: `scopes` is for an account, not {item}"
            ));
        }
    };
    let reason = i.reason.trim();
    if reason.is_empty() {
        return Err("invalid params: reason: say why the plugin needs it".into());
    }
    Ok(PermissionRequest {
        plugin: i.plugin,
        item,
        scopes,
        reason: reason.chars().take(REASON_MAX).collect(),
    })
}

/// An account request names one account or a provider, never a glob: a grant is one account.
/// The provider is the catalogue's and the scopes read as a manifest's do.
fn account_scopes(item: &Item, scopes: &[String]) -> Result<Vec<String>, String> {
    if item.is_glob() {
        return Err(format!(
            "{item}: a plugin is granted one account (`account:google/me@gmail.com`), or ask \
             for `account:<provider>`"
        ));
    }
    let provider = account::provider_of(item)?;
    account::check_scopes(provider, scopes).map_err(|e| format!("{item}: {e}"))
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

/// The gate card's data for a request the level asks about; `plugin_name` is the plugin's name
/// from its manifest when it is found.
pub fn confirmation(
    request: &PermissionRequest,
    size: Size,
    plugin_name: Option<&str>,
) -> ConfirmationData {
    let said = "The agent gave this reason, in its own words";
    let mut data = asking(request, size, said, plugin_name);
    data.tool = Some(REQUEST_PERMISSION.to_owned());
    data
}

/// The card a plugin's own request for an account raises while it serves an agent's tool call
/// (a reference it sent without a grant, or `account.ensure`; design: Connected accounts › 5.3):
/// the account card's words, the plugin's `why` quoted as its own, `source: "plugin"` with the
/// plugin named, so it is answered apart from the turn and closes with the call.
pub fn plugin_account_confirmation(
    request: &PermissionRequest,
    size: Size,
    plugin_name: &str,
) -> ConfirmationData {
    let said = "The plugin says why, in its own words";
    let mut data = asking(request, size, said, Some(plugin_name));
    data.source = ConfirmSource::Plugin;
    data.plugin = Some(crate::confirm::ConfirmPlugin {
        id: request.plugin.clone(),
        name: plugin_name.to_owned(),
    });
    data
}

/// The card's data for `request` at `size`, its reason introduced by `said`, its action naming
/// the plugin by `plugin_name` when known, else by its id.
fn asking(
    request: &PermissionRequest,
    size: Size,
    said: &str,
    plugin_name: Option<&str>,
) -> ConfirmationData {
    let who = format!("`{}`", request.plugin);
    let reason: String = request.reason.lines().map(|l| format!("> {l}\n")).collect();
    let applies = if request.item.kind().is_files() {
        "\n\nA file item applies once the plugin reloads."
    } else {
        ""
    };
    let shown = plugin_name.unwrap_or(&request.plugin);
    let action: String = format!("Add a permission to {shown}")
        .chars()
        .take(ACTION_MAX)
        .collect();
    let what = format!(
        "{who} would be able to: **{}** ({} permission, `{}`)",
        request.item.words(),
        size,
        request.item,
    );
    let what = match account_lines(request, &who) {
        Some(lines) => format!("{what}{lines}\n\n"),
        None => format!("{what}. "),
    };
    let grant = ConfirmGrant {
        plugin: request.plugin.clone(),
        plugin_name: plugin_name.map(str::to_owned),
        item: request.item.to_string(),
        says: account::words_with_scopes(&request.item, &request.scopes),
        size,
        reason: request.reason.clone(),
    };
    ConfirmationData {
        account_card: request.item.kind() == Kind::Account,
        grant: Some(Box::new(grant)),
        ..ConfirmationData::of(
            ConfirmSource::Gate,
            action,
            format!("{what}{said}:\n\n{reason}{applies}"),
            ConfirmWhy::GrantsReach,
        )
    }
}

/// What an account's card says beyond the item (design: Connected accounts › 5.3): each scope
/// in the catalogue's words with its size, that the grant takes them all or none, that Papote
/// keeps the sign-in, and the only hosts the plugin's requests with the account reach. `None`
/// for another kind.
fn account_lines(request: &PermissionRequest, who: &str) -> Option<String> {
    let provider = account::provider_of(&request.item).ok()?;
    let scopes: String = if request.scopes.is_empty() {
        " to know who you are, nothing more".to_owned()
    } else {
        let sized = request
            .scopes
            .iter()
            .zip(account::scope_words(provider, &request.scopes));
        let lines: String = sized
            .map(|(scope, words)| format!("\n- **{words}** ({})", provider.scope_size(scope)))
            .collect();
        format!(" to:{lines}\n\nIt gets all of these or none")
    };
    Some(format!(
        "{scopes}. Papote keeps the sign-in: {who} never sees your password or tokens. Its \
         requests that use this account reach only {}.",
        provider.api_hosts.join(", ")
    ))
}

/// One item of a list, with its size and, for Granted, where it came from.
pub struct Listed {
    /// The item as written.
    pub item: Item,
    /// Who or what added it; `None` for Blocked.
    pub origin: Option<GrantOrigin>,
    /// For an account: the scopes granted with it. Empty otherwise.
    pub scopes: Vec<String>,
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
                        "says": account::words_with_scopes(&g.item, &g.scopes),
                        "size": sizes.size_of_account(&g.item, &g.scopes).to_string(),
                    });
                    if let (Some(origin), Some(map)) = (&g.origin, v.as_object_mut()) {
                        map.insert("origin".into(), serde_json::to_value(origin)?);
                    }
                    if let (Kind::Account, Some(map)) = (g.item.kind(), v.as_object_mut()) {
                        map.insert("scopes".into(), json!(g.scopes));
                    }
                    Ok(v)
                })
                .collect::<Result<_, serde_json::Error>>()?;
            let blocked: Vec<String> = o.blocked.iter().map(Item::to_string).collect();
            Ok(json!({ "plugin": o.owner, "granted": granted, "blocked": blocked }))
        })
        .collect::<Result<_, serde_json::Error>>()
        .map_err(unwritable)?;
    let quiet = level.never_asks();
    let level = serde_json::to_value(level).map_err(unwritable)?;
    // The rows no level stores, since none can change them: without them a level that allows
    // `plugin.grant:*` would read as adding a large item with no card. None on a level that
    // never asks, which they do not apply to.
    let rows = if quiet { Vec::new() } else { locked_rules() };
    let locked = serde_json::to_value(rows).map_err(unwritable)?;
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
    let with = if request.item.kind() == Kind::Account && !request.scopes.is_empty() {
        format!(", with the scopes {}", request.scopes.join(", "))
    } else {
        String::new()
    };
    let mut text = if changed {
        format!("Granted: {} for {}{with}.", request.item, request.plugin)
    } else {
        format!(
            "Already granted: {} for {}{with}.",
            request.item, request.plugin
        )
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
#[path = "permission_tools_tests.rs"]
mod tests;
