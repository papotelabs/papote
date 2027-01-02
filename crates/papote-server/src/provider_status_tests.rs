//! `provider.status` from the provider admin, over a Detect that runs the real key lookup and
//! model listing for Mistral and Mammouth against a loopback API: the key in the environment, in
//! the plugin's secret, or nowhere; another id refused; and no answer holding the key.

// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::provider_admin::{AdminConfig, BuildError, Detector, ProviderFactory};
use crate::provider_keyed::{EnvReader, check};
use papote_core::fakes::{FakeClock, ScriptedProvider};
use papote_core::plugin::names::PluginId;
use papote_core::provider_list::{Decision, Detection, KeyFound, ProviderProblem, ProviderState};
use papote_core::provider_pick::Picked;
use papote_core::providers::Providers;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::secret_store::{SecretKey, SecretStore, SecretText};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The key of every test: no answer may hold it, nor its start or end.
const KEY: &str = "sk-papote-test-4f1c2a9e7b";

/// Detect as the sidecar runs it for Mistral and Mammouth ([`check`]), counting its runs.
struct KeyedDetect {
    mistral: KeyedApi,
    mammouth: KeyedApi,
    env: Box<EnvReader>,
    secrets: MemorySecretStore,
    runs: AtomicUsize,
    /// The checks of one provider alone, by provider.
    ones: std::sync::Mutex<Vec<Picked>>,
}

#[async_trait]
impl Detector for KeyedDetect {
    async fn detect(&self) -> Detection {
        self.runs.fetch_add(1, Ordering::SeqCst);
        Detection {
            mistral: check(&self.mistral, self.env.as_ref(), &self.secrets).await,
            mammouth: check(&self.mammouth, self.env.as_ref(), &self.secrets).await,
            ..Detection::default()
        }
    }

    async fn detect_one(&self, provider: Picked) -> Option<Detection> {
        self.ones.lock().unwrap().push(provider);
        let api = match provider {
            Picked::Mistral => &self.mistral,
            Picked::Mammouth => &self.mammouth,
            _ => return Some(Detection::default()),
        };
        let found = check(api, self.env.as_ref(), &self.secrets).await;
        Some(Detection {
            mistral: found.clone(),
            mammouth: found,
            ..Detection::default()
        })
    }
}

struct OneProvider;

impl ProviderFactory for OneProvider {
    fn build(&self, decision: &Decision, _: &Detection) -> Result<Providers, BuildError> {
        let provider = Arc::new(ScriptedProvider::named(decision.default.id()));
        Ok(Providers::new(provider, "m"))
    }
}

/// Answers `answer` to every connection on 127.0.0.1; its base URL, and the requests it got.
async fn serve(answer: String) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let got: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let seen = got.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = vec![0u8; 4096];
            let n = stream.read(&mut request).await.unwrap_or(0);
            seen.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&request[..n]).into_owned());
            let _ = stream.write_all(answer.as_bytes()).await;
        }
    });
    (format!("http://127.0.0.1:{port}/v1"), got)
}

fn http(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Mistral's listing: two models that call tools, one that does not.
fn listing() -> String {
    http(
        "200 OK",
        r#"{"object":"list","data":[
            {"id":"mistral-large-latest","capabilities":{"completion_chat":true,"function_calling":true}},
            {"id":"mistral-small-latest","capabilities":{"completion_chat":true,"function_calling":true}},
            {"id":"mistral-embed","capabilities":{"completion_chat":false,"function_calling":false}}
        ]}"#,
    )
}

/// A store holding `value` as `secret:<plugin>/apiKey`.
async fn store_with(plugin: &str, value: &str) -> MemorySecretStore {
    let store = MemorySecretStore::new(true);
    let key = SecretKey::plugin(&PluginId::parse(plugin).unwrap(), "apiKey").unwrap();
    store
        .put(&key, Some(&SecretText::new(value)))
        .await
        .unwrap();
    store
}

fn env_key(name: &'static str) -> Box<EnvReader> {
    Box::new(move |asked| (asked == name).then(|| KEY.to_owned()))
}

fn no_env() -> Box<EnvReader> {
    Box::new(|_| None)
}

/// The source over an admin whose Detect finds what `env` and `secrets` hold, Mistral's API at
/// `url`, and the Detect's run counter.
async fn source(
    url: &str,
    env: Box<EnvReader>,
    secrets: MemorySecretStore,
) -> (ServerProviderStatus, Arc<KeyedDetect>) {
    let detect = Arc::new(KeyedDetect {
        mistral: KeyedApi::mistral(url),
        mammouth: KeyedApi::mammouth("http://127.0.0.1:9/v1"),
        env,
        secrets,
        runs: AtomicUsize::new(0),
        ones: std::sync::Mutex::default(),
    });
    let config = AdminConfig {
        force: None,
        debug_demo: false,
    };
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let clock = Arc::new(FakeClock::default());
    let (admin, _) =
        ProviderAdmin::start(config, detect.clone(), Arc::new(OneProvider), store, clock)
            .await
            .unwrap();
    (ServerProviderStatus::new(Arc::new(admin)), detect)
}

/// `provider`'s status as the plugin reads it, checked to hold no part of [`KEY`].
async fn wire(source: &ServerProviderStatus, provider: &str, refresh: bool) -> Value {
    let status = source.status(provider, refresh).await.unwrap();
    let text = serde_json::to_string(&status).unwrap();
    for part in [KEY, &KEY[..12], &KEY[KEY.len() - 10..]] {
        assert!(!text.contains(part), "the answer holds the key: {text}");
    }
    serde_json::to_value(status).unwrap()
}

fn ids(models: &Value) -> Vec<&str> {
    models
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect()
}

fn tier_models(tiers: &Value) -> Vec<(&str, Option<&str>)> {
    tiers
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["tier"].as_str().unwrap(), t["model"].as_str()))
        .collect()
}

#[tokio::test]
async fn a_key_in_the_environment_lists_the_apis_models_without_the_key() {
    let (url, got) = serve(listing()).await;
    let (source, _) = source(
        &url,
        env_key("MISTRAL_API_KEY"),
        MemorySecretStore::new(true),
    )
    .await;
    let status = wire(&source, "mistral", false).await;
    // The key went to the API, and only there.
    let asked = got.lock().unwrap().join("\n").to_ascii_lowercase();
    assert!(
        asked.contains(&format!("authorization: bearer {KEY}")),
        "{asked}"
    );
    assert_eq!(status["provider"], "mistral");
    assert_eq!(status["state"], "available");
    assert_eq!(status["problem"], Value::Null);
    assert_eq!(status["key"]["found"], "env");
    assert_eq!(status["key"]["variable"], "MISTRAL_API_KEY");
    assert_eq!(status["key"]["secret"], "apiKey");
    assert_eq!(status["modelsFrom"], "api");
    assert_eq!(status["listFailed"], Value::Null);
    assert_eq!(
        ids(&status["models"]),
        ["mistral-large-latest", "mistral-small-latest"]
    );
    // Mistral's catalogue prices, by id (aliases included).
    let prices: Vec<&Value> = status["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| &m["price"])
        .collect();
    assert_eq!(
        prices,
        [
            &serde_json::json!({ "input": 0.7, "output": 2.1 }),
            &serde_json::json!({ "input": 0.15, "output": 0.6 }),
        ]
    );
    assert_eq!(
        tier_models(&status["tiers"]),
        [
            ("fast", Some("mistral-small-latest")),
            ("balanced", None),
            ("best", Some("mistral-large-latest")),
        ]
    );
    assert!(status["detectedAt"].is_number());
    assert!(
        status["detail"]
            .as_str()
            .unwrap()
            .contains("MISTRAL_API_KEY is set")
    );
}

#[tokio::test]
async fn a_key_in_the_plugins_secret_refused_by_the_api_says_bad_key() {
    // The API echoes the key in its error: the answer must not.
    let error = format!(r#"{{"error":{{"message":"invalid key {KEY}"}}}}"#);
    let (url, got) = serve(http("401 Unauthorized", &error)).await;
    let secrets = store_with("mistral", KEY).await;
    let (source, _) = source(&url, no_env(), secrets).await;
    let status = wire(&source, "mistral", false).await;
    assert_eq!(got.lock().unwrap().len(), 1, "the secret's key was tried");
    assert_eq!(status["state"], "not-configured");
    assert_eq!(
        serde_json::to_value(ProviderProblem::BadKey).unwrap(),
        status["problem"]
    );
    assert_eq!(status["problem"], "bad-key");
    let detail = status["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("the Mistral plugin's API key is set, but Mistral refused the key: "),
        "{detail}"
    );
    assert_eq!(status["key"]["found"], "secret");
    assert_eq!(status["modelsFrom"], "built-in");
    assert!(status["listFailed"].as_str().is_some_and(|s| !s.is_empty()));
    let builtin: Vec<String> = papote_provider_mistral::models()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids(&status["models"]), builtin);
}

#[tokio::test]
async fn a_listing_that_fails_with_a_5xx_keeps_the_provider_available_on_the_built_in_list() {
    let (url, got) = serve(http("503 Service Unavailable", r#"{"error":"down"}"#)).await;
    let (source, _) = source(
        &url,
        env_key("MISTRAL_API_KEY"),
        MemorySecretStore::new(true),
    )
    .await;
    let status = wire(&source, "mistral", false).await;
    assert!(!got.lock().unwrap().is_empty(), "the key was tried");
    assert_eq!(status["state"], "available");
    assert_eq!(status["problem"], Value::Null);
    assert_eq!(status["key"]["found"], "env");
    assert!(
        status["detail"]
            .as_str()
            .unwrap()
            .starts_with("MISTRAL_API_KEY is set; its model list failed: ")
    );
    assert_eq!(status["modelsFrom"], "built-in");
    assert!(status["listFailed"].as_str().is_some_and(|s| !s.is_empty()));
    let builtin: Vec<String> = papote_provider_mistral::models()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids(&status["models"]), builtin);
    assert_eq!(
        tier_models(&status["tiers"]),
        [
            ("fast", Some("mistral-small-latest")),
            ("balanced", Some("mistral-medium-latest")),
            ("best", Some("mistral-large-latest")),
        ]
    );
}

#[tokio::test]
async fn no_key_is_said_with_the_built_in_list_and_mammouths_known_prices() {
    let (url, got) = serve(listing()).await;
    let (source, _) = source(&url, no_env(), MemorySecretStore::new(true)).await;
    let status = wire(&source, "mistral", false).await;
    assert!(got.lock().unwrap().is_empty(), "no key, no call");
    assert_eq!(status["state"], "not-configured");
    assert_eq!(
        serde_json::to_value(ProviderProblem::NoKey).unwrap(),
        status["problem"]
    );
    assert_eq!(status["key"]["found"], "none");
    assert_eq!(status["modelsFrom"], "built-in");
    assert_eq!(status["listFailed"], Value::Null);

    let status = wire(&source, "mammouth", false).await;
    assert_eq!(status["key"]["found"], "none");
    assert_eq!(status["key"]["variable"], "MAMMOUTH_API_KEY");
    let opus = status["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "claude-opus-5-5")
        .cloned()
        .unwrap();
    assert_eq!(
        opus["price"],
        serde_json::json!({ "input": 4.0, "output": 20.0 })
    );
    let recommended = status["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "mammouth-recommended")
        .cloned()
        .unwrap();
    assert_eq!(
        recommended["price"],
        serde_json::json!({ "input": 0.1, "output": 0.5 }),
        "priced as its current pick, gpt-6-luna"
    );
}

#[tokio::test]
async fn a_locked_store_is_said_as_locked_not_as_no_key() {
    let (url, got) = serve(listing()).await;
    let store = MemorySecretStore::new(false);
    store
        .set_password(None, &SecretText::new("long enough"))
        .await
        .unwrap();
    store.lock().await.unwrap();
    let (source, _) = source(&url, no_env(), store).await;
    for provider in ["mistral", "mammouth"] {
        let status = wire(&source, provider, false).await;
        assert_eq!(status["state"], "not-configured", "{provider}");
        assert_eq!(status["problem"], "locked", "{provider}");
        assert_eq!(status["key"]["found"], "locked", "{provider}");
    }
    assert!(got.lock().unwrap().is_empty(), "no key, no call");
}

#[tokio::test]
async fn an_id_that_is_no_key_based_provider_is_refused() {
    let (url, _) = serve(listing()).await;
    let (source, detect) = source(
        &url,
        env_key("MISTRAL_API_KEY"),
        MemorySecretStore::new(true),
    )
    .await;
    for other in ["claude-code", "anthropic", "demo", "ollama", "", "Mistral"] {
        let refused = source.status(other, true).await;
        let Err(ProviderStatusUnavailable(why)) = refused else {
            panic!("{other:?} was answered");
        };
        assert!(
            why.contains("no key-based provider") && !why.contains(KEY),
            "{why}"
        );
    }
    assert_eq!(
        detect.runs.load(Ordering::SeqCst),
        1,
        "a refusal runs no Detect"
    );
}

#[tokio::test]
async fn provider_detect_answers_the_provider_and_whether_it_is_done_never_the_key() {
    let (url, got) = serve(listing()).await;
    let (source, detect) = source(
        &url,
        env_key("MISTRAL_API_KEY"),
        MemorySecretStore::new(true),
    )
    .await;
    let done = source.detect(Picked::Mistral).await.unwrap();
    assert_eq!(
        serde_json::to_value(&done).unwrap(),
        json!({ "provider": "mistral", "pending": false })
    );
    assert_eq!(got.lock().unwrap().len(), 2, "the key went to its own API");
    let again = source.detect(Picked::Mistral).await.unwrap();
    assert!(again.pending, "merged into the check at the end of the gap");
    assert_eq!(detect.ones.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn refresh_checks_the_plugins_own_provider_alone_at_most_once_per_gap() {
    let (url, got) = serve(listing()).await;
    let (source, detect) = source(
        &url,
        env_key("MISTRAL_API_KEY"),
        MemorySecretStore::new(true),
    )
    .await;
    let ones = |d: &KeyedDetect| d.ones.lock().unwrap().clone();
    assert_eq!(detect.runs.load(Ordering::SeqCst), 1, "the admin's start");
    wire(&source, "mistral", false).await;
    assert!(ones(&detect).is_empty(), "nothing runs");
    let status = wire(&source, "mistral", true).await;
    assert_eq!(ones(&detect), [Picked::Mistral], "Mistral alone");
    assert_eq!(status["key"]["found"], "env");
    wire(&source, "mistral", true).await;
    assert_eq!(ones(&detect), [Picked::Mistral], "too soon after the last");
    // Mammouth's plugin has its own provider checked: no key, so nothing is sent.
    wire(&source, "mammouth", true).await;
    assert_eq!(ones(&detect), [Picked::Mistral, Picked::Mammouth]);
    assert_eq!(detect.runs.load(Ordering::SeqCst), 1, "no whole Detect");
    assert_eq!(
        got.lock().unwrap().len(),
        2,
        "the start's listing, then Mistral's"
    );
    assert_eq!(
        source
            .providers
            .keyed(papote_core::provider_pick::Picked::Mistral)
            .await
            .map(|s| s.check.key),
        Some(KeyFound::Env)
    );
    // OpenAI's plugin is answered too: no key here, so its built-in models and their tiers.
    let openai = wire(&source, "openai", false).await;
    assert_eq!(
        (&openai["provider"], &openai["label"], &openai["state"]),
        (&json!("openai"), &json!("OpenAI"), &json!("not-configured"))
    );
    assert_eq!(openai["problem"], "no-key");
    assert_eq!(
        openai["key"],
        json!({ "found": "none", "variable": "OPENAI_API_KEY", "secret": "apiKey" })
    );
    assert_eq!(
        ids(&openai["models"]),
        ["gpt-5.2", "gpt-5.1", "gpt-5-mini", "gpt-5-nano"]
    );
    assert_eq!(
        openai["models"][1]["price"],
        json!({ "input": 1.25, "output": 10.0 })
    );
    assert_eq!(
        tier_models(&openai["tiers"]),
        [
            ("fast", Some("gpt-5-mini")),
            ("balanced", Some("gpt-5.1")),
            ("best", Some("gpt-5.2")),
        ]
    );
    assert_eq!(
        source
            .providers
            .keyed(papote_core::provider_pick::Picked::ClaudeCode)
            .await
            .map(|s| s.row.state),
        None::<ProviderState>
    );
}
