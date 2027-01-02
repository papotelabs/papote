//! `provider.detect` as the host answers it: refused without the grant (read at each request),
//! for another provider's id or a plugin whose id is no provider, and for bad params, each before
//! the source is asked; a granted plugin's own provider asked, and the source's answer or refusal
//! passed on. Other methods go on to the requests below.

use super::*;
use crate::rpc_codes::NO_METHOD;
use async_trait::async_trait;
use papote_core::plugin::provider_detect::ProviderDetected;
use papote_core::plugin::provider_status::{
    ProviderPluginStatus, ProviderStatusSource, ProviderStatusUnavailable,
};
use papote_core::provider_pick::Picked;
use serde_json::json;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Records each provider asked; refuses while `fail` is set.
#[derive(Default)]
struct Checks {
    asked: Mutex<Vec<Picked>>,
    fail: AtomicBool,
}

impl Checks {
    fn asked(&self) -> Vec<Picked> {
        self.asked.lock().map(|a| a.clone()).unwrap_or_default()
    }
}

#[async_trait]
impl ProviderStatusSource for Checks {
    async fn status(
        &self,
        _provider: &str,
        _refresh: bool,
    ) -> Result<ProviderPluginStatus, ProviderStatusUnavailable> {
        Err(ProviderStatusUnavailable("not asked here".into()))
    }

    async fn detect(
        &self,
        provider: Picked,
    ) -> Result<ProviderDetected, ProviderStatusUnavailable> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(provider);
        }
        if self.fail.load(Ordering::SeqCst) {
            return Err(ProviderStatusUnavailable(
                "the detection of ollama could not be applied: refused".into(),
            ));
        }
        Ok(ProviderDetected {
            provider: provider.id().to_owned(),
            pending: false,
        })
    }
}

/// `plugin`'s requests: `provider.detect` over `source`, granted while `granted` is set; every
/// other method answered `-32601` by the layer below.
fn requests_of(
    plugin: &str,
    source: Arc<Checks>,
    granted: Arc<AtomicBool>,
) -> Result<crate::requests::PlainRequests, String> {
    let below: Requests = Arc::new(|method, _| {
        crate::requests::plain(async move { Err((NO_METHOD, format!("no {method}"))) })
    });
    let access = DetectAccess {
        source: ProviderSource(source),
        granted: Arc::new(move || granted.load(Ordering::SeqCst)),
        plugin: PluginId::parse(plugin)?,
    };
    Ok(crate::requests::plain_requests(with_detect(below, access)))
}

#[tokio::test]
async fn a_granted_plugin_has_its_own_provider_checked() -> Result<(), String> {
    let source = Arc::new(Checks::default());
    let requests = requests_of("ollama", source.clone(), Arc::new(AtomicBool::new(true)))?;
    let answer = requests(PROVIDER_DETECT.into(), json!({})).await;
    assert_eq!(
        answer,
        Ok(json!({ "provider": "ollama", "pending": false }))
    );
    let named = requests(PROVIDER_DETECT.into(), json!({ "provider": "ollama" })).await;
    assert!(named.is_ok(), "{named:?}");
    assert!(requests(PROVIDER_DETECT.into(), Value::Null).await.is_ok());
    assert_eq!(source.asked(), [Picked::Ollama; 3]);
    // Another method is not this layer's.
    let other = requests("provider.status".into(), json!({})).await;
    assert!(matches!(other, Err((NO_METHOD, _))), "{other:?}");
    Ok(())
}

#[tokio::test]
async fn without_the_grant_nothing_is_asked_and_a_grant_given_later_applies() -> Result<(), String>
{
    let source = Arc::new(Checks::default());
    let granted = Arc::new(AtomicBool::new(false));
    let requests = requests_of("ollama", source.clone(), granted.clone())?;
    let refused = requests(PROVIDER_DETECT.into(), json!({})).await;
    assert!(
        matches!(&refused, Err((REFUSED, m)) if m.contains("not granted") && m.contains("provider.detect")),
        "{refused:?}"
    );
    // Refused before the params are read, too.
    let refused = requests(PROVIDER_DETECT.into(), json!([1])).await;
    assert!(matches!(refused, Err((REFUSED, _))), "{refused:?}");
    assert!(source.asked().is_empty());
    granted.store(true, Ordering::SeqCst);
    assert!(requests(PROVIDER_DETECT.into(), json!({})).await.is_ok());
    granted.store(false, Ordering::SeqCst);
    assert!(requests(PROVIDER_DETECT.into(), json!({})).await.is_err());
    assert_eq!(source.asked(), [Picked::Ollama]);
    Ok(())
}

#[tokio::test]
async fn only_the_plugins_own_id_and_only_a_provider_are_checked() -> Result<(), String> {
    let source = Arc::new(Checks::default());
    let granted = Arc::new(AtomicBool::new(true));
    let requests = requests_of("ollama", source.clone(), granted.clone())?;
    for other in ["openai", "mistral", "claude-code", "OLLAMA", ""] {
        let answer = requests(PROVIDER_DETECT.into(), json!({ "provider": other })).await;
        assert!(matches!(&answer, Err((REFUSED, _))), "{other}: {answer:?}");
    }
    for bad in [json!({ "provider": 1 }), json!("ollama")] {
        let answer = requests(PROVIDER_DETECT.into(), bad.clone()).await;
        assert!(matches!(answer, Err((INVALID_PARAMS, _))), "{bad}");
    }
    let notes = requests_of("notes", source.clone(), granted)?;
    let answer = notes(PROVIDER_DETECT.into(), json!({})).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("no provider Papote runs")),
        "{answer:?}"
    );
    assert!(source.asked().is_empty(), "{:?}", source.asked());
    Ok(())
}

#[tokio::test]
async fn a_check_that_failed_is_refused_with_its_words() -> Result<(), String> {
    let source = Arc::new(Checks::default());
    source.fail.store(true, Ordering::SeqCst);
    let requests = requests_of("ollama", source.clone(), Arc::new(AtomicBool::new(true)))?;
    let answer = requests(PROVIDER_DETECT.into(), json!({})).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("could not be applied")),
        "{answer:?}"
    );
    // A host without a server refuses it too.
    let below: Requests = Arc::new(|_, _| crate::requests::plain(async { Ok(json!({})) }));
    let none = crate::requests::plain_requests(with_detect(
        below,
        DetectAccess {
            source: ProviderSource::default(),
            granted: Arc::new(|| true),
            plugin: PluginId::parse("ollama")?,
        },
    ));
    let answer = none(PROVIDER_DETECT.into(), json!({})).await;
    assert!(matches!(answer, Err((REFUSED, _))), "{answer:?}");
    Ok(())
}
