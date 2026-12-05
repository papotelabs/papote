//! The shapes of known tokens and of passwords in connection strings. Each pattern is read twice: by `git grep -E`, as a POSIX extended regular
//! expression, to find the lines worth reading, then by the `regex` crate on those lines, to tell
//! the shapes apart and take the value an id is a digest of. So a pattern keeps to what both read
//! the same: no `\b`, no `\s` or `\d`, classes as `[[:space:]]`.

use std::sync::OnceLock;

use regex::Regex;

struct TokenShape {
    what: &'static str,
    pattern: &'static str,
    /// A credential only when [`is_real_password`] says so of its password.
    is_password: bool,
}

const fn token(what: &'static str, pattern: &'static str) -> TokenShape {
    TokenShape { what, pattern, is_password: false }
}

const TOKEN_SHAPES: &[TokenShape] = &[
    token("GitHub token", "github_pat_[A-Za-z0-9_]{22,}"),
    token("GitHub token", "gh[pousr]_[A-Za-z0-9]{36,}"),
    token("GitLab token", "glpat-[A-Za-z0-9_-]{20,}"),
    token("AWS access key id", "AKIA[0-9A-Z]{16}"),
    token("Azure storage account key", "AccountKey=[A-Za-z0-9+/]{86}=="),
    token("Azure shared access signature", "[?&]sig=[A-Za-z0-9%+/]{40,}"),
    token("Google API key", "AIza[0-9A-Za-z_-]{35}"),
    token("Google service account key", "\"private_key_id\"[[:space:]]*:[[:space:]]*\"[a-f0-9]{40}\""),
    token("Anthropic API key", "sk-ant-[A-Za-z0-9_-]{20,}"),
    token("OpenAI API key", "sk-proj-[A-Za-z0-9_-]{20,}"),
    token("Hugging Face token", "hf_[A-Za-z0-9]{34,}"),
    token("Stripe live key", "[sr]k_live_[0-9a-zA-Z]{24,}"),
    token("Slack token", "xox[baprs]-[0-9A-Za-z-]{10,}"),
    token("Slack webhook URL", "https://hooks\\.slack\\.com/services/T[A-Z0-9]+/B[A-Z0-9]+/[A-Za-z0-9]+"),
    token("Discord webhook URL", "https://(ptb\\.|canary\\.)?discord(app)?\\.com/api/webhooks/[0-9]+/[A-Za-z0-9_-]+"),
    token("SendGrid API key", "SG\\.[A-Za-z0-9_-]{22}\\.[A-Za-z0-9_-]{43}"),
    token("Twilio API key", "SK[0-9a-f]{32}"),
    token("Vault token", "hvs\\.[A-Za-z0-9_-]{24,}"),
    token("npm token", "npm_[A-Za-z0-9]{36}"),
    token("PyPI token", "pypi-AgEIcHlwaS5vcmc[A-Za-z0-9_-]{50,}"),
    token("Docker Hub token", "dckr_pat_[A-Za-z0-9_-]{27,}"),
    token("DigitalOcean token", "dop_v1_[a-f0-9]{64}"),
    token("Shopify token", "shp(at|ca|pa|ss)_[a-fA-F0-9]{32}"),
    token("Databricks token", "dapi[a-f0-9]{32}"),
    token("Linear API key", "lin_api_[A-Za-z0-9]{40}"),
    token("private key", "-----BEGIN (RSA |EC |DSA |OPENSSH |PGP |ENCRYPTED )?PRIVATE KEY-----"),
    TokenShape {
        what: "password in a connection string",
        pattern: "[A-Za-z][A-Za-z0-9+.-]*://[^:/@[:space:]\"']+:[^@/[:space:]\"']+@[^/[:space:]\"']+",
        is_password: true,
    },
    TokenShape { what: "password in a connection string", pattern: "[Pp](assword|wd)=[^;\"'[:space:]]{4,}", is_password: true },
];

/// The storage key of Azurite, the Azure storage emulator, which its documentation publishes.
const AZURITE_KEY: &str = "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

/// A token found on a line: what it is, and the text that matched, which only goes into a digest.
#[derive(Debug, PartialEq, Eq)]
pub struct Found<'a> {
    pub what: &'static str,
    pub value: &'a str,
}

fn compiled() -> &'static [(&'static TokenShape, Regex)] {
    static COMPILED: OnceLock<Vec<(&'static TokenShape, Regex)>> = OnceLock::new();
    COMPILED.get_or_init(|| {
        TOKEN_SHAPES
            .iter()
            .map(|shape| (shape, Regex::new(shape.pattern).unwrap_or_else(|error| panic!("{} is a valid pattern: {error}", shape.what))))
            .collect()
    })
}

/// The patterns, one per shape, for `git grep -E -e …`.
pub fn patterns() -> impl Iterator<Item = &'static str> {
    TOKEN_SHAPES.iter().map(|shape| shape.pattern)
}

/// How many shapes there are.
pub fn count() -> usize {
    TOKEN_SHAPES.len()
}

/// The tokens on `line`, each once, leftmost first; none for a key secret to nobody or a password
/// that is only a placeholder.
pub fn find(line: &str) -> Vec<Found<'_>> {
    let mut found: Vec<(usize, Found<'_>)> = Vec::new();
    for (shape, regex) in compiled() {
        for matched in regex.find_iter(line) {
            let value = matched.as_str();
            if value.contains(AZURITE_KEY) || (shape.is_password && !is_real_password(value)) {
                continue;
            }
            // Two shapes can match the same text: the first listed names it.
            let overlaps = found.iter().any(|(start, earlier)| matched.start() < start + earlier.value.len() && *start < matched.end());
            if !overlaps {
                found.push((matched.start(), Found { what: shape.what, value }));
            }
        }
    }
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, found)| found).collect()
}

/// Whether a connection string or a `Password=` holds a password worth reporting: not a
/// reference, not a placeholder, not for a server on this machine or a name reserved for tests.
fn is_real_password(text: &str) -> bool {
    let (password, host) = match text.split_once("://") {
        Some((_, rest)) => {
            let Some((credentials, host)) = rest.split_once('@') else {
                return false;
            };
            (credentials.split_once(':').map_or("", |(_, password)| password), Some(host))
        }
        None => (text.split_once('=').map_or("", |(_, password)| password), None),
    };
    let host = host.map(|host| host.split([':', '/', '?']).next().unwrap_or_default().to_ascii_lowercase());
    if host.as_deref().is_some_and(is_nobodys_host) {
        return false;
    }
    !is_placeholder(password)
}

/// A host on this machine, or a name RFC 2606 reserves for examples and tests.
fn is_nobodys_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]" | "host.docker.internal")
        || ["example.com", "example.org", "example.net"].iter().any(|reserved| host == *reserved || host.ends_with(&format!(".{reserved}")))
        || [".test", ".example", ".invalid", ".localhost"].iter().any(|suffix| host.ends_with(suffix))
}

/// Whether a value is a reference or a stand-in rather than a secret: `${VAR}`, `<password>`,
/// `changeme`, `your-token-here`, `xxxx`.
pub fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.len() < 4
        || lower.starts_with(['$', '{', '<', '%', '*'])
        || lower.contains("${")
        || lower.contains("{{")
        || lower.bytes().all(|byte| byte == lower.as_bytes()[0])
        || ["password", "passwd", "secret", "changeme", "change-me", "change_me", "example", "placeholder", "your", "dummy", "redacted", "notreal", "not-real"]
            .iter()
            .any(|word| lower.contains(word))
}
