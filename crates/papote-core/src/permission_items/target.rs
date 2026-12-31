//! Reading and normalising a target, kind by kind (wiki: Permissions and approval levels › 1.
//! Items). Pure and lexical: nothing here reads the disk or the network.

use super::item::{Item, ItemError, Kind, Wrapped};
use crate::plugin::host::HostCapability;
use crate::plugin::permissions::HostOs;

/// The path variables a file root may start with, as `plugin::root_paths` lists them.
pub(super) const PATH_VARIABLES: [&str; 4] = ["${workspace}", "${home}", "${cache}", "${data}"];

/// Words that name a category or a class, never a thing: risk is a size, not a target.
const CATEGORIES: [&str; 11] = [
    "small",
    "medium",
    "large",
    "any",
    "all",
    "everything",
    "category",
    "class",
    "shell",
    "shells",
    "interpreters",
];

/// The longest target read: a hostile list cannot make matching slow.
const MAX_TARGET: usize = 1024;

/// The normalised target of `kind` written `raw`, and what a `plugin.grant` wraps.
pub(super) fn normalise(
    kind: Kind,
    raw: &str,
    os: HostOs,
) -> Result<(String, Option<Wrapped>), ItemError> {
    let fail = |message: String| ItemError(format!("{kind}:{raw}: {message}"));
    if raw.is_empty() {
        return Err(fail("the target is empty".into()));
    }
    if raw.len() > MAX_TARGET {
        return Err(fail(format!("the target is over {MAX_TARGET} bytes")));
    }
    if let Some(c) = raw.chars().find(|c| c.is_whitespace() || c.is_control()) {
        return Err(fail(format!(
            "the target has a space or control character {c:?}"
        )));
    }
    if raw.contains('*') && !kind.takes_glob() {
        return Err(fail(format!(
            "a {kind} names one thing: a glob is not allowed"
        )));
    }
    if kind == Kind::PluginGrant {
        return grant_text(raw, os).map(|(t, w)| (t, Some(w)));
    }
    let target = match kind {
        Kind::Program => program(raw, os),
        Kind::FilesRead | Kind::FilesWrite | Kind::FilesCache => files(raw, os),
        Kind::Network | Kind::Page | Kind::Embed => origin(raw),
        Kind::Secret => secret(raw),
        Kind::Account => account(raw),
        Kind::Capability => capability(raw),
        Kind::AgentCall => agent_call(raw),
        Kind::ConversationChild => child_act(raw),
        Kind::Tool
        | Kind::ToolAdd
        | Kind::SettingsChange
        | Kind::PluginAdd
        | Kind::WorkspaceDelete => name(raw, "._-*").map(str::to_owned),
        Kind::PluginGrant => return Err(fail("unreachable".into())),
    };
    target.map(|t| (t, None)).map_err(fail)
}

/// A name: not empty, letters, digits and `extra`, and not a category word.
fn name<'a>(text: &'a str, extra: &str) -> Result<&'a str, String> {
    if text.is_empty() {
        return Err("the name is empty".into());
    }
    if CATEGORIES.contains(&text.to_ascii_lowercase().as_str()) {
        return Err(format!(
            "{text:?} is a category, not a target: risk is a size. Write a value, or a glob such as `*`"
        ));
    }
    if let Some(c) = text
        .chars()
        .find(|c| !c.is_alphanumeric() && !extra.contains(*c))
    {
        return Err(format!("{c:?} is not allowed here"));
    }
    Ok(text)
}

fn program(raw: &str, os: HostOs) -> Result<String, String> {
    if raw.contains(['/', '\\']) {
        return Err("a program is its name (`cargo`), not a path".into());
    }
    let name = name(raw, "._-+*")?;
    Ok(match os {
        HostOs::Windows => strip_pathext(&name.to_lowercase()).to_owned(),
        HostOs::Unix => name.to_owned(),
    })
}

/// The extensions Windows runs a program by (its `PATHEXT`, and the scripts it starts).
const PATHEXT: [&str; 14] = [
    "exe", "cmd", "bat", "com", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msc", "ps1", "py", "lnk",
];

/// `name`, lower case, without its Windows program extension (`pwsh.exe` is `pwsh`), however
/// many it has (`pwsh.exe.cmd`); a name that is only an extension is kept. On Windows
/// `pwsh` and `pwsh.exe` start the same program, so a rule and a size for one hold for both.
pub(crate) fn strip_pathext(name: &str) -> &str {
    let mut name = name;
    while let Some((stem, ext)) = name.rsplit_once('.') {
        if stem.is_empty() || !PATHEXT.contains(&ext) {
            break;
        }
        name = stem;
    }
    name
}

fn secret(raw: &str) -> Result<String, String> {
    if raw
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(
            "a secret is a path of names (`git/token`) with no empty, `.` or `..` part".into(),
        );
    }
    name(raw, "._-/").map(str::to_owned)
}

/// `<provider>` (the request form) or `<provider>/<key>`, lower case: the provider
/// `[a-z0-9-]{1,32}` or `*`, the key `[a-z0-9._+@-]{1,128}` with `*` for a glob. Whether the
/// catalogue has the provider is checked where an item is requested, not here: a list keeps
/// reading when a provider leaves the catalogue.
fn account(raw: &str) -> Result<String, String> {
    use crate::accounts::id::{MAX_ACCOUNT_KEY, MAX_PROVIDER_ID};
    let text = raw.to_ascii_lowercase();
    let (provider, key) = match text.split_once('/') {
        Some((p, k)) => (p, Some(k)),
        None => (text.as_str(), None),
    };
    let provider_ok = provider == "*"
        || (!provider.is_empty()
            && provider.len() <= MAX_PROVIDER_ID
            && provider
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
    if !provider_ok {
        return Err(format!(
            "write `<provider>` or `<provider>/<account>`; the provider is 1 to {MAX_PROVIDER_ID} \
             lowercase letters, digits and '-' (`google`)"
        ));
    }
    if let Some(key) = key {
        let ok = !key.is_empty()
            && key.len() <= MAX_ACCOUNT_KEY
            && key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._+@-*".contains(c));
        if !ok {
            return Err(format!(
                "the account {key:?} is 1 to {MAX_ACCOUNT_KEY} of lowercase letters, digits and \
                 . _ + @ - (`me@gmail.com`), or `*`"
            ));
        }
    }
    Ok(text)
}

fn capability(raw: &str) -> Result<String, String> {
    if HostCapability::ALL.iter().any(|c| c.as_str() == raw) {
        return Ok(raw.to_owned());
    }
    let all: Vec<&str> = HostCapability::ALL.iter().map(|c| c.as_str()).collect();
    Err(format!(
        "{raw:?} is not a capability; the capabilities are {}",
        all.join(", ")
    ))
}

/// The acts a `conversation.child` item names: what an agent does to a conversation it started.
pub const CHILD_ACTS: [&str; 5] = ["start", "send", "stop", "close", "wait"];

/// An act of [`CHILD_ACTS`], or a glob (`*`, `s*`).
fn child_act(raw: &str) -> Result<String, String> {
    if raw.contains('*') {
        return name(raw, "*").map(str::to_owned);
    }
    if CHILD_ACTS.contains(&raw) {
        return Ok(raw.to_owned());
    }
    Err(format!(
        "{raw:?} is not an act on a conversation you started: use {}, or `*`",
        CHILD_ACTS.join(", ")
    ))
}

fn agent_call(raw: &str) -> Result<String, String> {
    if raw == "*" {
        return Ok(raw.to_owned());
    }
    let Some((mode, agent)) = raw.split_once(':') else {
        return Err("write `handoff:<agent>`, `nested:<agent>` or `start:<agent>`, or `*`".into());
    };
    if !matches!(mode, "handoff" | "nested" | "start" | "*") {
        return Err(format!(
            "{mode:?} is not a way to call an agent: use `handoff`, `nested` or `start`"
        ));
    }
    name(agent, "._-*")?;
    Ok(raw.to_owned())
}

// ---------------------------------------------------------------------------------------------
// Files

fn files(raw: &str, os: HostOs) -> Result<String, String> {
    let text = raw.replace('\\', "/");
    let segs: Vec<&str> = text
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    if segs.contains(&"..") {
        return Err("`..` is not allowed in a file root".into());
    }
    let (root, rest) = split_root(&text, &segs, os)?;
    check_file_segments(rest)?;
    let joined = if root.is_empty() {
        format!("/{}", rest.join("/"))
    } else {
        rest.iter().fold(root, |acc, s| format!("{acc}/{s}"))
    };
    Ok(match os {
        HostOs::Windows => joined.to_lowercase(),
        HostOs::Unix => joined,
    })
}

/// A file root's anchor (a path variable, a drive, or none for an absolute Unix path) and the
/// folders after it.
fn split_root<'a>(
    text: &str,
    segs: &'a [&'a str],
    os: HostOs,
) -> Result<(String, &'a [&'a str]), String> {
    let first = segs.first().copied().unwrap_or("");
    let not_slash_rooted = !text.starts_with('/');
    if not_slash_rooted && PATH_VARIABLES.contains(&first) {
        Ok((first.to_owned(), &segs[1..]))
    } else if os == HostOs::Unix && text.starts_with('/') {
        Ok((String::new(), segs))
    } else if os == HostOs::Windows && not_slash_rooted && is_drive(first) {
        Ok((first.to_lowercase(), &segs[1..]))
    } else {
        Err(
            "a file root starts with a path variable (`${workspace}`, `${home}`, `${cache}`, \
             `${data}`) or is an absolute path"
                .into(),
        )
    }
}

/// A folder name has `**` only whole, and no character a file system would misread.
fn check_file_segments(segs: &[&str]) -> Result<(), String> {
    for seg in segs {
        if seg.contains("**") && *seg != "**" {
            return Err(format!("{seg:?}: `**` must be a whole folder name"));
        }
        if let Some(c) = seg
            .chars()
            .find(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | ':'))
        {
            return Err(format!(
                "{seg:?} has {c:?}, which a file system would misread"
            ));
        }
    }
    Ok(())
}

fn is_drive(seg: &str) -> bool {
    let mut chars = seg.chars();
    matches!((chars.next(), chars.next(), chars.next()), (Some(c), Some(':'), None) if c.is_ascii_alphabetic())
}

/// The folders of a normalised file target. An absolute Unix path starts with a `/` token, so
/// that `/**` never covers what a path variable names.
pub(super) fn file_segments(target: &str) -> Vec<&str> {
    let mut out = Vec::new();
    if target.starts_with('/') {
        out.push("/");
    }
    out.extend(target.split('/').filter(|s| !s.is_empty()));
    out
}

// ---------------------------------------------------------------------------------------------
// Origins

/// An origin: scheme, host and port. The host is lower case; the port is `None` when it is the
/// scheme's default or absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Origin {
    pub(super) scheme: String,
    pub(super) host: String,
    pub(super) port: Option<String>,
}

impl Origin {
    /// The port that counts: the written one, else the scheme's default, else none.
    pub(super) fn effective_port(&self) -> String {
        match &self.port {
            Some(p) => p.clone(),
            None => default_port(&self.scheme)
                .map(|p| p.to_string())
                .unwrap_or_default(),
        }
    }
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        _ => None,
    }
}

/// Reads `scheme://host[:port]`, normalised.
pub(super) fn parse_origin(raw: &str) -> Result<Origin, String> {
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or("write an origin: `scheme://host`, or `*` for any")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return Err(format!("{scheme:?} is not a scheme"));
    }
    let scheme = scheme.to_ascii_lowercase();
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.contains(['/', '?', '#', '@']) {
        return Err(
            "an origin has no path, query or user name: write `scheme://host[:port]`".into(),
        );
    }
    let (host, port) = split_host_port(rest)?;
    check_host(host)?;
    let port = normalise_port(port, &scheme)?;
    Ok(Origin {
        scheme,
        host: host.to_ascii_lowercase(),
        port,
    })
}

/// Splits `host[:port]`, an IPv6 host keeping its brackets.
fn split_host_port(rest: &str) -> Result<(&str, Option<&str>), String> {
    if !rest.starts_with('[') {
        return Ok(match rest.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (rest, None),
        });
    }
    let end = rest.find(']').ok_or("an IPv6 host needs its closing `]`")?;
    let after = &rest[end + 1..];
    match after.strip_prefix(':') {
        Some(p) => Ok((&rest[..=end], Some(p))),
        None if after.is_empty() => Ok((&rest[..=end], None)),
        None => Err("text after `]` must be a `:port`".into()),
    }
}

/// A host is not empty, writes IPv6 in brackets and has only host characters.
fn check_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err("the host is empty".into());
    }
    if !host.starts_with('[') && host.contains(':') {
        return Err("write an IPv6 host in brackets".into());
    }
    match host
        .chars()
        .find(|c| !c.is_ascii_alphanumeric() && !".-_*[]:".contains(*c))
    {
        Some(c) => Err(format!("{c:?} is not allowed in a host")),
        None => Ok(()),
    }
}

/// The written port, `None` when it is the scheme's default or absent; a `*` pattern is kept.
fn normalise_port(port: Option<&str>, scheme: &str) -> Result<Option<String>, String> {
    match port {
        None => Ok(None),
        Some("") => Err("the port is empty".into()),
        Some(p) if p.contains('*') => {
            if !p.chars().all(|c| c.is_ascii_digit() || c == '*') {
                return Err(format!("{p:?} is not a port"));
            }
            Ok(Some(p.to_owned()))
        }
        Some(p) => {
            let n: u16 = p.parse().map_err(|_| format!("{p:?} is not a port"))?;
            if n == 0 {
                return Err("port 0 is not a port".into());
            }
            Ok((default_port(scheme) != Some(n)).then(|| n.to_string()))
        }
    }
}

fn origin(raw: &str) -> Result<String, String> {
    if raw == "*" {
        return Ok("*".into());
    }
    let o = parse_origin(raw)?;
    Ok(match o.port {
        Some(p) => format!("{}://{}:{p}", o.scheme, o.host),
        None => format!("{}://{}", o.scheme, o.host),
    })
}

// ---------------------------------------------------------------------------------------------
// plugin.grant

fn grant_text(raw: &str, os: HostOs) -> Result<(String, Wrapped), ItemError> {
    if raw == "*" {
        return grant_of("*", None);
    }
    let (plugin, rest) = raw.split_once(':').ok_or_else(|| {
        ItemError(format!(
            "plugin.grant:{raw}: write `<plugin>:<item>` (`docker:network:https://ghcr.io`), \
             `<plugin>:*` or `*`"
        ))
    })?;
    if rest == "*" {
        return grant_of(plugin, None);
    }
    let inner = Item::parse_for(rest, os)?;
    grant_of(plugin, Some(&inner))
}

/// The target and wrapped parts of `plugin.grant:<plugin>:<inner>`.
pub(super) fn grant_of(plugin: &str, inner: Option<&Item>) -> Result<(String, Wrapped), ItemError> {
    let fail = |message: String| ItemError(format!("plugin.grant:{plugin}: {message}"));
    if plugin.is_empty() {
        return Err(fail("the plugin is empty".into()));
    }
    name(plugin, "._-*").map_err(fail)?;
    if inner.is_some_and(|i| i.kind() == Kind::PluginGrant) {
        return Err(fail(
            "a permission to add permissions is not an item".into(),
        ));
    }
    let target = match inner {
        None if plugin == "*" => "*".to_owned(),
        None => format!("{plugin}:*"),
        Some(i) => format!("{plugin}:{i}"),
    };
    Ok((
        target,
        Wrapped {
            plugin: plugin.to_owned(),
            inner: inner.map(|i| Box::new(i.clone())),
        },
    ))
}
