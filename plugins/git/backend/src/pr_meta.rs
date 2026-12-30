//! The pull request an agent opened, as an item on its conversation (the core's
//! `conversation.meta.*`, wiki: Plugin runtime › Protocol): the conversation list shows it as a
//! pill, `#123` coloured by its state, with **Show changes** in its menu.
//!
//! - **Attached** by `git.create_pull_request` once GitHub has the pull request, or has one open
//!   for that head and base already ([`attach`]): kind [`KIND`], key `pr:<owner>/<repo>#<number>`,
//!   label `#<number>`, state `open` or `draft`, the pull request's address, its title as the
//!   tooltip, `data` `{ number, repo, head, base }` and the action `show-changes`, bound to the
//!   manifest's `shell.command` [`COMMAND`], whose handler is [`SHOW`]. A refusal of the core never
//!   fails the tool; a host that has no conversations ([`crate::host::NO_CONVERSATIONS`]) says
//!   nothing.
//! - **Attached by End → pull request too** (`finish_pr.rs`): the same item, through the same
//!   `create`. That call is the core's `<handler>.end`, not a tool call, and the host knows whose
//!   End it serves (`Caller::Ending`), so no conversation is named.
//! - **Refreshed** by `pr_states.rs`, never by a timer: by the Dashboard's Pull requests panel's own
//!   read, and by the plugin's next call once the conversation list may have been opened (at most
//!   once a minute). An item still `open` or `draft` becomes `merged` or `closed`; a failed read
//!   keeps its state.
//! - **Show changes** ([`SHOW`]) opens the Review screen on the head branch against the base, as
//!   `git.show_changes` with `show: branch` does, from the item's `data` (`{ item }` or the item).

use serde_json::{Value, json};

use crate::git::Git;
use crate::github;
use crate::host::NO_CONVERSATIONS;
use crate::show::{self, Ask, Show};

/// The item's kind.
pub const KIND: &str = "pull-request";
/// The manifest's `shell.command` the item's action runs.
pub const COMMAND: &str = "show-pr-changes";
/// That command's handler.
pub const SHOW: &str = "pull.show_changes";
/// The longest tooltip, in UTF-16 units: the core's cap on an item's title.
const TITLE_UNITS: usize = 200;

/// A pull request to show.
pub struct Pr<'a> {
    pub repository: &'a str,
    pub number: u64,
    pub url: &'a str,
    pub title: &'a str,
    pub draft: bool,
    pub head: &'a str,
    pub base: &'a str,
}

/// `pr:<owner>/<repo>#<number>`.
pub fn key(repository: &str, number: u64) -> String {
    format!("pr:{repository}#{number}")
}

/// `text` cut to `max` UTF-16 units, with `…` when it was cut.
fn cut(text: &str, max: usize) -> String {
    if text.encode_utf16().count() <= max {
        return text.to_owned();
    }
    let (mut kept, mut units) = (String::new(), 0);
    for c in text.chars() {
        units += c.len_utf16();
        if units >= max {
            break;
        }
        kept.push(c);
    }
    kept.push('…');
    kept
}

/// The state a pull request is in while open.
pub(crate) fn open_state(draft: bool) -> &'static str {
    if draft { "draft" } else { "open" }
}

/// The item for `pr` in `state`, as `conversation.meta.set` takes it.
pub fn item(pr: &Pr, state: &str) -> Value {
    json!({
        "key": key(pr.repository, pr.number),
        "kind": KIND,
        "label": format!("#{}", pr.number),
        "state": state,
        "url": pr.url,
        "title": cut(&github::said(pr.title), TITLE_UNITS),
        "data": { "number": pr.number, "repo": pr.repository, "head": pr.head, "base": pr.base },
        "actions": [{ "id": "show-changes", "label": "Show changes", "command": COMMAND }],
    })
}

/// Attaches the pull request to the conversation whose tool call is running. Some(why) when the
/// core refused or could not, for the tool's answer to say; None when it did, or the host keeps no
/// conversations.
pub fn attach(git: &mut Git, pr: &Pr) -> Option<String> {
    let params = json!({ "item": item(pr, open_state(pr.draft)) });
    match git.conversation("conversation.meta.set", &params) {
        Ok(_) => None,
        Err(why) if why == NO_CONVERSATIONS => None,
        Err(why) => Some(why),
    }
}

/// Attaches the pull request `create_pull_request` opened (its `answer`, which says why under
/// `conversationItem` when the core refused).
pub fn attach_answer(git: &mut Git, repository: &str, title: &str, answer: &mut Value) {
    let (Some(number), Some(url), Some(head), Some(base)) =
        (answer["number"].as_u64(), answer["url"].as_str(), answer["head"].as_str(), answer["base"].as_str())
    else {
        return;
    };
    let pr = Pr { repository, number, url, title, draft: answer["draft"] == json!(true), head, base };
    if let Some(why) = attach(git, &pr) {
        answer["conversationItem"] = json!({ "attached": false, "reason": why });
    }
}

/// The `{ item }` a command was run with, or the item itself: its `data`.
fn data_of(params: &Value) -> &Value {
    match params.get("item") {
        Some(item) if item.is_object() => &item["data"],
        _ => &params["data"],
    }
}

/// `pull.show_changes`: `{ route }`, the Review screen on the item's head branch against its base.
/// A refusal is an error the shell shows as a toast.
pub fn show_changes(git: &mut Git, workspace: &str, params: &Value) -> Result<Value, String> {
    let data = data_of(params);
    let (Some(head), Some(base)) = (data["head"].as_str(), data["base"].as_str()) else {
        return Err("Open this from a pull request's pill in the conversation list: this command needs the pull request's head and base branches.".to_owned());
    };
    let place = show::open(git, workspace, None).map_err(|refused| match refused {
        show::Refused::Other(message) => message,
        show::Refused::Unborn { .. } => "The repository has no commit yet: there is nothing to compare.".to_owned(),
        show::Refused::Gone { .. } => "The main checkout is not there.".to_owned(),
    })?;
    let ask = Ask { show: Some(Show::Branch), base: Some(base.to_owned()), head: Some(head.to_owned()), rev: None };
    let shown = show::resolve(git, &place, &ask)
        .map_err(|message| format!("{message}. Fetch the pull request's branches first if this checkout does not have them."))?;
    Ok(json!({ "route": show::route(&shown.source, shown.folder.as_deref(), None) }))
}
