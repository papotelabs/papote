//! Words (wiki: Permissions and approval levels › 1, "Says to you"): the plain-English sentence
//! for an item. The shell draws its own translated copy; this one is the reference and the
//! text a model reads.

use super::item::{Item, Kind};
use super::target::{PATH_VARIABLES, parse_origin};

/// A sentence in three parts: the verb as a sentence starts it, the same verb after "Lets x",
/// and what follows.
struct Phrase {
    verb: String,
    bare: String,
    object: String,
}

fn phrase(verb: &str, bare: &str, object: impl Into<String>) -> Phrase {
    Phrase {
        verb: verb.into(),
        bare: bare.into(),
        object: object.into(),
    }
}

impl Item {
    /// The sentence that says what the item lets happen: "Runs `cargo` as you", "Writes anywhere
    /// in the workspace", "Connects to any github.com host".
    pub fn words(&self) -> String {
        let p = self.phrase();
        format!("{} {}", p.verb, p.object)
    }

    fn phrase(&self) -> Phrase {
        let t = self.target();
        let glob = self.is_glob();
        match self.kind() {
            Kind::Program => phrase("Runs", "run", program_object(t, glob)),
            Kind::FilesRead => phrase("Reads", "read", place(t)),
            Kind::FilesWrite => phrase("Writes", "write", place(t)),
            Kind::FilesCache => phrase("Keeps cache files", "keep cache files", place(t)),
            Kind::Network => phrase(
                "Connects",
                "connect",
                star_or(t, "anywhere", || format!("to {}", origin_words(t))),
            ),
            Kind::Page => phrase(
                "Opens",
                "open",
                star_or(t, "any page", || format!("pages of {}", origin_words(t))),
            ),
            Kind::Embed => phrase(
                "Shows",
                "show",
                star_or(t, "any address in a frame", || {
                    format!("{} in a frame", origin_words(t))
                }),
            ),
            Kind::Secret => phrase("Uses", "use", secret_object(t)),
            Kind::Account => phrase("Uses", "use", account_object(self)),
            Kind::Capability => capability(t),
            Kind::Tool => phrase("Uses", "use", tool_object(t, glob)),
            Kind::ToolAdd => phrase(
                "Adds",
                "add",
                format!("{} to a conversation", tool_object(t, glob)),
            ),
            Kind::AgentCall => agent_call(t),
            Kind::SettingsChange => named("Changes", "change", "setting", t),
            Kind::PluginAdd => named("Adds", "add", "plugin", t),
            Kind::WorkspaceDelete => phrase("Deletes", "delete", workspace_object(t, glob)),
            Kind::PluginGrant => self.grant_phrase(),
            Kind::ConversationChild => child_phrase(t),
        }
    }

    /// A `plugin.grant` item: what the grant lets a plugin do, or that it adds some permission.
    fn grant_phrase(&self) -> Phrase {
        match self.grant_parts() {
            Some((plugin, Some(inner))) => {
                let inner = inner.phrase();
                phrase(
                    "Lets",
                    "let",
                    format!("{} {} {}", plugin_words(plugin), inner.bare, inner.object),
                )
            }
            Some((plugin, None)) => phrase(
                "Adds",
                "add",
                format!("any permission to {}", plugin_words(plugin)),
            ),
            None => phrase("Adds", "add", "a permission"),
        }
    }
}

/// `any` for the target `*`, else what `otherwise` says.
fn star_or(t: &str, any: &str, otherwise: impl FnOnce() -> String) -> String {
    if t == "*" {
        any.to_owned()
    } else {
        otherwise()
    }
}

fn program_object(t: &str, glob: bool) -> String {
    match (t, glob) {
        ("*", _) => "any program as you".to_owned(),
        (_, true) => format!("any program matching `{t}` as you"),
        _ => format!("`{t}` as you"),
    }
}

fn secret_object(t: &str) -> String {
    if t == "git/token" {
        "your Git token".to_owned()
    } else {
        format!("the secret `{t}`")
    }
}

/// "your Google account `me@gmail.com`", "one of your Google accounts", "any of your Google
/// accounts": the provider's name from the catalogue, its id when the catalogue lacks it.
fn account_object(item: &Item) -> String {
    let Some((id, key)) = item.account_parts() else {
        return format!("`{}`", item.target());
    };
    if id == "*" {
        return match key {
            None | Some("*") => "any of your connected accounts".to_owned(),
            Some(k) => format!("any connected account matching `{k}`"),
        };
    }
    let name = crate::accounts::provider(id).map_or(id, |p| p.name);
    match key {
        None => format!("one of your {name} accounts"),
        Some("*") => format!("any of your {name} accounts"),
        Some(k) if k.contains('*') => format!("any {name} account matching `{k}`"),
        Some(k) => format!("your {name} account `{k}`"),
    }
}

fn tool_object(t: &str, glob: bool) -> String {
    match t.strip_suffix(".*") {
        _ if t == "*" => "any tool".to_owned(),
        Some(plugin) if !plugin.contains('*') => format!("any `{plugin}` tool"),
        _ if glob => format!("any tool matching `{t}`"),
        _ => format!("the tool `{t}`"),
    }
}

fn workspace_object(t: &str, glob: bool) -> String {
    if t == "*" {
        "any workspace".to_owned()
    } else if glob {
        format!("any workspace matching `{t}`")
    } else {
        format!("`{t}`")
    }
}

fn named(verb: &str, bare: &str, noun: &str, t: &str) -> Phrase {
    phrase(
        verb,
        bare,
        if t == "*" {
            format!("any {noun}")
        } else if t.contains('*') {
            format!("any {noun} matching `{t}`")
        } else {
            format!("the {noun} `{t}`")
        },
    )
}

fn plugin_words(plugin: &str) -> String {
    match plugin {
        "*" => "any plugin".to_owned(),
        "papote" => "Papote".to_owned(),
        p if p.contains('*') => format!("plugins matching `{p}`"),
        p => format!("`{p}`"),
    }
}

fn capability(t: &str) -> Phrase {
    match t {
        "capture.window" => phrase("Captures", "capture", "Papote's window"),
        "capture.screen" => phrase("Reads", "read", "what is on your screen"),
        "clipboard.write" => phrase("Writes", "write", "to your clipboard"),
        "globalKey" => phrase("Takes", "take", "a key from every program"),
        "browser" => phrase("Opens", "open", "pages in Papote's browser"),
        "browser.person" => phrase("Drives", "drive", "your own browser page"),
        "terminal" => phrase("Opens", "open", "terminals as you"),
        "terminal.person" => phrase("Types", "type", "into your terminals as you"),
        "run" => phrase("Runs", "run", "your scripts as you"),
        "run.person" => phrase("Starts and stops", "start and stop", "any run as you"),
        "automation" => phrase(
            "Runs",
            "run",
            "agents on their own, on a schedule, paid from your providers",
        ),
        "reveal" => phrase("Shows", "show", "folders in your file manager"),
        "conversations.read" => phrase(
            "Sees",
            "see",
            "this workspace's conversations, never what is said in them",
        ),
        "pairing" => phrase(
            "Shows",
            "show",
            "the key a phone signs in with, and opens your computer to your network for it",
        ),
        other => phrase("Uses", "use", format!("the capability `{other}`")),
    }
}

fn agent_call(t: &str) -> Phrase {
    let agent_of = |a: &str| {
        if a == "*" {
            "any agent".to_owned()
        } else if a.contains('*') {
            format!("agents matching `{a}`")
        } else {
            a.to_owned()
        }
    };
    match t.split_once(':') {
        Some(("handoff", a)) => phrase(
            "Hands",
            "hand",
            format!("the conversation to {}", agent_of(a)),
        ),
        Some(("nested", a)) => phrase("Calls", "call", format!("{} nested", agent_of(a))),
        Some(("start", a)) => phrase(
            "Starts",
            "start",
            format!("a conversation running {}", agent_of(a)),
        ),
        Some((_, a)) => phrase(
            "Calls",
            "call",
            format!("{}, nested, by handoff or started", agent_of(a)),
        ),
        None => phrase("Calls", "call", "any agent, nested, by handoff or started"),
    }
}

/// What an act on a conversation the caller started says: "Sends a message to a conversation
/// the agent started"; a glob says it covers any such act.
fn child_phrase(t: &str) -> Phrase {
    const OF: &str = "a conversation the agent started";
    let (verb, bare, object) = match t {
        "start" => (
            "Starts",
            "start",
            "a conversation in the background".to_owned(),
        ),
        "send" => ("Sends", "send", format!("a message to {OF}")),
        "stop" => ("Stops", "stop", OF.to_owned()),
        "close" => ("Closes", "close", OF.to_owned()),
        "wait" => ("Waits", "wait", format!("for {OF}")),
        "*" => ("Acts", "act", format!("on {OF}, whatever the act")),
        other => (
            "Acts",
            "act",
            format!("on {OF}, for acts matching `{other}`"),
        ),
    };
    phrase(verb, bare, object)
}

/// "in `.papote/runner`", "anywhere in the workspace"…
fn place(target: &str) -> String {
    if let Some(base) = target.strip_suffix("/**") {
        if base.contains('*') {
            return format!("anywhere in folders matching `{base}`");
        }
        return if base.is_empty() {
            "anywhere on this computer".to_owned()
        } else {
            format!("anywhere in {}", folder(base))
        };
    }
    if target.contains('*') {
        return format!("in any folder matching `{target}`");
    }
    format!("in {}", folder(target))
}

fn folder(path: &str) -> String {
    let Some(var) = PATH_VARIABLES.iter().find(|v| {
        path.strip_prefix(**v)
            .is_some_and(|r| r.is_empty() || r.starts_with('/'))
    }) else {
        return format!("`{path}`");
    };
    let rest = path[var.len()..].trim_start_matches('/');
    let home = match *var {
        "${workspace}" => "the workspace",
        "${home}" => "your home folder",
        "${cache}" => "Papote's cache",
        _ => "Papote's data",
    };
    match (rest.is_empty(), *var == "${workspace}") {
        (true, _) => home.to_owned(),
        (false, true) => format!("`{rest}`"),
        (false, false) => format!("`{rest}` of {home}"),
    }
}

/// "crates.io", "any github.com host", "any localhost port". The scheme is left out only for
/// `https`, and for `http` on this computer (`localhost`, a loopback address): plain HTTP to
/// another host must not read as the encrypted origin on the card where the person decides.
fn origin_words(target: &str) -> String {
    let Ok(o) = parse_origin(target) else {
        return format!("`{target}`");
    };
    let silent = o.scheme == "https" || (o.scheme == "http" && is_loopback(&o.host));
    let scheme = if silent {
        String::new()
    } else {
        format!("{}://", o.scheme)
    };
    if o.port.as_deref() == Some("*") && !o.host.contains('*') {
        return format!("any {scheme}{} port", o.host);
    }
    if let (Some(rest), None) = (o.host.strip_prefix("*."), &o.port)
        && !rest.contains('*')
    {
        return format!("any {scheme}{rest} host");
    }
    if o.host.contains('*') || o.port.as_deref().is_some_and(|p| p.contains('*')) {
        return format!("anything matching `{target}`");
    }
    match o.port {
        Some(p) => format!("{scheme}{}:{p}", o.host),
        None => format!("{scheme}{}", o.host),
    }
}

/// Whether `host` (lower case, an IPv6 address in brackets) is this computer.
fn is_loopback(host: &str) -> bool {
    host == "localhost"
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}
