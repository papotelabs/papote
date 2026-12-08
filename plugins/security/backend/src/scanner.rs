//! The seven opt-in scanners, by the ids the agent's `scan.start`, the settings and the store use
//! (wiki: Security plugin › What it does).

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scanner {
    Gitleaks,
    Trufflehog,
    Dependencies,
    Osv,
    TrivyConfig,
    TrivyImage,
    Semgrep,
}

impl Scanner {
    pub const ALL: [Scanner; 7] =
        [Scanner::Gitleaks, Scanner::Trufflehog, Scanner::Dependencies, Scanner::Osv, Scanner::TrivyConfig, Scanner::TrivyImage, Scanner::Semgrep];

    /// Its id, which is also the key of its on/off setting.
    pub fn id(self) -> &'static str {
        match self {
            Scanner::Gitleaks => "gitleaks",
            Scanner::Trufflehog => "trufflehog",
            Scanner::Dependencies => "dependencies",
            Scanner::Osv => "osv",
            Scanner::TrivyConfig => "trivyConfig",
            Scanner::TrivyImage => "trivyImage",
            Scanner::Semgrep => "semgrep",
        }
    }

    pub fn from_id(id: &str) -> Option<Scanner> {
        Scanner::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Its name for people.
    pub fn label(self) -> &'static str {
        match self {
            Scanner::Gitleaks => "Gitleaks",
            Scanner::Trufflehog => "TruffleHog",
            Scanner::Dependencies => "The Rust and JavaScript audits",
            Scanner::Osv => "OSV-Scanner",
            Scanner::TrivyConfig => "Trivy (configuration)",
            Scanner::TrivyImage => "Trivy (images)",
            Scanner::Semgrep => "Semgrep",
        }
    }

    /// The key of its time-limit setting, in minutes.
    pub fn timeout_key(self) -> String {
        format!("{}Timeout", self.id())
    }

    /// Whether it is on: its boolean setting, off when not set.
    pub fn is_on(self, settings: &Value) -> bool {
        settings[self.id()].as_bool().unwrap_or(false)
    }
}

/// Whether the setting `docker` lets a scanner missing here run in the scanners image.
pub fn docker_allowed(settings: &Value) -> bool {
    settings["docker"].as_str().unwrap_or("auto") != "never"
}
