//! OpenAI's, Mistral's and Mammouth's key, from the environment or the plugin's secret, and the models
//! a Detect lists with it, on a loopback server: no call leaves the computer.

use super::*;
use papote_core::provider::{ModelRequest, Provider};
use papote_core::secret_store::SecretText;
use papote_core::secret_store::fake::MemorySecretStore;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn no_env(_: &str) -> Option<String> {
    None
}

fn env_with(name: &'static str, value: &'static str) -> impl Fn(&str) -> Option<String> {
    move |asked| (asked == name).then(|| value.to_owned())
}

/// A store holding `value` as `secret:<plugin>/apiKey`.
async fn store_with(plugin: &str, value: &str) -> MemorySecretStore {
    let store = MemorySecretStore::new(true);
    let key = PluginId::parse(plugin)
        .ok()
        .and_then(|p| SecretKey::plugin(&p, "apiKey"));
    let Some(key) = key else {
        panic!("no key for {plugin}");
    };
    store
        .put(&key, Some(&SecretText::new(value)))
        .await
        .unwrap();
    store
}

#[tokio::test]
async fn the_variable_first_then_the_plugins_secret_else_none() {
    let mistral = KeyedApi::mistral("http://127.0.0.1:9/v1");
    let saved = store_with("mistral", "from-secret").await;
    let env = env_with("MISTRAL_API_KEY", "from-env");
    assert_eq!(
        find_key(&mistral, &env, &saved).await,
        (KeyFound::Env, Some("from-env".into()))
    );
    let blank = env_with("MISTRAL_API_KEY", "  ");
    assert_eq!(
        find_key(&mistral, &blank, &saved).await,
        (KeyFound::Secret, Some("from-secret".into()))
    );
    let empty = MemorySecretStore::new(true);
    assert_eq!(
        find_key(&mistral, &no_env, &empty).await,
        (KeyFound::None, None)
    );
    // Another plugin's secret is not Mistral's key.
    let other = store_with("mammouth", "theirs").await;
    assert_eq!(
        find_key(&mistral, &no_env, &other).await,
        (KeyFound::None, None)
    );
    let mammouth = KeyedApi::mammouth("http://127.0.0.1:9/v1");
    assert_eq!(
        find_key(&mammouth, &no_env, &other).await,
        (KeyFound::Secret, Some("theirs".into()))
    );
    let env = env_with("MAMMOUTH_API_KEY", "m-env");
    assert_eq!(find_key(&mammouth, &env, &empty).await.0, KeyFound::Env);
}

#[tokio::test]
async fn a_locked_store_is_said_not_taken_for_no_key() {
    let store = MemorySecretStore::new(false);
    store
        .set_password(None, &SecretText::new("long enough"))
        .await
        .unwrap();
    store.lock().await.unwrap();
    let api = KeyedApi::mammouth("http://127.0.0.1:9/v1");
    assert_eq!(
        find_key(&api, &no_env, &store).await,
        (KeyFound::Locked, None)
    );
    let found = check(&api, &no_env, &store).await;
    assert_eq!(found.key, KeyFound::Locked);
    assert_eq!((found.listed, found.list_failed), (None, None));
}

/// Serves one HTTP answer on 127.0.0.1; its base URL, and the request it got.
async fn serve_once(answer: String) -> (String, tokio::task::JoinHandle<String>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = tokio::spawn(async move {
        let Ok((mut stream, _)) = listener.accept().await else {
            return String::new();
        };
        let mut request = vec![0u8; 4096];
        let n = stream.read(&mut request).await.unwrap_or(0);
        let _ = stream.write_all(answer.as_bytes()).await;
        String::from_utf8_lossy(&request[..n]).into_owned()
    });
    (format!("http://127.0.0.1:{port}/v1"), served)
}

fn ok_json(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn with_a_key_detect_lists_mistrals_tool_capable_models() {
    let body = r#"{"object":"list","data":[
        {"id":"mistral-small-latest","capabilities":{"completion_chat":true,"function_calling":true}},
        {"id":"mistral-embed","capabilities":{"completion_chat":false,"function_calling":false}},
        {"id":"open-mistral-7b","capabilities":{"completion_chat":true,"function_calling":false}}
    ]}"#;
    let (url, served) = serve_once(ok_json(body)).await;
    let api = KeyedApi::mistral(&url);
    let store = store_with("mistral", "sk-test-123").await;
    let found = check(&api, &no_env, &store).await;
    assert_eq!(found.key, KeyFound::Secret);
    assert_eq!(found.list_failed, None);
    let ids: Vec<String> = found
        .listed
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, ["mistral-small-latest"]);
    let request = served.await.unwrap().to_ascii_lowercase();
    assert!(request.starts_with("get /v1/models "), "{request}");
    assert!(request.contains("authorization: bearer sk-test-123"));
    // Offered: what was listed; the default falls to the balanced tier, then the first.
    let offered = api.offered(&found);
    assert_eq!(api.default_model_of(&offered), "mistral-small-latest");
    assert_eq!(
        api.offered(&KeyedCheck::default()),
        papote_provider_mistral::models()
    );
}

#[tokio::test]
async fn with_a_key_detect_lists_openais_chat_models_and_the_provider_names_its_tiers() {
    let body = r#"{"object":"list","data":[
        {"id":"text-embedding-3-large","object":"model"},
        {"id":"gpt-4.1","object":"model"},
        {"id":"gpt-5-mini","object":"model"},
        {"id":"gpt-image-1","object":"model"},
        {"id":"gpt-5.2","object":"model"}
    ]}"#;
    let (url, served) = serve_once(ok_json(body)).await;
    let api = KeyedApi::openai(&url);
    let env = env_with("OPENAI_API_KEY", "from-env-456");
    // The variable wins over the OpenAI plugin's secret.
    let store = store_with("openai", "from-secret").await;
    let found = check(&api, &env, &store).await;
    assert_eq!(
        (found.key, found.list_failed.as_ref()),
        (KeyFound::Env, None)
    );
    let asked = served.await.unwrap().to_ascii_lowercase();
    assert!(asked.starts_with("get /v1/models "), "{asked}");
    assert!(asked.contains("authorization: bearer from-env-456"));
    // Offered: the built-in models listed first, then the other chat models.
    let offered = api.offered(&found);
    let ids: Vec<&str> = offered.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gpt-5.2", "gpt-5-mini", "gpt-4.1"]);
    assert_eq!(
        api.default_model_of(&offered),
        "gpt-5.2",
        "gpt-5.1 is not listed: the first offered"
    );
    assert_eq!(
        find_key(&api, &no_env, &store).await,
        (KeyFound::Secret, Some("from-secret".into()))
    );
    assert_eq!(
        api.offered(&KeyedCheck::default()),
        papote_provider_openai::models()
    );

    let p = KeyedProvider::with_env(
        api,
        papote_provider_openai::models(),
        Arc::new(MemorySecretStore::new(true)),
        Box::new(no_env),
    )
    .unwrap();
    assert_eq!((p.name(), p.label()), ("openai", "OpenAI"));
    assert_eq!(
        p.tier_defaults().get(&Tier::Balanced).map(String::as_str),
        Some("gpt-5.1")
    );
    let Err(e) = p.stream(&request("gpt-5.1")).await else {
        panic!("a turn ran without a key");
    };
    assert_eq!(e.kind, ProviderErrorKind::Authentication);
    assert!(e.message.contains("OPENAI_API_KEY"), "{}", e.message);
}

#[tokio::test]
async fn a_refused_key_is_said_without_the_key_and_mammouths_image_models_stay_out() {
    let error = r#"{"error":{"message":"bad key sk-wrong"}}"#;
    let refused = format!(
        "HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{error}",
        error.len()
    );
    let (url, _served) = serve_once(refused).await;
    let api = KeyedApi::mammouth(&url);
    let env = env_with("MAMMOUTH_API_KEY", "sk-wrong");
    let found = check(&api, &env, &MemorySecretStore::new(true)).await;
    assert_eq!((found.key, found.listed.as_ref()), (KeyFound::Env, None));
    assert!(
        found.key_refused && !found.usable(),
        "a 401 refuses the key"
    );
    let why = found.list_failed.unwrap_or_default();
    assert!(!why.is_empty() && !why.contains("sk-wrong"), "{why}");
    let forbidden = r#"{"message":"Forbidden"}"#;
    let (url, _served) = serve_once(format!(
        "HTTP/1.1 403 Forbidden\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{forbidden}",
        forbidden.len()
    ))
    .await;
    let found = check(
        &KeyedApi::mistral(&url),
        &env_with("MISTRAL_API_KEY", "sk-x"),
        &MemorySecretStore::new(true),
    )
    .await;
    assert!(found.key_refused, "a 403 refuses the key too");

    let body = r#"{"data":[{"id":"claude-haiku-5-5"},{"id":"gpt-image-2"},{"id":"gemini-nano-banana-2.1"}]}"#;
    let (url, _served) = serve_once(ok_json(body)).await;
    let api = KeyedApi::mammouth(&url);
    let found = check(&api, &env, &MemorySecretStore::new(true)).await;
    let listed = found.listed.unwrap_or_default();
    let ids: Vec<&str> = listed.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["claude-haiku-5-5"]);
}

#[tokio::test]
async fn a_listing_that_fails_otherwise_keeps_the_key_usable() {
    let error = r#"{"error":{"message":"overloaded"}}"#;
    let unavailable = format!(
        "HTTP/1.1 503 Service Unavailable\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{error}",
        error.len()
    );
    let (url, _served) = serve_once(unavailable).await;
    let env = env_with("MISTRAL_API_KEY", "sk-good");
    let store = MemorySecretStore::new(true);
    let found = check(&KeyedApi::mistral(&url), &env, &store).await;
    assert_eq!((found.key, found.listed.as_ref()), (KeyFound::Env, None));
    assert!(
        !found.key_refused && found.usable(),
        "a 503 is not a refusal"
    );
    assert!(found.list_failed.is_some_and(|why| !why.is_empty()));
    // Nothing listens on port 9: no network is not a refusal either.
    let found = check(&KeyedApi::mistral("http://127.0.0.1:9/v1"), &env, &store).await;
    assert!(!found.key_refused && found.list_failed.is_some());
}

fn request(model: &str) -> ModelRequest {
    ModelRequest {
        model: model.into(),
        system: String::new(),
        messages: Vec::new(),
        tools: Vec::new(),
        max_tokens: 16,
        effort: None,
        attachments: Default::default(),
    }
}

#[tokio::test]
async fn the_provider_offers_its_models_and_tiers_and_a_turn_without_a_key_says_where_to_set_it() {
    let api = KeyedApi::mistral("http://127.0.0.1:9/v1");
    let models = papote_provider_mistral::models();
    let p = KeyedProvider::with_env(
        api,
        models.clone(),
        Arc::new(MemorySecretStore::new(true)),
        Box::new(no_env),
    )
    .unwrap();
    assert_eq!((p.name(), p.label()), ("mistral", "Mistral"));
    assert_eq!(p.models(), models);
    assert_eq!(
        p.tier_defaults().get(&Tier::Best).map(String::as_str),
        Some("mistral-large-latest")
    );
    let Err(e) = p.stream(&request("mistral-small-latest")).await else {
        panic!("a turn ran without a key");
    };
    assert_eq!(e.kind, ProviderErrorKind::Authentication);
    assert!(e.message.contains("MISTRAL_API_KEY"), "{}", e.message);

    let locked = MemorySecretStore::new(false);
    locked
        .set_password(None, &SecretText::new("long enough"))
        .await
        .unwrap();
    locked.lock().await.unwrap();
    let p = KeyedProvider::with_env(
        KeyedApi::mammouth("http://127.0.0.1:9/v1"),
        papote_provider_mammouth::models(),
        Arc::new(locked),
        Box::new(no_env),
    )
    .unwrap();
    let Err(e) = p.stream(&request("claude-haiku-5-5")).await else {
        panic!("a turn ran with a locked store");
    };
    assert_eq!(e.kind, ProviderErrorKind::Authentication);
    assert!(e.message.contains("locked"), "{}", e.message);
}

#[tokio::test]
async fn a_refused_key_never_reaches_the_detect_answer_in_any_part() {
    let key = ["oai", "QA", "not", "a", "real", "key", "0000"].join("-");
    let masked = format!("{}**********{}", &key[..8], &key[key.len() - 4..]);
    for echoed in [masked.clone(), key.clone()] {
        let error = format!(
            r#"{{"error":{{"message":"Incorrect API key provided: {echoed}. You can find your API key at https://platform.openai.com/account/api-keys.","type":"invalid_request_error","code":"invalid_api_key"}}}}"#
        );
        let refused = format!(
            "HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{error}",
            error.len()
        );
        let (url, _served) = serve_once(refused).await;
        let store = store_with("mistral", &key).await;
        let found = check(&KeyedApi::mistral(&url), &no_env, &store).await;
        assert!(found.key_refused, "a 401 refuses the key");
        let why = found.list_failed.unwrap_or_default();
        assert!(why.contains("Unauthorized"), "{why}");
        for window in key.as_bytes().windows(5) {
            let part = std::str::from_utf8(window).unwrap();
            assert!(!why.contains(part), "a run of the key is in the answer");
        }
        assert!(!why.contains(&masked[..8]) && !why.contains(&masked[masked.len() - 4..]));
    }
}
