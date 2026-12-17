//! The real Detect: the sidecar's own environment (the app's at launch), the keys saved in the
//! secret store (their names only), `claude` checked, Ollama asked on loopback, `codex`
//! located. In parallel, each bounded; nothing goes to the Internet and no program but `claude`
//! runs. A key's value is read only to see that it is set: it is never kept, logged or
//! returned.

use crate::provider_admin::Detector;
use papote_core::provider_list::{Detection, KeyCheck};
use papote_core::secret_store::{SecretKey, SecretStore, SecretStoreError};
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
    /// Where the providers' keys are saved; `None`: no key is ever saved.
    pub secrets: Option<Arc<dyn SecretStore>>,
}

#[async_trait::async_trait]
impl Detector for EnvDetector {
    async fn detect(&self) -> Detection {
        let claude = detect::detect(self.claude_path.as_deref(), detect::CHECK_TIMEOUT);
        let codex = tokio::task::spawn_blocking(|| {
            detect::locate_program("codex", None, |k| std::env::var_os(k))
        });
        let saved = async {
            match &self.secrets {
                Some(store) => store.keys().await,
                None => Ok(Vec::new()),
            }
        };
        let (claude, ollama, codex, saved) =
            tokio::join!(claude, ollama_models(OLLAMA_TAGS), codex, saved);
        Detection {
            claude,
            anthropic_key: key_check(std::env::var_os("ANTHROPIC_API_KEY"), &saved, "anthropic"),
            openai_key: key_check(std::env::var_os("OPENAI_API_KEY"), &saved, "openai"),
            ollama,
            codex: codex.ok().flatten(),
        }
    }
}

/// Where `provider`'s key would come from: `variable`, set and not blank, and whether the
/// store's keys (names only) hold one; not known when the store could not list them.
pub fn key_check(
    variable: Option<OsString>,
    saved: &Result<Vec<SecretKey>, SecretStoreError>,
    provider: &str,
) -> KeyCheck {
    let wanted = SecretKey::provider_key(provider);
    KeyCheck {
        variable_set: is_set(variable),
        saved: match saved {
            Ok(keys) => Some(wanted.is_some_and(|w| keys.contains(&w))),
            Err(_) => None,
        },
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

    #[test]
    fn a_key_is_the_variable_or_one_saved_and_unknown_while_locked() {
        let saved = Ok(SecretKey::provider_key("openai").into_iter().collect());
        assert_eq!(key_check(None, &saved, "openai"), KeyCheck::SAVED);
        assert_eq!(key_check(None, &saved, "anthropic"), KeyCheck::NONE);
        assert_eq!(
            key_check(Some("sk".into()), &saved, "openai"),
            KeyCheck {
                variable_set: true,
                saved: Some(true)
            }
        );
        let locked = Err(SecretStoreError::Locked);
        assert_eq!(key_check(None, &locked, "openai"), KeyCheck::LOCKED);
        assert!(key_check(Some("sk".into()), &locked, "openai").usable());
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
    /// `claude --version` and `claude auth status`, which cost nothing; prints no key.
    #[tokio::test]
    #[ignore = "reads this machine's environment and runs the real claude"]
    async fn what_detect_finds_here() {
        let found = EnvDetector {
            claude_path: None,
            secrets: None,
        }
        .detect()
        .await;
        println!("{found:#?}\nclaude: {}", found.claude.line());
    }
}
