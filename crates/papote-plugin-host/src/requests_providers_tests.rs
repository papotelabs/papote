//! `providers.status` as the host answers it: a runner gets the named provider's row (or
//! `null`), `refresh` passed through; bad params are `-32602`, an unavailable source `-32001`;
//! every other method goes on to the requests it wraps.

use super::*;
use crate::requests::{PlainRequests, plain_requests};
use crate::rpc_codes::NO_METHOD;
use async_trait::async_trait;
use papote_core::choice::ProviderKind;
use papote_core::plugin::provider_status::{ProvidersStatusSource, ProvidersStatusUnavailable};
use papote_core::provider_list::{
    KeyCheck, ProviderKeyStatus, ProviderState, ProviderStatus, ProvidersView,
};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};

/// Lists an OpenAI row whose key is saved, and counts the refreshes.
#[derive(Default)]
struct Rows {
    refreshes: AtomicU64,
}

#[async_trait]
impl ProvidersStatusSource for Rows {
    async fn list(&self, refresh: bool) -> Result<ProvidersView, ProvidersStatusUnavailable> {
        if refresh {
            self.refreshes.fetch_add(1, Ordering::SeqCst);
        }
        let openai = ProviderStatus {
            id: "openai".into(),
            label: "OpenAI API".into(),
            kind: ProviderKind::Api,
            state: ProviderState::Available,
            detail: "a key is saved in Papote (not checked)".into(),
            models: Vec::new(),
            detected_models: Vec::new(),
            is_default: false,
            default_reason: None,
            problem: None,
            key: Some(ProviderKeyStatus {
                variable: "OPENAI_API_KEY".into(),
                check: KeyCheck::SAVED,
            }),
        };
        Ok(ProvidersView {
            providers: vec![openai],
            detected_at: None,
            forced_by: None,
            saved_default: None,
        })
    }
}

/// The wrapper, for plugin `openai`'s runner, over requests that answer every other method
/// `-32601`.
fn requests_with(source: ProvidersSource) -> PlainRequests {
    requests_of(source, "openai")
}

/// The same for the runner of `plugin`.
fn requests_of(source: ProvidersSource, plugin: &str) -> PlainRequests {
    let base: Requests = Arc::new(|method, _| {
        let refused = (NO_METHOD, format!("the core answers no {method:?}"));
        plain(async move { Err(refused) })
    });
    let plugin = PluginId::parse(plugin).unwrap_or_else(|e| panic!("{e}"));
    plain_requests(with_providers(base, source, plugin))
}

#[tokio::test]
async fn a_runner_gets_the_row_it_names_or_null() -> Result<(), String> {
    let rows = Arc::new(Rows::default());
    let requests = requests_with(ProvidersSource(rows.clone()));
    let asked = requests(PROVIDERS_STATUS.into(), json!({ "id": "openai" })).await;
    let answer = asked.map_err(|e| format!("{e:?}"))?;
    assert_eq!(answer["provider"]["id"], "openai");
    assert_eq!(answer["provider"]["state"], "available");
    assert_eq!(
        answer["provider"]["key"],
        json!({ "variable": "OPENAI_API_KEY", "variableSet": false, "saved": true })
    );
    assert_eq!(rows.refreshes.load(Ordering::SeqCst), 0, "nothing runs");
    // A provider the list has no row of: `null`, not an error, so a later one needs nothing.
    let asked = requests(PROVIDERS_STATUS.into(), json!({ "id": "mistral" })).await;
    assert_eq!(asked, Ok(json!({ "provider": null })));
    Ok(())
}

#[tokio::test]
async fn refresh_reaches_the_source() -> Result<(), String> {
    let rows = Arc::new(Rows::default());
    let requests = requests_with(ProvidersSource(rows.clone()));
    let params = json!({ "id": "openai", "refresh": true });
    let answer = requests(PROVIDERS_STATUS.into(), params).await;
    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(rows.refreshes.load(Ordering::SeqCst), 1);
    Ok(())
}

#[tokio::test]
async fn another_plugins_refresh_is_ignored_and_answered_the_row() -> Result<(), String> {
    let rows = Arc::new(Rows::default());
    let requests = requests_of(ProvidersSource(rows.clone()), "mistral");
    let params = json!({ "id": "openai", "refresh": true });
    let answer = requests(PROVIDERS_STATUS.into(), params).await;
    let answer = answer.map_err(|e| format!("{e:?}"))?;
    assert_eq!(answer["provider"]["id"], "openai");
    assert_eq!(rows.refreshes.load(Ordering::SeqCst), 0, "no Detect run");
    Ok(())
}

#[tokio::test]
async fn bad_params_and_an_unavailable_source_are_refused() -> Result<(), String> {
    let rows = Arc::new(Rows::default());
    let requests = requests_with(ProvidersSource(rows.clone()));
    for bad in [
        json!({}),
        json!({ "id": 1 }),
        json!({ "id": "openai", "refresh": "yes" }),
        json!([1]),
        Value::Null,
    ] {
        let answer = requests(PROVIDERS_STATUS.into(), bad.clone()).await;
        assert!(matches!(answer, Err((INVALID_PARAMS, _))), "{bad}");
    }
    assert_eq!(rows.refreshes.load(Ordering::SeqCst), 0);
    // A host without the server's source (tests, an embedder): "not available".
    let requests = requests_with(ProvidersSource::default());
    let answer = requests(PROVIDERS_STATUS.into(), json!({ "id": "openai" })).await;
    assert!(matches!(answer, Err((REFUSED, m)) if m.contains("providers")));
    Ok(())
}

#[tokio::test]
async fn other_methods_go_on_to_the_wrapped_requests() {
    let requests = requests_with(ProvidersSource(Arc::new(Rows::default())));
    let answer = requests("providers.list".into(), json!({})).await;
    assert!(matches!(answer, Err((NO_METHOD, _))), "{answer:?}");
    let answer = requests("providers.setKey".into(), json!({ "provider": "openai" })).await;
    assert!(matches!(answer, Err((NO_METHOD, _))), "{answer:?}");
}
