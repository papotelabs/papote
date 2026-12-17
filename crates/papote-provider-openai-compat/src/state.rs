//! How a provider on this crate reports itself on Settings › Providers & models: available
//! with a key, not configured without one, as the Anthropic provider is.

use papote_core::provider_list::{ProviderProblem, ProviderState};

/// A key-based provider's row state, from whether its key is set. The key is never held here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyState {
    /// `available` with a key, `not-configured` without one.
    pub state: ProviderState,
    /// `no-key` when not configured; `None` when available.
    pub problem: Option<ProviderProblem>,
    /// The row's one line: `<source> is set (not checked)` or `<source> is not set`.
    pub detail: String,
}

/// The state of a provider whose key, read from `source` (an environment variable, a secret's
/// name), is `key`. A blank key counts as none. The key is not checked with the service.
pub fn key_state(key: Option<&str>, source: &str) -> KeyState {
    if key.is_some_and(|k| !k.trim().is_empty()) {
        KeyState {
            state: ProviderState::Available,
            problem: None,
            detail: format!("{source} is set (not checked)"),
        }
    } else {
        KeyState {
            state: ProviderState::NotConfigured,
            problem: Some(ProviderProblem::NoKey),
            detail: format!("{source} is not set"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_makes_it_available_and_none_or_a_blank_one_does_not() {
        let set = key_state(Some("k"), "EXAMPLE_API_KEY");
        assert_eq!((set.state, set.problem), (ProviderState::Available, None));
        assert_eq!(set.detail, "EXAMPLE_API_KEY is set (not checked)");
        for key in [None, Some(""), Some("  ")] {
            let unset = key_state(key, "EXAMPLE_API_KEY");
            assert_eq!(
                (unset.state, unset.problem),
                (ProviderState::NotConfigured, Some(ProviderProblem::NoKey))
            );
            assert_eq!(unset.detail, "EXAMPLE_API_KEY is not set");
        }
    }
}
