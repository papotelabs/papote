//! What a plugin's manifest requests (wiki: Permissions and approval levels › 3, Manifest):
//! `permissions` is a list of items, values or globs, each with an optional version, a reason
//! and an `optional` mark; this reads that list, and turns the older `permissions` object into
//! the same requests and back.
//!
//! The older block ([`crate::plugin::permissions::Permissions`]) stays the view the sandbox's
//! start configuration, the cards and the RPCs read ([`super::legacy`]), so a list is also
//! written as that block, as far as the block can say it.

use super::item::{Item, Kind};
use super::legacy::{items_of, permissions_of};
use crate::plugin::host::HostCapability;
use crate::plugin::names::{SECRET_ID_RULE, check_secret_id};
use crate::plugin::permissions::{HostOs, Permissions, SecretDecl, check_network, parse_program};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// One item a manifest requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// What is requested: a value or a glob, of a kind a plugin may ask for.
    pub item: Item,
    /// A program's version constraint (`>=2.40`), as written; for a program only.
    pub version: Option<String>,
    /// Why, shown on the add card; for a secret it says what the secret is for.
    pub why: Option<String>,
    /// A secret's name on the add card and in the plugin's settings (`Git token`); for a secret
    /// only, its id when absent.
    pub label: Option<String>,
    /// Offered unticked on the add card, or ticked when the workspace already uses it
    /// (replaces `programs.detect`); for a program only.
    pub optional: bool,
}

/// The object form of one entry: `{ "item": "program:git", "version": ">=2.40", … }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    item: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    why: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    optional: bool,
}

/// The kinds a manifest may request: what a plugin's code reaches, not what an agent does.
fn requestable(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Program
            | Kind::FilesRead
            | Kind::FilesWrite
            | Kind::FilesCache
            | Kind::Network
            | Kind::Embed
            | Kind::Secret
            | Kind::Capability
    )
}

fn parse_item(text: &str) -> Result<Item, String> {
    Item::parse_either_os(text).map_err(|e| e.to_string())
}

/// Reads the manifest's `permissions` list of plugin `plugin`.
///
/// # Errors
/// The first fault, as a sentence naming the entry: an unknown kind, a kind a plugin cannot
/// request, a glob where the kind takes none, a network glob other than a `*.` wildcard host
/// ([`crate::plugin::host_pattern`]), `..` in a file root, a duplicate, a `version` or
/// `optional` on what is not a program, a bad version, a secret of another plugin, and
/// `capability:run.person` without `capability:run`.
pub fn read(plugin: &str, list: &[Value]) -> Result<Vec<Request>, String> {
    let mut out: Vec<Request> = Vec::new();
    for (at, value) in list.iter().enumerate() {
        let request =
            read_request(plugin, value, &out).map_err(|e| format!("permissions[{at}]: {e}"))?;
        out.push(request);
    }
    check_person_capabilities(&out)?;
    Ok(out)
}

/// Reads one entry of the list as a request, given the requests read before it. The fault is
/// the sentence without the entry's position.
fn read_request(plugin: &str, value: &Value, before: &[Request]) -> Result<Request, String> {
    let entry = match value {
        Value::String(text) => Entry {
            item: text.clone(),
            version: None,
            why: None,
            label: None,
            optional: false,
        },
        Value::Object(_) => serde_json::from_value(value.clone()).map_err(|e| e.to_string())?,
        other => {
            return Err(format!(
                "write an item `kind:target` or {{ \"item\": … }}, not {other}"
            ));
        }
    };
    let mut item = parse_item(&entry.item)?;
    if !requestable(item.kind()) {
        return Err(format!(
            "{item} is not something a plugin requests ({} is judged by the agent's approval \
             level)",
            item.kind()
        ));
    }
    if item.kind() == Kind::Secret {
        item = own_secret(plugin, &item)?;
    }
    if item.kind() == Kind::Network && item.is_glob() {
        // The one network glob a plugin may ask for: `http(s)://*.<domain>[:port]`, large.
        check_network(item.target()).map_err(|e| format!("{item}: {e}"))?;
    }
    check_fields_fit(&entry, &item)?;
    if let Some(version) = &entry.version {
        check_version(version, &item)?;
    }
    if before.iter().any(|r| r.item == item) {
        return Err(format!("{item} is listed twice"));
    }
    Ok(Request {
        item,
        version: entry.version,
        why: entry.why,
        label: entry.label,
        optional: entry.optional,
    })
}

/// `version` and `optional` are for a program, `label` for a secret.
fn check_fields_fit(entry: &Entry, item: &Item) -> Result<(), String> {
    if entry.version.is_some() && item.kind() != Kind::Program {
        return Err(format!("`version` is for a program, not {item}"));
    }
    if entry.label.is_some() && item.kind() != Kind::Secret {
        return Err(format!("`label` is for a secret, not {item}"));
    }
    if entry.optional && item.kind() != Kind::Program {
        return Err(format!("`optional` is for a program, not {item}"));
    }
    Ok(())
}

/// A version is for one program and reads like `>=1.2.3`.
fn check_version(version: &str, item: &Item) -> Result<(), String> {
    if item.is_glob() {
        return Err(format!("a version needs one program, not {item}"));
    }
    if !version.starts_with(['<', '>', '=']) {
        return Err(format!(
            "the version must read like >=1.2.3, not {version:?}"
        ));
    }
    parse_program(&format!("{}{version}", item.target()))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A person's capability (`run.person`) needs the plugin's own (`run`) too.
fn check_person_capabilities(requests: &[Request]) -> Result<(), String> {
    let asks = |name: &str| {
        requests
            .iter()
            .any(|r| r.item.kind() == Kind::Capability && r.item.target() == name)
    };
    for (person, base) in [
        ("terminal.person", "terminal"),
        ("browser.person", "browser"),
        ("run.person", "run"),
    ] {
        if asks(person) && !asks(base) {
            return Err(format!(
                "permissions: capability:{person} needs capability:{base} too"
            ));
        }
    }
    Ok(())
}

/// `secret:<id>` or `secret:<plugin>/<id>` as `secret:<plugin>/<id>`: a plugin requests its
/// own secrets only.
fn own_secret(plugin: &str, item: &Item) -> Result<Item, String> {
    let target = item.target();
    let id = match target.split_once('/') {
        Some((owner, id)) if owner == plugin => id,
        Some(_) => return Err(format!("{item} is another plugin's secret")),
        None => target,
    };
    if check_secret_id(id).is_err() {
        return Err(format!(
            "{item}: {id:?} is not a secret id: {SECRET_ID_RULE}"
        ));
    }
    Item::with_kind(Kind::Secret, &format!("{plugin}/{id}"), HostOs::current())
        .map_err(|e| e.to_string())
}

/// What the older `permissions` object requests, as requests: its programs with their versions
/// (`detect` ones `optional`), its secrets with their description as the reason.
pub fn requests_of(plugin: &str, permissions: &Permissions) -> Vec<Request> {
    let program = |entry: &String| parse_program(entry).ok();
    let mut out: Vec<Request> = Vec::new();
    for item in items_of(plugin, permissions) {
        let name = (item.kind() == Kind::Program).then(|| item.target().to_owned());
        let (version, optional) = match &name {
            Some(name) => {
                let always = permissions
                    .programs
                    .always
                    .iter()
                    .filter_map(program)
                    .find(|p| &p.name == name);
                let detect = permissions
                    .programs
                    .detect
                    .iter()
                    .filter_map(program)
                    .find(|p| &p.name == name);
                match (always, detect) {
                    (Some(p), _) => (p.constraint, false),
                    (None, Some(p)) => (p.constraint, true),
                    (None, None) => (None, false),
                }
            }
            None => (None, false),
        };
        let secret = item
            .secret_id(plugin)
            .and_then(|id| permissions.secrets.iter().find(|s| s.id == id));
        let why = secret
            .map(|s| s.description.clone())
            .filter(|d| !d.is_empty());
        let label = secret.map(|s| s.label.clone()).filter(|l| !l.is_empty());
        out.push(Request {
            item,
            version,
            why,
            label,
            optional,
        });
    }
    out
}

/// The older block that says `requests`, as far as it can: a glob it cannot say (a file glob
/// other than `/**`, a program glob) is left out of it, but not out of the requests; a `*.`
/// wildcard host is in it. `homes` is the manifest's `programs.homes`.
pub fn block_of(
    plugin: &str,
    requests: &[Request],
    homes: Option<BTreeMap<String, Vec<crate::plugin::permissions::ToolHome>>>,
) -> Permissions {
    let mut baseline = Permissions::default();
    for r in requests {
        match r.item.kind() {
            Kind::Program if !r.item.is_glob() => {
                let entry = format!("{}{}", r.item.target(), r.version.as_deref().unwrap_or(""));
                if r.optional {
                    baseline.programs.detect.push(entry);
                } else {
                    baseline.programs.always.push(entry);
                }
            }
            Kind::Secret => {
                let Some(id) = r.item.secret_id(plugin) else {
                    continue;
                };
                baseline.secrets.push(SecretDecl {
                    id: id.to_owned(),
                    label: r.label.clone().unwrap_or_else(|| id.to_owned()),
                    description: r.why.clone().unwrap_or_default(),
                });
            }
            _ => {}
        }
    }
    baseline.programs.homes = homes;
    let items: Vec<Item> = requests.iter().map(|r| r.item.clone()).collect();
    permissions_of(plugin, &items, &baseline)
}

/// The capabilities a list names, for a check that wants them as values.
pub fn capabilities(requests: &[Request]) -> Vec<HostCapability> {
    requests
        .iter()
        .filter(|r| r.item.kind() == Kind::Capability)
        .filter_map(|r| {
            HostCapability::ALL
                .into_iter()
                .find(|c| c.as_str() == r.item.target())
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use serde_json::json;

    fn list(v: Value) -> Vec<Value> {
        v.as_array().unwrap().clone()
    }

    fn fault(v: Value) -> String {
        read("tools", &list(v)).unwrap_err()
    }

    #[test]
    fn strings_and_objects_read_as_requests() {
        let got = read(
            "tools",
            &list(json!([
                "capability:run",
                "files.write:${workspace}/.papote/runner",
                { "item": "program:git", "version": ">=2.40", "why": "Reads your repository" },
                { "item": "program:cargo", "optional": true },
                "secret:token",
                "network:https://*.docker.io"
            ])),
        )
        .unwrap();
        let items: Vec<String> = got.iter().map(|r| r.item.to_string()).collect();
        assert_eq!(
            items,
            [
                "capability:run",
                "files.write:${workspace}/.papote/runner",
                "program:git",
                "program:cargo",
                "secret:tools/token",
                "network:https://*.docker.io"
            ]
        );
        assert_eq!(got[2].version.as_deref(), Some(">=2.40"));
        assert_eq!(got[2].why.as_deref(), Some("Reads your repository"));
        assert!(got[3].optional && !got[2].optional);
    }

    #[test]
    fn what_breaks_a_rule_is_refused_with_the_entry_named() {
        assert!(fault(json!(["bogus:x"])).contains("permissions[0]"));
        assert!(fault(json!(["program:a", "secret:*"])).contains("permissions[1]"));
        assert!(fault(json!(["capability:*"])).contains("glob is not allowed"));
        assert!(fault(json!(["files.write:${workspace}/../x"])).contains("`..`"));
        assert!(fault(json!(["program:git", "program:git"])).contains("listed twice"));
        assert!(fault(json!(["tool:git.push"])).contains("not something a plugin requests"));
        assert!(fault(json!(["page:*"])).contains("not something a plugin requests"));
        assert!(
            fault(json!([{ "item": "network:https://x", "optional": true }])).contains("optional")
        );
        assert!(
            fault(json!([{ "item": "network:https://x", "version": ">=1" }])).contains("version")
        );
        assert!(
            fault(json!([{ "item": "program:git", "version": "2" }])).contains("permissions[0]")
        );
        assert!(fault(json!([{ "item": "program:*", "version": ">=1" }])).contains("one program"));
        assert!(fault(json!(["secret:other/token"])).contains("another plugin's"));
        assert!(fault(json!(["secret:tools/a/token"])).contains("not a secret id"));
        assert!(fault(json!([{ "item": "program:git", "extra": 1 }])).contains("extra"));
        assert!(fault(json!([5])).contains("write an item"));
        assert!(fault(json!([{ "item": "program:git", "label": "x" }])).contains("label"));
        assert!(fault(json!(["capability:run.person"])).contains("needs capability:run"));
        assert!(
            read(
                "t",
                &list(json!(["capability:run.person", "capability:run"]))
            )
            .is_ok()
        );
    }

    #[test]
    fn the_older_block_reads_as_requests_and_back() {
        let mut p = Permissions::default();
        p.programs.always = vec!["git>=2.40".into()];
        p.programs.detect = vec!["cargo".into()];
        p.network = vec!["https://crates.io".into()];
        p.secrets = vec![SecretDecl {
            id: "token".into(),
            label: "Token".into(),
            description: "Why.".into(),
        }];
        p.host = vec![HostCapability::Terminal];
        let requests = requests_of("tools", &p);
        let git = requests.iter().find(|r| r.item.target() == "git").unwrap();
        assert_eq!(
            (git.version.as_deref(), git.optional),
            (Some(">=2.40"), false)
        );
        let cargo = requests
            .iter()
            .find(|r| r.item.target() == "cargo")
            .unwrap();
        assert!(cargo.optional);
        let secret = requests
            .iter()
            .find(|r| r.item.kind() == Kind::Secret)
            .unwrap();
        assert_eq!(secret.why.as_deref(), Some("Why."));
        assert_eq!(secret.label.as_deref(), Some("Token"));
        let back = block_of("tools", &requests, None);
        assert_eq!(back.programs, p.programs);
        assert_eq!(back.network, p.network);
        assert_eq!(back.host, p.host);
        assert_eq!(back.secrets[0].id, "token");
        assert_eq!(back.secrets[0].description, "Why.");
        assert_eq!(back.secrets[0].label, "Token");
    }

    #[test]
    fn a_glob_the_block_cannot_say_stays_in_the_requests_only() {
        let requests = read(
            "tools",
            &list(json!([
                "files.read:${workspace}/**/*.md",
                "network:https://*.docker.io",
                "network:https://ghcr.io"
            ])),
        )
        .unwrap();
        let block = block_of("tools", &requests, None);
        assert!(block.files.read.is_empty());
        assert_eq!(block.network, ["https://*.docker.io", "https://ghcr.io"]);
        assert_eq!(requests.len(), 3);
    }

    #[test]
    fn a_network_glob_is_a_leading_wildcard_label_over_a_domain() {
        let ok = read(
            "tools",
            &list(json!([
                "network:https://*.githubusercontent.com",
                "network:https://*.blob.core.windows.net",
                "network:http://*.Example.co.uk:8080"
            ])),
        )
        .unwrap();
        assert_eq!(
            ok[2].item.to_string(),
            "network:http://*.example.co.uk:8080"
        );
        for (bad, says) in [
            ("network:*", "a wildcard entry is"),
            ("network:https://*", "whole first label"),
            ("network:https://a*.example.com", "whole first label"),
            ("network:https://*.com", "two labels"),
            ("network:https://*.co.uk", "public suffix"),
            ("network:https://*.github.io", "public suffix"),
            ("network:tcp://*.example.com:22", "tcp:// takes no wildcard"),
            ("network:https://*.example.com:*", "not a port"),
        ] {
            let fault = fault(json!([bad]));
            assert!(fault.contains(says), "{bad}: {fault}");
        }
    }

    #[test]
    fn a_secret_items_id_is_read_whole_by_every_reader() {
        let nested = Item::parse("secret:tools/a/token").unwrap();
        assert_eq!(nested.secret_id("tools"), Some("a/token"));
        assert_eq!(nested.secret_id("tool"), None);
        assert_eq!(Item::parse("program:git").unwrap().secret_id("tools"), None);
        // The older block keeps the id whole, so its declaration keeps its label.
        let request = Request {
            item: nested,
            version: None,
            why: Some("Why.".into()),
            label: Some("A token".into()),
            optional: false,
        };
        let block = block_of("tools", &[request], None);
        assert_eq!(block.secrets.len(), 1);
        assert_eq!(block.secrets[0].id, "a/token");
        assert_eq!(block.secrets[0].label, "A token");
    }
}
