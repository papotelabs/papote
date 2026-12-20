//! `provider.status` as the host answers it: a runner reads its own provider only (another id
//! is refused before the source is asked), `refresh` passed through; bad params are `-32602`,
//! an unavailable source `-32001`, a native plugin `-32601`.

use crate::requests::{
    Declared, LockedReads, PlainRequests, RunnerSources, native, plain_requests, runner,
};
use crate::requests_secret::NativeSecrets;
use crate::rpc_codes::{INVALID_PARAMS, NO_METHOD, REFUSED};
use crate::sandbox::{ProviderSource, Secrets};
use async_trait::async_trait;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::provider_status::{
    ModelsFrom, PROVIDER_STATUS, ProviderKey, ProviderPluginStatus, ProviderStatusSource,
    ProviderStatusUnavailable,
};
use papote_core::provider_list::{KeyFound, ProviderState};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// Answers a fixed status for any id, and records each ask.
#[derive(Default)]
struct Fixed {
    asked: Mutex<Vec<(String, bool)>>,
}

impl Fixed {
    fn asked(&self) -> Vec<(String, bool)> {
        self.asked.lock().map(|a| a.clone()).unwrap_or_default()
    }
}

#[async_trait]
impl ProviderStatusSource for Fixed {
    async fn status(
        &self,
        provider: &str,
        refresh: bool,
    ) -> Result<ProviderPluginStatus, ProviderStatusUnavailable> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push((provider.to_owned(), refresh));
        }
        Ok(ProviderPluginStatus {
            provider: provider.to_owned(),
            label: "Mistral".into(),
            state: ProviderState::Available,
            detail: "MISTRAL_API_KEY is set (not checked)".into(),
            problem: None,
            is_default: false,
            key: ProviderKey {
                found: KeyFound::Env,
                variable: "MISTRAL_API_KEY".into(),
                secret: "apiKey".into(),
            },
            models: Vec::new(),
            models_from: ModelsFrom::BuiltIn,
            list_failed: None,
            tiers: Vec::new(),
            detected_at: None,
        })
    }
}

fn runner_of(plugin: &str, providers: ProviderSource) -> Result<PlainRequests, String> {
    let ws = || WorkspaceSlug::parse("main").map_err(|e| e.to_string());
    Ok(plain_requests(runner(RunnerSources {
        secrets: Secrets::default(),
        claude: Default::default(),
        providers,
        browser: Default::default(),
        terminal: crate::requests_terminal::TerminalAccess::refusing(
            ws()?,
            PluginId::parse(plugin)?,
        ),
        run: crate::requests_run::RunAccess::refusing(ws()?, PluginId::parse(plugin)?),
        conversation: crate::requests_conversation::ConversationAccess::refusing(
            ws()?,
            PluginId::parse(plugin)?,
        ),
        ws: ws()?,
        plugin: PluginId::parse(plugin)?,
        declared: Declared::default(),
        locked: LockedReads::default(),
        settings: Arc::new(|| Some(json!({}))),
        slots: Arc::new(|_, _| Box::pin(async { Ok(json!({})) })),
    })))
}

#[tokio::test]
async fn a_runner_reads_its_own_provider_named_or_not() -> Result<(), String> {
    let source = Arc::new(Fixed::default());
    let requests = runner_of("mistral", ProviderSource(source.clone()))?;
    let answer = requests(PROVIDER_STATUS.into(), json!({})).await;
    let answer = answer.map_err(|e| format!("{e:?}"))?;
    assert_eq!(answer["provider"], "mistral");
    assert_eq!(answer["key"]["found"], "env");
    let named = requests(PROVIDER_STATUS.into(), json!({ "provider": "mistral" })).await;
    assert!(named.is_ok(), "{named:?}");
    assert!(requests(PROVIDER_STATUS.into(), Value::Null).await.is_ok());
    let refresh = json!({ "refresh": true });
    assert!(requests(PROVIDER_STATUS.into(), refresh).await.is_ok());
    assert_eq!(
        source.asked(),
        [
            ("mistral".to_owned(), false),
            ("mistral".to_owned(), false),
            ("mistral".to_owned(), false),
            ("mistral".to_owned(), true),
        ]
    );
    Ok(())
}

#[tokio::test]
async fn another_providers_id_is_refused_before_the_source_is_asked() -> Result<(), String> {
    let source = Arc::new(Fixed::default());
    let requests = runner_of("mistral", ProviderSource(source.clone()))?;
    for other in ["mammouth", "claude-code", "anthropic", "MISTRAL", ""] {
        let params = json!({ "provider": other, "refresh": true });
        let answer = requests(PROVIDER_STATUS.into(), params).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.contains("reads only")),
            "{other}: {answer:?}"
        );
    }
    // The Mammouth plugin reads Mammouth, never Mistral.
    let requests = runner_of("mammouth", ProviderSource(source.clone()))?;
    let answer = requests(PROVIDER_STATUS.into(), json!({ "provider": "mistral" })).await;
    assert!(matches!(answer, Err((REFUSED, _))), "{answer:?}");
    assert!(source.asked().is_empty(), "{:?}", source.asked());
    Ok(())
}

#[tokio::test]
async fn bad_params_and_an_unavailable_source_are_refused() -> Result<(), String> {
    let source = Arc::new(Fixed::default());
    let requests = runner_of("mistral", ProviderSource(source.clone()))?;
    for bad in [
        json!({ "refresh": "yes" }),
        json!({ "provider": 1 }),
        json!([1]),
    ] {
        let answer = requests(PROVIDER_STATUS.into(), bad.clone()).await;
        assert!(matches!(answer, Err((INVALID_PARAMS, _))), "{bad}");
    }
    assert!(source.asked().is_empty());
    let requests = runner_of("mistral", ProviderSource::default())?;
    let answer = requests(PROVIDER_STATUS.into(), json!({})).await;
    assert!(matches!(answer, Err((REFUSED, m)) if m.contains("providers' status")));
    Ok(())
}

#[tokio::test]
async fn a_native_plugin_is_not_answered() -> Result<(), String> {
    let ws = WorkspaceSlug::parse("main").map_err(|e| e.to_string())?;
    let requests = plain_requests(native(
        Arc::new(|| Some(json!({}))),
        Arc::new(|_, _| Box::pin(async { Ok(json!({})) })),
        Arc::new(|| Box::pin(async { Ok(json!({})) })),
        NativeSecrets::none(ws.clone(), PluginId::parse("mistral")?),
        crate::requests_conversation::ConversationAccess::refusing(ws, PluginId::parse("mistral")?),
    ));
    let answer = requests(PROVIDER_STATUS.into(), json!({})).await;
    assert!(matches!(answer, Err((NO_METHOD, _))), "{answer:?}");
    Ok(())
}
