//! The providers Papote runs, by id, and `PAPOTE_PROVIDER`, which forces one. The order that
//! picks the default is [`crate::provider_list::decide`].

use std::fmt;

/// A provider the launch can pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// Anthropic's API; the key comes from `ANTHROPIC_API_KEY`.
    Anthropic,
    /// Claude Code on the person's own login.
    ClaudeCode,
    /// OpenAI's API; the key comes from `OPENAI_API_KEY`.
    OpenAi,
    /// The local stand-in: echoes, no key, no cost.
    Demo,
}

impl Picked {
    /// Every provider, in the order the page and the offered list name them.
    pub const ALL: [Picked; 4] = [
        Picked::Anthropic,
        Picked::ClaudeCode,
        Picked::OpenAi,
        Picked::Demo,
    ];

    /// Its provider id (`claude-code`), as `--provider` and conversations name it.
    pub fn id(self) -> &'static str {
        match self {
            Picked::Anthropic => "anthropic",
            Picked::ClaudeCode => "claude-code",
            Picked::OpenAi => "openai",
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

/// `PAPOTE_PROVIDER` holds something other than the providers Papote runs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("PAPOTE_PROVIDER must be `anthropic`, `claude-code`, `openai` or `demo`, not {0:?}")]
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
    fn the_variable_names_one_provider_or_nothing() {
        assert_eq!(forced(Some(" claude-code ")), Ok(Some(Picked::ClaudeCode)));
        assert_eq!(forced(Some("openai")), Ok(Some(Picked::OpenAi)));
        assert_eq!(forced(Some(" ")), Ok(None));
        assert_eq!(forced(None), Ok(None));
        let err = forced(Some("mistral")).unwrap_err();
        assert_eq!(err, BadProvider("mistral".into()));
        assert!(err.to_string().contains("`openai`"));
        for p in Picked::ALL {
            assert_eq!(Picked::parse(p.id()), Some(p));
        }
    }
}
