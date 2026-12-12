//! Who a plugin's tool call is made for, as the host tells the plugin.

use crate::ids::ConversationId;

/// The conversation making a tool call, as it is at the call: what a host tells the plugin in
/// `_meta["papote/conversation"]`. Display data only: the plugin must not trust it.
#[derive(Debug, Clone, Copy)]
pub struct ConversationRef<'a> {
    /// The conversation's id.
    pub id: &'a ConversationId,
    /// Its title now; `""` when it has none.
    pub title: &'a str,
}
