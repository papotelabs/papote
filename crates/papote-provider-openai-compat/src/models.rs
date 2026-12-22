//! `GET /models`: the model ids a service offers, each with its entry kept whole for the
//! provider that knows what the service adds (capabilities, context length, aliases).

use crate::network::CompatNetwork;
use papote_core::provider::{ProviderError, ProviderErrorKind};
use papote_provider_http::text::read_capped;
use serde_json::Value;
use std::time::Duration;

/// One model the service listed.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteModel {
    /// Its id, as a chat-completions call names it (`data[].id`).
    pub id: String,
    /// Its whole entry as the service sent it, `id` included: the fields beyond the id differ
    /// by service and are read by the provider built on this crate.
    pub raw: Value,
}

/// The most of a model list that is read. Large lists are tens of KiB; this leaves room while
/// a body without end cannot fill the memory.
const MAX_MODELS_BODY: usize = 8 * 1024 * 1024;

/// The longest a model list may take, from sending to its last byte.
const MODELS_TIMEOUT: Duration = Duration::from_secs(30);

impl CompatNetwork {
    /// The models the service offers, in its order. Fails as a chat-completions call does
    /// (no key, refused key, rate limit, server error), and with `Other` when the answer is
    /// not a list of models. Entries without a string `id` are skipped.
    pub async fn list_models(&self) -> Result<Vec<RemoteModel>, ProviderError> {
        let url = self.config.url("models");
        let response = self
            .send(true, |client| client.get(&url).timeout(MODELS_TIMEOUT))
            .await?;
        let (body, exceeded) = read_capped(response.bytes_stream(), MAX_MODELS_BODY).await;
        if exceeded {
            return Err(ProviderError::new(
                ProviderErrorKind::Other,
                format!(
                    "the model list is longer than {} MiB",
                    MAX_MODELS_BODY / (1024 * 1024)
                ),
            ));
        }
        parse_models(&body).map_err(|e| ProviderError {
            message: self.scrubbed(&e.message),
            ..e
        })
    }
}

/// The models of a `/models` body: `{"data": [{"id": ...}, ...]}`, or a bare list.
fn parse_models(body: &[u8]) -> Result<Vec<RemoteModel>, ProviderError> {
    let bad = |what: &str| {
        ProviderError::new(
            ProviderErrorKind::Other,
            format!("unexpected model list: {what}"),
        )
    };
    let value: Value = serde_json::from_slice(body).map_err(|_| bad("not JSON"))?;
    let entries = match value {
        Value::Array(items) => items,
        Value::Object(mut map) => match map.remove("data") {
            Some(Value::Array(items)) => items,
            _ => return Err(bad("no `data` list")),
        },
        _ => return Err(bad("not an object")),
    };
    Ok(entries
        .into_iter()
        .filter_map(|raw| {
            let id = raw.get("id")?.as_str()?.to_owned();
            Some(RemoteModel { id, raw })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_data_list_or_a_bare_one_keeping_each_entry() {
        let body = json!({"object": "list", "data": [
            {"id": "m-large", "capabilities": {"function_calling": true}},
            {"name": "no id"},
            {"id": 7},
            {"id": "m-small"},
        ]});
        let models = parse_models(body.to_string().as_bytes()).unwrap();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["m-large", "m-small"]);
        assert_eq!(models[0].raw["capabilities"]["function_calling"], true);
        let bare = parse_models(br#"[{"id":"x"}]"#).unwrap();
        assert_eq!(bare[0].id, "x");
    }

    #[test]
    fn anything_else_is_an_error() {
        for body in [&b"nope"[..], b"{}", b"{\"data\":{}}", b"42"] {
            let e = parse_models(body).unwrap_err();
            assert_eq!(e.kind, ProviderErrorKind::Other);
            assert!(
                e.message.starts_with("unexpected model list"),
                "{}",
                e.message
            );
        }
    }
}
