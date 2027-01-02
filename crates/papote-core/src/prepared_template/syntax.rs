//! Which language a stored template is written in.

use super::legacy::legacy_to_jinja;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use ts_rs::TS;

/// The syntax of a template: the `syntax` marker beside a prompt. A prompt with no marker is
/// [`Legacy`](TemplateSyntax::Legacy) (`{fact}` placeholders, `{{` and `}}` for a brace) and is
/// converted on read; only the new editor writes `"jinja"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum TemplateSyntax {
    /// `{fact}` placeholders: what every template was before MiniJinja.
    #[default]
    Legacy,
    /// MiniJinja.
    Jinja,
}

impl TemplateSyntax {
    /// Whether this is the old syntax: what `skip_serializing_if` asks, so an absent marker
    /// stays absent.
    pub fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

/// `prompt` as a MiniJinja template: converted when `syntax` is legacy, as it is otherwise.
/// Converting is done once per read, so the result of a conversion is never converted again.
pub fn to_jinja(prompt: &str, syntax: TemplateSyntax) -> Cow<'_, str> {
    match syntax {
        TemplateSyntax::Legacy => Cow::Owned(legacy_to_jinja(prompt)),
        TemplateSyntax::Jinja => Cow::Borrowed(prompt),
    }
}
