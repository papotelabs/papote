//! The three providers Papote runs, by id, and `PAPOTE_PROVIDER`, which forces one. The order
//! that picks the default is [`crate::provider_list::decide`].

use std::fmt;

/// A provider the launch can pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// Anthropic's API; the key comes from `ANTHROPIC_API_KEY`.
    Anthropic,
    /// Claude Code on the person's own login.
    ClaudeCode,
    /// The local stand-in: echoes, no key, no cost.
    Demo,
}

impl Picked {
    /// Its provider id (`claude-code`), as `--provider` and conversations name it.
    pub fn id(self) -> &'static str {
        match self {
            Picked::Anthropic => "anthropic",
            Picked::ClaudeCode => "claude-code",
            Picked::Demo => "demo",
        }
    }

    /// The provider named `id`, if it is one of the three.
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "anthropic" => Some(Picked::Anthropic),
            "claude-code" => Some(Picked::ClaudeCode),
            "demo" => Some(Picked::Demo),
            _ => None,
        }
    }
}

impl fmt::Display for Picked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// `PAPOTE_PROVIDER` holds something other than the three providers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("PAPOTE_PROVIDER must be `anthropic`, `claude-code` or `demo`, not {0:?}")]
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
    fn the_variable_names_one_of_three_or_nothing() {
        assert_eq!(forced(Some(" claude-code ")), Ok(Some(Picked::ClaudeCode)));
        assert_eq!(forced(Some(" ")), Ok(None));
        assert_eq!(forced(None), Ok(None));
        let err = forced(Some("openai")).unwrap_err();
        assert_eq!(err, BadProvider("openai".into()));
        assert!(err.to_string().contains("`claude-code`"));
        for p in [Picked::Anthropic, Picked::ClaudeCode, Picked::Demo] {
            assert_eq!(Picked::parse(p.id()), Some(p));
        }
    }
}
