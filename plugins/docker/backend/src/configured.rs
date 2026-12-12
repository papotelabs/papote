//! The links a compose configuration sets up between its services, read off `docker compose
//! config --format json`: a hostname in an environment value, and `depends_on`. Pure. Values are read, matched and dropped: what comes out is
//! service names, ports and the names of environment variables, never a value.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// A hostname in an environment value.
    Env,
    DependsOn,
    /// Seen by a scan of the sockets.
    Observed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub source: Source,
    pub port: Option<u16>,
    /// The names of the variables that mention `to`.
    pub keys: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Configuration {
    /// Each service's name and image.
    pub services: Vec<(String, Option<String>)>,
    pub links: Vec<Link>,
}

/// Words in a variable's name that say its value is where something is.
const HOST_KEY_WORDS: [&str; 8] = ["host", "url", "uri", "addr", "endpoint", "server", "broker", "dsn"];

type EnvLinks = BTreeMap<(String, String), (Option<u16>, BTreeSet<String>)>;

pub fn parse(json: &str) -> Result<Configuration, String> {
    let config: Value = serde_json::from_str(json).map_err(|error| format!("failed to read the compose configuration: {error}"))?;
    let services = config.get("services").and_then(Value::as_object).ok_or_else(|| "the compose configuration has no services".to_owned())?;
    let aliases = aliases(services);
    let mut env_links: EnvLinks = BTreeMap::new();
    let mut links = Vec::new();
    for (from, service) in services {
        for (key, value) in environment(service) {
            for (alias, target) in aliases.iter().filter(|(_, target)| *target != from) {
                if let Some(port) = mention(&key, &value, alias) {
                    let entry = env_links.entry((from.clone(), (*target).to_owned())).or_default();
                    entry.0 = entry.0.or(port);
                    entry.1.insert(key.clone());
                }
            }
        }
        links.extend(depends_on(service).into_iter().filter(|to| to != from).map(|to| Link {
            from: from.clone(),
            to,
            source: Source::DependsOn,
            port: None,
            keys: Vec::new(),
        }));
    }
    links.extend(env_links.into_iter().map(|((from, to), (port, keys))| Link { from, to, source: Source::Env, port, keys: keys.into_iter().collect() }));
    links.sort_by(|a, b| (&a.from, &a.to, a.source).cmp(&(&b.from, &b.to, b.source)));
    Ok(Configuration {
        services: services.iter().map(|(name, service)| (name.clone(), service.get("image").and_then(Value::as_str).map(str::to_owned))).collect(),
        links,
    })
}

/// Every name a service is reached by (its name, container name, hostname, network aliases),
/// with the service, longest first so `db-admin` wins over `db`.
fn aliases(services: &serde_json::Map<String, Value>) -> Vec<(String, &str)> {
    let mut aliases: Vec<(String, &str)> = Vec::new();
    for (name, service) in services {
        let mut names = vec![name.clone()];
        for field in ["container_name", "hostname"] {
            names.extend(service.get(field).and_then(Value::as_str).map(str::to_owned));
        }
        for network in service.get("networks").and_then(Value::as_object).into_iter().flat_map(|networks| networks.values()) {
            names.extend(network.get("aliases").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
        }
        aliases.extend(names.into_iter().filter(|alias| !alias.is_empty()).map(|alias| (alias, name.as_str())));
    }
    aliases.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    aliases
}

/// An object, or an array of `KEY=value`.
fn environment(service: &Value) -> Vec<(String, String)> {
    let text = |value: &Value| match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    };
    match service.get("environment") {
        Some(Value::Object(map)) => map.iter().filter_map(|(key, value)| Some((key.clone(), text(value)?))).collect(),
        Some(Value::Array(entries)) => {
            entries.iter().filter_map(Value::as_str).filter_map(|entry| entry.split_once('=')).map(|(key, value)| (key.to_owned(), value.to_owned())).collect()
        }
        _ => Vec::new(),
    }
}

fn depends_on(service: &Value) -> Vec<String> {
    match service.get("depends_on") {
        Some(Value::Object(map)) => map.keys().cloned().collect(),
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

/// Whether `value` (of variable `key`) names host `alias` as a connection; the inner option is
/// the port written after it.
pub fn mention(key: &str, value: &str, alias: &str) -> Option<Option<u16>> {
    let has_scheme = value.contains("://");
    let key_names_a_host = {
        let key = key.to_ascii_lowercase();
        HOST_KEY_WORDS.iter().any(|word| key.contains(word))
    };
    value.match_indices(alias).find_map(|(start, _)| {
        let before = &value[..start];
        let bounded_left = before.is_empty() || before.ends_with("//") || before.ends_with(['@', '=', ',', ' ']);
        if !bounded_left {
            return None;
        }
        let rest = &value[start + alias.len()..];
        let port = match rest.chars().next() {
            None | Some('/' | '?' | ',' | ';' | ' ') => None,
            Some(':') => {
                let digits: String = rest[1..].chars().take_while(char::is_ascii_digit).collect();
                if digits.is_empty() {
                    return None;
                }
                Some(digits.parse::<u16>().ok()?)
            }
            Some(_) => return None,
        };
        (has_scheme || port.is_some() || before.ends_with('@') || (value == alias && key_names_a_host)).then_some(port)
    })
}
