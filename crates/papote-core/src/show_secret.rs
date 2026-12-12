//! `papote.show_secret`: the person sees a secret of the store; the agent never does. Its
//! `secret` card holds the reference only, never the value; the call's result says it was
//! shown. The core checks, from the plugin's recorded grant, that the secret is declared, and
//! from the secret store that it is set, before it shows the card.
//!
//! When the person presses **Show** or **Copy**, the shell asks the value with
//! `secrets.reveal` ([`crate::engine::Engine::reveal_secret`]): it goes to that window only,
//! in the answer, and the card's outcome `{ shown, copied }` is saved and published. A locked
//! store is [`LOCKED`], never [`NOT_SET`].

use crate::plugin::names::PluginId;
use crate::plugin::secrets::REFERENCE_PREFIX;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// Dotted name of the tool.
pub const SHOW_SECRET: &str = "papote.show_secret";

/// The tool's description for the model.
pub const SHOW_SECRET_DESCRIPTION: &str = "Show the person a secret from Papote's secret store \
(`secret:<plugin id>/<secret id>`, a secret the plugin declares). You never get the value and \
cannot ask for it. Use it instead of printing a token or a password.";

/// Most characters of `label`.
pub const LABEL_MAX: usize = 80;

/// The result once the card is shown.
pub const SHOWN: &str = "Shown to the person. You do not have the value and cannot ask for it.";
/// The error for a reference to no declared secret.
pub const UNKNOWN_REFERENCE: &str = "unknown secret reference";
/// The error for a declared secret with no value (no card is shown).
pub const NOT_SET: &str = "secret is not set";
/// The error for a text that is no `secret:` reference (a file, a variable, a command).
pub const NOT_A_REFERENCE: &str = "not a store reference";
/// The error while the secret store is locked (no card is shown; the person is told).
pub const LOCKED: &str =
    "the secret store is locked: the person must unlock it before the secret can be shown";

/// `secret` outcome: what the person did with the value. Set on the first press, then each
/// flag stays `true`. No `status`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SecretOutcome {
    /// **Show** was pressed at least once.
    pub shown: bool,
    /// **Copy** was pressed at least once.
    pub copied: bool,
}

/// Which button of a `secret` card the person pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SecretRevealAction")]
pub enum RevealAction {
    /// **Show**: the shell displays it, at most 30 s.
    Show,
    /// **Copy**: the shell puts it on the clipboard, cleared after 30 s if unchanged.
    Copy,
}

impl RevealAction {
    /// For Activity: what was done with the value.
    pub fn done(self) -> &'static str {
        match self {
            Self::Show => "shown to the person",
            Self::Copy => "copied by the person",
        }
    }
}

/// `secret` data: the reference, never a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SecretCardData {
    /// The name shown to the person, e.g. `GitHub token`.
    pub label: String,
    /// `secret:<plugin id>/<secret id>`.
    pub secret: String,
}

/// What a reference names, once its shape is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretRef {
    /// `secret:<plugin id>/<secret id>`.
    Plugin(PluginId, String),
    /// `secret:workspace/<id>`: *proposed* in the wiki, with no store behind it.
    Workspace(String),
}

/// The `inputSchema` of `papote.show_secret`.
pub fn show_secret_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["label", "secret"],
        "properties": {
            "label": { "type": "string", "minLength": 1, "maxLength": LABEL_MAX,
                "description": "Name for the person, e.g. 'GitHub token'." },
            "secret": { "type": "string", "pattern": "^secret:[a-z0-9][a-z0-9-]*/[A-Za-z0-9._-]+$",
                "description": "secret:<plugin id>/<secret id>." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    label: String,
    secret: String,
}

/// Reads a `papote.show_secret` call: its data and what the reference names. The error text
/// goes to the model.
pub fn parse_show_secret(input: &Value) -> Result<(SecretCardData, SecretRef), String> {
    let Input { label, secret } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let label = label.trim().to_owned();
    if label.is_empty() || label.chars().count() > LABEL_MAX {
        return Err(format!(
            "invalid params: label must be 1 to {LABEL_MAX} characters"
        ));
    }
    let named = parse_reference(&secret)?;
    Ok((SecretCardData { label, secret }, named))
}

/// `secret:<owner>/<id>`, with the owner a plugin id (or `workspace`) and the id of
/// `[A-Za-z0-9._-]+`. The error text goes to the model.
pub fn parse_reference(text: &str) -> Result<SecretRef, String> {
    let Some(rest) = text.strip_prefix(REFERENCE_PREFIX) else {
        return Err(NOT_A_REFERENCE.into());
    };
    let Some((owner, id)) = rest.split_once('/') else {
        return Err(UNKNOWN_REFERENCE.into());
    };
    let id_ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !id_ok {
        return Err(UNKNOWN_REFERENCE.into());
    }
    if owner == "workspace" {
        return Ok(SecretRef::Workspace(id.to_owned()));
    }
    let plugin = PluginId::parse(owner).map_err(|_| UNKNOWN_REFERENCE.to_owned())?;
    Ok(SecretRef::Plugin(plugin, id.to_owned()))
}

/// The card's plain text.
pub fn fallback(data: &SecretCardData) -> String {
    format!(
        "Secret: {} ({}), shown to the person on request.",
        data.label, data.secret
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(secret: &str) -> Result<(SecretCardData, SecretRef), String> {
        parse_show_secret(&json!({ "label": "GitHub token", "secret": secret }))
    }

    #[test]
    fn a_reference_is_checked() {
        let (data, named) = call("secret:github/token").unwrap();
        assert_eq!(data.label, "GitHub token");
        assert_eq!(
            named,
            SecretRef::Plugin(PluginId::parse("github").unwrap(), "token".into())
        );
        assert_eq!(
            fallback(&data),
            "Secret: GitHub token (secret:github/token), shown to the person on request."
        );
        assert_eq!(
            call("secret:workspace/db").unwrap().1,
            SecretRef::Workspace("db".into())
        );
        assert_eq!(call("ghp_123"), Err(NOT_A_REFERENCE.into()));
        assert_eq!(call("env:GITHUB_TOKEN"), Err(NOT_A_REFERENCE.into()));
        for bad in [
            "secret:github",
            "secret:github/",
            "secret:Git/x",
            "secret:git/a/b",
        ] {
            assert_eq!(call(bad), Err(UNKNOWN_REFERENCE.into()), "{bad}");
        }
        assert!(parse_show_secret(&json!({ "label": "", "secret": "secret:a/b" })).is_err());
    }
}
