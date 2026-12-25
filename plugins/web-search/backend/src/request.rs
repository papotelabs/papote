//! The `search` tool's arguments, checked, and the request they become: one GET of the Brave Search
//! API (`https://api.search.brave.com/res/v1/web/search`) with the key as a secret reference in the
//! `X-Subscription-Token` header, which the runner resolves; the plugin never holds the key.

use papote_plugin_sdk::Args;
use serde_json::Value;

/// The Brave Search API's web search endpoint.
pub const SEARCH_URL: &str = "https://api.search.brave.com/res/v1/web/search";
/// The key, by reference: `secret:<plugin id>/<secret id>`, as `plugin.json` declares it.
pub const KEY_REFERENCE: &str = "secret:web-search/braveApiKey";
/// The arguments the tool takes.
pub const ARGUMENTS: [&str; 5] = ["query", "count", "freshness", "country", "language"];
/// How many results are asked when `count` is left out.
pub const DEFAULT_COUNT: u64 = 10;
/// The most results one request may ask (the API's own limit).
pub const MAX_COUNT: u64 = 20;
/// The longest query, in characters (the API refuses more than 400).
pub const MAX_QUERY_CHARS: usize = 400;

/// A search, as the agent asked it and the API takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    /// The words searched, trimmed.
    pub query: String,
    /// How many results, 1 to 20.
    pub count: u64,
    /// The API's `freshness`: `pd`, `pw`, `pm`, `py` or `YYYY-MM-DDtoYYYY-MM-DD`.
    pub freshness: Option<String>,
    /// A two-letter country code, upper case.
    pub country: Option<String>,
    /// The API's `search_lang`, lower case (`en`, `pt-br`).
    pub language: Option<String>,
}

impl Query {
    /// Reads and checks the tool's arguments; the error says which one is wrong, for the model.
    pub fn parse(arguments: &Value) -> Result<Query, String> {
        let args = Args::new(arguments);
        args.only_for(&ARGUMENTS, "this tool")?;
        let query = args.string("query")?.trim();
        if query.is_empty() {
            return Err("query is required: say what to search for".into());
        }
        if query.chars().count() > MAX_QUERY_CHARS {
            return Err(format!(
                "query is too long: at most {MAX_QUERY_CHARS} characters"
            ));
        }
        Ok(Query {
            query: query.to_owned(),
            count: args
                .opt_int("count", 1..=MAX_COUNT)?
                .unwrap_or(DEFAULT_COUNT),
            freshness: args.opt_string("freshness")?.map(freshness).transpose()?,
            country: args.opt_string("country")?.map(country).transpose()?,
            language: args.opt_string("language")?.map(language).transpose()?,
        })
    }

    /// The request's URL: the endpoint and the query string, every value percent-encoded.
    pub fn url(&self) -> String {
        let mut url = format!(
            "{SEARCH_URL}?q={}&count={}&result_filter=web&text_decorations=false",
            encode(&self.query),
            self.count
        );
        for (name, value) in [
            ("freshness", &self.freshness),
            ("country", &self.country),
            ("search_lang", &self.language),
        ] {
            if let Some(value) = value {
                url.push_str(&format!("&{name}={}", encode(value)));
            }
        }
        url
    }
}

/// The request's headers; the key is only the reference.
pub fn headers() -> [(&'static str, &'static str); 2] {
    [
        ("accept", "application/json"),
        ("x-subscription-token", KEY_REFERENCE),
    ]
}

/// `day`, `week`, `month`, `year` (or the API's `pd`, `pw`, `pm`, `py`) as the API's code; a range
/// `YYYY-MM-DDtoYYYY-MM-DD` as it is.
fn freshness(text: &str) -> Result<String, String> {
    let lower = text.trim().to_ascii_lowercase();
    let code = match lower.as_str() {
        "day" | "pd" => "pd",
        "week" | "pw" => "pw",
        "month" | "pm" => "pm",
        "year" | "py" => "py",
        _ if is_range(&lower) => return Ok(lower),
        _ => return Err(
            "freshness must be day, week, month, year, or a range such as 2026-11-01to2026-11-30"
                .into(),
        ),
    };
    Ok(code.to_owned())
}

/// Whether `text` is `YYYY-MM-DDtoYYYY-MM-DD` (the shape only: the API checks the dates).
fn is_range(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 22
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 | 16 | 19 => *b == b'-',
            10 => *b == b't',
            11 => *b == b'o',
            _ => b.is_ascii_digit(),
        })
}

/// A two-letter country code, upper case.
fn country(text: &str) -> Result<String, String> {
    let code = text.trim();
    if code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic()) {
        Ok(code.to_ascii_uppercase())
    } else {
        Err("country must be a two-letter code such as US or FR".into())
    }
}

/// A language code (`en`, `fr`, `pt-br`), lower case.
fn language(text: &str) -> Result<String, String> {
    let code = text.trim().to_ascii_lowercase();
    let letters = code.bytes().take_while(u8::is_ascii_lowercase).count();
    let valid = (2..=3).contains(&letters)
        && code.len() <= 8
        && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    if valid {
        Ok(code)
    } else {
        Err("language must be a code such as en, fr or pt-br".into())
    }
}

/// `text` percent-encoded for a query string: only letters, digits and `-._~` stay as they are.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
