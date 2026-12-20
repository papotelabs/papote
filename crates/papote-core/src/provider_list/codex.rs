//! What the check of `codex` found ([`CodexCheck`]): where it is, its version, and how it is
//! signed in, as `codex --version` and `codex login status` answered. Only the sign-in
//! method's name is kept, never what `login status` printed (it shows part of an API key).

use super::ProviderProblem;
use std::path::PathBuf;

/// What the check of `codex` found, its parts kept apart so the page can name the path even
/// when `codex` is not usable. Usable when found, signed in, and no run failed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CodexCheck {
    /// The `codex` found; `None` when none was.
    pub path: Option<PathBuf>,
    /// Its version (`0.98.0`), once `--version` answered with one.
    pub version: Option<String>,
    /// How it is signed in (`ChatGPT`, `API key`), when `login status` says it is.
    pub sign_in: Option<String>,
    /// Why a run of the check failed (`--version timed out`); its words have no path.
    pub failure: Option<String>,
}

impl CodexCheck {
    /// Papote can run a turn on it now.
    pub fn usable(&self) -> bool {
        self.path.is_some() && self.sign_in.is_some() && self.failure.is_none()
    }

    /// Why it is not usable, for the shell; `None` when it is.
    pub fn problem_kind(&self) -> Option<ProviderProblem> {
        if self.usable() {
            return None;
        }
        Some(match (&self.path, &self.failure) {
            (None, _) => ProviderProblem::NotFound,
            (Some(_), Some(_)) => ProviderProblem::CheckFailed,
            (Some(_), None) => ProviderProblem::NotSignedIn,
        })
    }

    /// The one line the log and the page say: `codex 0.98.0 at <path>, signed in (ChatGPT)`,
    /// `codex 0.98.0 at <path>: not signed in`, `<path>: --version timed out`, or `not found`.
    pub fn line(&self) -> String {
        let Some(path) = &self.path else {
            return "not found".to_owned();
        };
        let at = match &self.version {
            Some(v) => format!("codex {v} at {}", path.display()),
            None => path.display().to_string(),
        };
        match (&self.failure, &self.sign_in) {
            (Some(failure), _) => format!("{at}: {failure}"),
            (None, Some(method)) => format!("{at}, signed in ({method})"),
            (None, None) => format!("{at}: not signed in"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found() -> CodexCheck {
        CodexCheck {
            path: Some(PathBuf::from("C:\\x\\codex.exe")),
            version: Some("0.98.0".into()),
            sign_in: Some("ChatGPT".into()),
            failure: None,
        }
    }

    #[test]
    fn found_and_signed_in_is_usable_and_each_other_case_says_why_not() {
        assert!(found().usable());
        assert_eq!(found().problem_kind(), None);
        assert_eq!(
            found().line(),
            "codex 0.98.0 at C:\\x\\codex.exe, signed in (ChatGPT)"
        );
        let signed_out = CodexCheck {
            sign_in: None,
            ..found()
        };
        assert!(!signed_out.usable());
        assert_eq!(
            signed_out.problem_kind(),
            Some(ProviderProblem::NotSignedIn)
        );
        assert_eq!(
            signed_out.line(),
            "codex 0.98.0 at C:\\x\\codex.exe: not signed in"
        );
        let failed = CodexCheck {
            version: None,
            sign_in: None,
            failure: Some("--version timed out".into()),
            ..found()
        };
        assert_eq!(failed.problem_kind(), Some(ProviderProblem::CheckFailed));
        assert_eq!(failed.line(), "C:\\x\\codex.exe: --version timed out");
        let none = CodexCheck::default();
        assert_eq!(none.problem_kind(), Some(ProviderProblem::NotFound));
        assert_eq!(none.line(), "not found");
    }
}
