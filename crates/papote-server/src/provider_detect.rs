//! The real Detect: the sidecar's own environment (the app's at launch), the Anthropic key
//! saved in the secret store (its name only, never decrypted), `claude` and `codex` checked,
//! Ollama asked on loopback, `gemini` located (with its sign-in read from the environment and
//! the presence of its cached sign-in), Mistral's and Mammouth's keys looked for (their
//! variable, else their plugin's secret). In parallel, each bounded. Only a Mistral or Mammouth
//! key found goes to the Internet, to that provider alone, to list its models; no program but
//! `claude` and `codex` runs (their version and sign-in checks). Any other key's value is read
//! only to see that it is set: none is kept, logged or returned.

use crate::provider_admin::Detector;
use crate::provider_keyed::{self, KeyedApi};
use papote_core::provider_list::{ApiKeyFound, Detection};
use papote_core::secret_store::{NoStore, SecretStore};
use papote_provider_anthropic::{KeySource, key};
use papote_provider_claude_code::detect;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Ollama's model list, on its default address only (`OLLAMA_HOST` is not read).
pub const OLLAMA_TAGS: &str = "http://127.0.0.1:11434/api/tags";

/// How long Ollama may take to answer.
pub const OLLAMA_TIMEOUT: Duration = Duration::from_millis(1500);

/// The most of Ollama's answer read; a longer one counts as no answer.
const OLLAMA_MAX_BODY: usize = 1024 * 1024;

/// Detect over the process environment and the secret store.
pub struct EnvDetector {
    /// The `claude` to check instead of looking for one (`--claude-path`).
    pub claude_path: Option<PathBuf>,
    /// Where an Anthropic, Mistral or Mammouth key may be saved (`secret:<plugin>/apiKey`); only
    /// the Anthropic key's names are read, the others' values only to use them. `None`: the
    /// environment's keys only.
    pub secrets: Option<Arc<dyn SecretStore>>,
    /// Mistral, at its address.
    pub mistral: KeyedApi,
    /// Mammouth, at its address.
    pub mammouth: KeyedApi,
}

impl EnvDetector {
    /// Detect with `claude_path` and `secrets`, Mistral and Mammouth at their own addresses.
    pub fn new(claude_path: Option<PathBuf>, secrets: Option<Arc<dyn SecretStore>>) -> Self {
        Self {
            claude_path,
            secrets,
            mistral: KeyedApi::mistral(papote_provider_mistral::DEFAULT_BASE_URL),
            mammouth: KeyedApi::mammouth(papote_provider_mammouth::DEFAULT_BASE_URL),
        }
    }
}

#[async_trait::async_trait]
impl Detector for EnvDetector {
    async fn detect(&self) -> Detection {
        let claude = detect::detect(self.claude_path.as_deref(), detect::CHECK_TIMEOUT);
        let codex =
            papote_provider_codex::detect::detect(papote_provider_codex::detect::CHECK_TIMEOUT);
        let gemini = tokio::task::spawn_blocking(|| {
            papote_provider_gemini_cli::detect::detect(|k| std::env::var_os(k))
        });
        let anthropic = KeySource::new(self.secrets.clone(), key::env_key());
        let env = provider_keyed::process_env;
        let no_store = NoStore;
        let store: &dyn SecretStore = self.secrets.as_deref().unwrap_or(&no_store);
        let mistral = provider_keyed::check(&self.mistral, &env, store);
        let mammouth = provider_keyed::check(&self.mammouth, &env, store);
        let (claude, ollama, codex, gemini, anthropic_key, mistral, mammouth) = tokio::join!(
            claude,
            ollama_models(OLLAMA_TAGS),
            codex,
            gemini,
            anthropic.found(),
            mistral,
            mammouth
        );
        Detection {
            claude,
            gemini: gemini.unwrap_or_default(),
            anthropic_key,
            openai_key: is_set(std::env::var_os("OPENAI_API_KEY")),
            ollama,
            codex,
            mistral,
            mammouth,
        }
    }

    /// The store's names and `ANTHROPIC_API_KEY`, as [`EnvDetector::detect`] reads them.
    async fn anthropic_key(&self) -> Option<ApiKeyFound> {
        Some(
            KeySource::new(self.secrets.clone(), key::env_key())
                .found()
                .await,
        )
    }
}

/// Set and not blank; the value itself is dropped here.
fn is_set(value: Option<OsString>) -> bool {
    value.is_some_and(|v| !v.to_string_lossy().trim().is_empty())
}

/// The model names Ollama lists at `url`, or `None` when nothing answered in time with a
/// list. Loopback only, no proxy, at most 1 MiB read.
pub async fn ollama_models(url: &str) -> Option<Vec<String>> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(OLLAMA_TIMEOUT)
        .build()
        .ok()?;
    let mut response = client.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > OLLAMA_MAX_BODY {
            return None;
        }
    }
    model_names(&body)
}

/// `{"models":[{"name":"llama3.3:70b",…},…]}` → the names; only the names are read.
fn model_names(body: &[u8]) -> Option<Vec<String>> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let models = value.get("models")?.as_array()?;
    Some(
        models
            .iter()
            .filter_map(|m| m.get("name")?.as_str())
            .map(str::to_owned)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn only_the_names_are_read_and_a_blank_key_is_unset() {
        let body =
            br#"{"models":[{"name":"llama3.3:70b","size":1},{"name":"qwen3-coder:30b"},{"x":1}]}"#;
        assert_eq!(
            model_names(body),
            Some(vec![
                "llama3.3:70b".to_owned(),
                "qwen3-coder:30b".to_owned()
            ])
        );
        assert_eq!(model_names(b"not json"), None);
        assert_eq!(model_names(br#"{"error":"x"}"#), None);
        assert!(!is_set(None));
        assert!(!is_set(Some(" ".into())));
        assert!(is_set(Some("x".into())));
    }

    /// Serves one HTTP answer on 127.0.0.1 and returns its URL.
    async fn serve_once(answer: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request).await;
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        format!("http://127.0.0.1:{port}/api/tags")
    }

    #[tokio::test]
    async fn ollama_answers_with_its_names_and_silence_is_not_detected() {
        let ok = serve_once(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 36\r\nconnection: close\r\n\r\n{\"models\":[{\"name\":\"llama3.3:70b\"}]}",
        )
        .await;
        assert_eq!(
            ollama_models(&ok).await,
            Some(vec!["llama3.3:70b".to_owned()])
        );
        let refused = serve_once("HTTP/1.1 500 Oops\r\ncontent-length: 0\r\n\r\n").await;
        assert_eq!(ollama_models(&refused).await, None);
        // A port nothing listens on: bound then dropped.
        let closed = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let none = format!("http://127.0.0.1:{port}/api/tags");
        assert_eq!(ollama_models(&none).await, None);
    }

    /// What Detect finds on this machine, printed (`--ignored --nocapture`). Runs only
    /// `claude --version`, `claude auth status`, `codex --version` and `codex login status`,
    /// which cost nothing; prints no key.
    #[tokio::test]
    #[ignore = "reads this machine's environment and runs the real claude and codex"]
    async fn what_detect_finds_here() {
        let found = EnvDetector::new(None, None).detect().await;
        println!(
            "{found:#?}\nclaude: {}\ncodex: {}\ngemini: {}",
            found.claude.line(),
            found.codex.line(),
            found.gemini.line()
        );
    }
}
