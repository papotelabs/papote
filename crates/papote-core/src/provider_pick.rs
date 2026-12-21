//! The providers Papote runs, by id, and `PAPOTE_PROVIDER`, which forces one. The order that
//! picks the default is [`crate::provider_list::decide`].

use std::fmt;

/// A provider the launch can pick (its id on the wire and in `PAPOTE_PROVIDER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// Anthropic's API; the key comes from `ANTHROPIC_API_KEY`.
    Anthropic,
    /// Claude Code on the person's own login.
    ClaudeCode,
    /// OpenAI's Codex CLI on the person's own sign-in (ChatGPT or an API key).
    Codex,
    /// Google's Gemini CLI on the person's own sign-in (Google account, key or Vertex AI).
    GeminiCli,
    /// OpenAI's API; the key comes from `OPENAI_API_KEY`, else the OpenAI plugin's secret.
    OpenAi,
    /// Mistral's API; the key comes from `MISTRAL_API_KEY`, else the Mistral plugin's secret.
    Mistral,
    /// Mammouth's API (mammouth.ai); the key comes from `MAMMOUTH_API_KEY`, else the Mammouth
    /// plugin's secret.
    Mammouth,
    /// Ollama on this computer (`127.0.0.1:11434`): no key; its models are the ones it has
    /// pulled, and the person picks one.
    Ollama,
    /// The local stand-in: echoes, no key, no cost.
    Demo,
}

impl Picked {
    /// Every provider, in the order of the page and of the providers offered.
    pub const ALL: [Picked; 9] = [
        Picked::Anthropic,
        Picked::ClaudeCode,
        Picked::Codex,
        Picked::GeminiCli,
        Picked::OpenAi,
        Picked::Mistral,
        Picked::Mammouth,
        Picked::Ollama,
        Picked::Demo,
    ];

    /// Its provider id (`claude-code`), as `--provider` and conversations name it.
    pub fn id(self) -> &'static str {
        match self {
            Picked::Anthropic => "anthropic",
            Picked::ClaudeCode => "claude-code",
            Picked::Codex => "codex",
            Picked::GeminiCli => "gemini-cli",
            Picked::OpenAi => "openai",
            Picked::Mistral => "mistral",
            Picked::Mammouth => "mammouth",
            Picked::Ollama => "ollama",
            Picked::Demo => "demo",
        }
    }

    /// The provider named `id`, if it is one Papote runs.
    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }
}

impl fmt::Display for Picked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// `PAPOTE_PROVIDER` holds something other than a provider Papote runs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "PAPOTE_PROVIDER must be `anthropic`, `claude-code`, `codex`, `gemini-cli`, `openai`, `mistral`, `mammouth`, `ollama` or `demo`, not {0:?}"
)]
pub struct BadProvider(pub String);

/// The provider `PAPOTE_PROVIDER` forces, if it names one; blank counts as unset.
pub fn forced(papote_provider: Option<&str>) -> Result<Option<Picked>, BadProvider> {
    match papote_provider.map(str::trim).filter(|v| !v.is_empty()) {
        Some(named) => Picked::parse(named)
            .map(Some)
            .ok_or_else(|| BadProvider(named.to_owned())),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_names_a_provider_or_nothing() {
        assert_eq!(forced(Some(" claude-code ")), Ok(Some(Picked::ClaudeCode)));
        assert_eq!(forced(Some("codex")), Ok(Some(Picked::Codex)));
        assert_eq!(forced(Some("gemini-cli")), Ok(Some(Picked::GeminiCli)));
        assert_eq!(forced(Some("openai")), Ok(Some(Picked::OpenAi)));
        assert_eq!(forced(Some("mistral")), Ok(Some(Picked::Mistral)));
        assert_eq!(forced(Some("mammouth")), Ok(Some(Picked::Mammouth)));
        assert_eq!(forced(Some(" ")), Ok(None));
        assert_eq!(forced(None), Ok(None));
        assert_eq!(forced(Some("ollama")), Ok(Some(Picked::Ollama)));
        let err = forced(Some("llama")).unwrap_err();
        assert_eq!(err, BadProvider("llama".into()));
        assert!(err.to_string().contains("`mammouth`"));
        assert!(err.to_string().contains("`ollama`"));
        assert!(err.to_string().contains("`openai`"));
        assert!(err.to_string().contains("`claude-code`"));
        assert!(err.to_string().contains("`codex`"));
        assert!(err.to_string().contains("`gemini-cli`"));
        for p in Picked::ALL {
            assert_eq!(Picked::parse(p.id()), Some(p));
        }
    }
}
