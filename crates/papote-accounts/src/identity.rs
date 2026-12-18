//! Who signed in (design: Connected accounts › 2, 4.2 step 6): the provider's identity
//! endpoint, called over TLS with the access token just received, read as the catalogue says.
//! An unverified `id_token` is never trusted: there is none to check here.

use crate::{ProviderOAuth, failed};
use papote_core::accounts::catalogue::EmailCheck;
use papote_core::accounts::{AccountError, AccountIdentity, Provider};
use papote_core::secret_store::SecretText;
use serde_json::Value;

/// Longest subject, email or name kept.
const MAX_FIELD: usize = 256;

/// Asks `provider`'s identity endpoint who `token` is for.
pub async fn fetch(
    oauth: &ProviderOAuth,
    provider: &'static Provider,
    token: &SecretText,
) -> Result<AccountIdentity, AccountError> {
    let url = oauth.address(provider.identity.url)?;
    let reply = oauth.net().get_bearer(&url, token).await.map_err(|e| {
        AccountError::Failed(format!(
            "Papote could not ask {} who signed in: {}",
            provider.name,
            failed(e)
        ))
    })?;
    if !(200..300).contains(&reply.status) {
        return Err(AccountError::Failed(format!(
            "{} did not say who signed in (it answered {})",
            provider.name, reply.status
        )));
    }
    read(provider, &reply.body)
}

/// The identity in `body`, as `provider`'s entry reads it.
pub fn read(provider: &Provider, body: &Value) -> Result<AccountIdentity, AccountError> {
    let spec = &provider.identity;
    let text = |key: &str| -> Option<String> {
        match body.get(key) {
            Some(Value::String(s)) => Some(s.trim().to_owned()),
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => None,
        }
        .filter(|s| !s.is_empty() && s.len() <= MAX_FIELD && !s.chars().any(char::is_control))
    };
    let subject = text(spec.subject).ok_or_else(|| {
        AccountError::Failed(format!(
            "{} did not say who signed in: its answer has no user id",
            provider.name
        ))
    })?;
    let email = spec
        .emails
        .iter()
        .filter_map(|k| text(k))
        .find(|e| e.contains('@'));
    let email_verified = match spec.verified {
        EmailCheck::Field(field) => {
            matches!(body.get(field), Some(Value::Bool(true)))
                || body.get(field).and_then(Value::as_str) == Some("true")
        }
        EmailCheck::Provider => true,
        // The tenant's administrator writes it: shown, never taken as verified.
        EmailCheck::Claimed => false,
    } && email.is_some();
    Ok(AccountIdentity {
        subject,
        email,
        email_verified,
        name: text(spec.name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::accounts::provider;
    use serde_json::json;

    #[test]
    fn each_provider_is_read_as_its_entry_says() {
        let google = provider("google").unwrap();
        let id = read(
            google,
            &json!({ "sub": "1234", "email": "Me@Gmail.com", "email_verified": true, "name": "Me" }),
        )
        .unwrap();
        assert_eq!(id.subject, "1234");
        assert_eq!(id.email.as_deref(), Some("Me@Gmail.com"));
        assert!(id.email_verified);
        let unverified = read(google, &json!({ "sub": "1", "email": "a@b.c" })).unwrap();
        assert!(!unverified.email_verified);

        let ms = provider("microsoft").unwrap();
        let id = read(
            ms,
            &json!({ "id": "abc", "mail": null, "userPrincipalName": "me@contoso.com",
                     "displayName": "Me" }),
        )
        .unwrap();
        assert_eq!(id.email.as_deref(), Some("me@contoso.com"));
        assert!(
            !id.email_verified,
            "a tenant sets the address: never verified"
        );

        let meta = provider("meta").unwrap();
        let id = read(meta, &json!({ "id": 42, "name": "Me" })).unwrap();
        assert_eq!((id.subject.as_str(), id.email), ("42", None));
        assert!(!id.email_verified, "no email, nothing verified");
        assert!(read(meta, &json!({ "name": "Me" })).is_err());
        assert!(read(meta, &json!({ "id": "a\nb" })).is_err());
    }
}
