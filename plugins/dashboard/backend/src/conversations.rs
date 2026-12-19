//! The conversation panels' one handler, `conversations.list` (wiki: Dashboard plugin ›
//! Conversation panels): the view's way to the core's `conversation.list`
//! (`papote:plugin/conversation`.`request` in the component), which the core answers only while
//! the plugin holds `capability:conversations.read`, and refuses `-32001` otherwise.
//!
//! The params are passed on with only the request's own keys (`states`, `tag`, `since`,
//! `limit`): the core refuses any other, and `_meta`, which the host may add to a view's call, is
//! not one. The core checks their values. Its answer is passed back as it is: the view checks it
//! before drawing (views/convModel.ts). Nothing is kept here; the views list again when the core
//! tells them `conversations.changed`, which it sends them itself.

use papote_plugin_sdk::Args;
use serde_json::{Map, Value};

/// The view's handler.
pub const HANDLER: &str = "conversations.list";
/// The core's request.
pub const LIST: &str = "conversation.list";
/// The keys the core's request takes.
const KEYS: &[&str] = &["states", "tag", "since", "limit"];

/// The core's `conversation.*` requests.
pub trait Conversations {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String>;
}

/// No core (a native test that gives none): every request is refused.
pub struct NoConversations;

impl Conversations for NoConversations {
    fn request(&mut self, method: &str, _params: &Value) -> Result<Value, String> {
        Err(format!("{method}: no core answers here"))
    }
}

/// `conversations.list`: the core's `conversation.list` with the params' own keys, or why not.
pub fn list(core: &mut dyn Conversations, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(KEYS)?;
    let mut sent = Map::new();
    for key in KEYS {
        if let Some(v) = args.get(key) {
            sent.insert((*key).to_owned(), v.clone());
        }
    }
    core.request(LIST, &Value::Object(sent))
}

#[cfg(test)]
mod tests;
