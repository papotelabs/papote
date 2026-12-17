//! The `permission-refused` card (wiki: Core tools and cards › `permission-refused`; Plugin
//! sandbox › Refusals and the card): what the core reads of a runner's refusal report, the
//! card's data, the person's answer and what each answer changes.
//!
//! Only a refusal a grant would cure raises a card: the runner marks those
//! ([`Activity::not_granted`]): a host, socket address, program or own secret outside the
//! grant, or a write in a folder granted read-only. An internal address, a bad `cwd`, another
//! plugin's secret or a folded summary of file uses is only logged.
//!
//! Pure: the engine raises and answers the card ([`crate::engine`]), the gateway writes an
//! **Always allow** into the grant, the host applies it ([`super::live_grant`]).

use super::activity::{Activity, ActivityInterface, ActivityOutcome, FileAccess};
use super::large::{LargePermission, classify_program};
use super::names::{GrantOwner, check_entry_id};
use super::permissions::{
    Permissions, SecretDecl, check_network, check_path, is_loopback_name, parse_program,
};
use crate::permission_items::{Item, Kind};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `scheme://host:*` for a refused `scheme://host:port` whose host is the local machine: the
/// ports a program's own test servers take change at every run, so the core's **Always allow**
/// (an allow row in the level) and **Allow once** cover them all (wiki: Core tools and cards ›
/// The command tool). `None` for any other host.
fn any_loopback_port(target: &str) -> Option<String> {
    let (scheme, rest) = target.split_once("://")?;
    let host = rest.rsplit_once(':').map_or(rest, |(host, _)| host);
    is_loopback_name(host).then(|| format!("{scheme}://{host}:*"))
}

/// What kind of thing was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum RefusedResource {
    /// A file or folder: a write in a folder granted read-only.
    File,
    /// A program not granted.
    Program,
    /// A host (`https://`, `http://`) or socket address (`tcp://`) not granted.
    Network,
    /// One of the plugin's own secrets it did not declare.
    Secret,
}

impl RefusedResource {
    /// The word the texts use: `file`, `program`, `network`, `secret`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Program => "program",
            Self::Network => "network",
            Self::Secret => "secret",
        }
    }
}

/// One refusal a grant would cure: who, what and how, as the card and the notification say it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Refusal {
    /// The plugin refused, or `papote` for a host refused to the core's command tool
    /// (`papote.run_trimmed`), whose **Always allow** and **Never** write the workspace's
    /// approval level and Always deny list: Papote keeps no grant of its own.
    pub plugin: GrantOwner,
    /// What kind of thing.
    pub resource: RefusedResource,
    /// A file's host path, a program's name, `https://host[:port]`, `http://host[:port]` or
    /// `tcp://host:port`, or `secret:<plugin id>/<secret id>`.
    pub target: String,
    /// For a file: `read` or `write`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub access: Option<FileAccess>,
}

impl Refusal {
    /// The refusal `activity` reports, when it is one a grant would cure (`notGranted`, outcome
    /// `refused`) and its target reads as an entry a grant can hold; `None` otherwise (the
    /// proxy's reports, which do not say whether a host was reached over HTTP or SOCKS, are
    /// never one: a refusal of the core's command tool reaches the engine from the command's
    /// own credential instead, already written as a grant entry). The core's own activities
    /// never raise a card here either: the engine raises those itself.
    pub fn of(activity: &Activity) -> Option<Self> {
        if activity.plugin.is_core() {
            return None;
        }
        if activity.outcome != ActivityOutcome::Refused || !activity.not_granted {
            return None;
        }
        let target = &activity.target;
        let (resource, target, access) = match activity.interface {
            ActivityInterface::Http => (RefusedResource::Network, http_grant(target)?, None),
            // Lowercase, as the grant's hosts are: `GitHub.com:22` is cured by `tcp://github.com:22`.
            ActivityInterface::Sockets => (
                RefusedResource::Network,
                format!("tcp://{}", target.to_ascii_lowercase()),
                None,
            ),
            ActivityInterface::Process => (RefusedResource::Program, target.clone(), None),
            ActivityInterface::Secrets => {
                let id = secret_id(target, &activity.plugin)?;
                let reference = format!("secret:{}/{id}", activity.plugin);
                (RefusedResource::Secret, reference, None)
            }
            ActivityInterface::Filesystem => {
                (RefusedResource::File, target.clone(), activity.access)
            }
            // Proxy, Grant, Mcp, Conversation, Confirm: nothing a grant could cure.
            _ => return None,
        };
        let refusal = Self {
            plugin: activity.plugin.clone(),
            resource,
            target,
            access,
        };
        // Only what an **Always allow** could write raises a card.
        refusal.addition().ok()?;
        Some(refusal)
    }

    /// The refusal that stands for a plugin's access `act`, the one a runner held for the
    /// approval level ([`crate::plugin::grant_desk`]): a host, a program or one of its secrets.
    /// `None` for what no card of this kind can ask (a file: its grant applies only at the
    /// plugin's next start, so the runner never holds it).
    pub fn of_act(plugin: &GrantOwner, act: &Item) -> Option<Self> {
        let target = act.target();
        let (resource, target) = match act.kind() {
            Kind::Network => (RefusedResource::Network, target.to_owned()),
            Kind::Program => (RefusedResource::Program, target.to_owned()),
            Kind::Secret => (RefusedResource::Secret, format!("secret:{target}")),
            _ => return None,
        };
        let refusal = Self {
            plugin: plugin.clone(),
            resource,
            target,
            access: None,
        };
        refusal.addition().ok()?;
        Some(refusal)
    }

    /// The item this refusal is about: what **Always allow** adds to Granted and **Never** adds
    /// to Blocked. `None` for a file, which has no item of its own here.
    pub fn item(&self) -> Option<Item> {
        let text = match self.resource {
            RefusedResource::Network => format!("network:{}", self.target),
            RefusedResource::Program => format!("program:{}", self.target),
            RefusedResource::Secret => format!("secret:{}", self.target.strip_prefix("secret:")?),
            RefusedResource::File => return None,
        };
        Item::parse(&text).ok()
    }

    /// What **Always allow** adds to the grant, checked as the manifest reader checks it.
    pub fn addition(&self) -> Result<Addition, String> {
        match self.resource {
            RefusedResource::Network => {
                check_network(&self.target)?;
                if self.plugin.is_core()
                    && let Some(any) = any_loopback_port(&self.target)
                {
                    return Ok(Addition::Network(any));
                }
                Ok(Addition::Network(self.target.clone()))
            }
            RefusedResource::Program => {
                let program = parse_program(&self.target)?;
                if program.constraint.is_some() {
                    return Err(format!("{:?} is not a bare program name", self.target));
                }
                Ok(Addition::Program(program.name))
            }
            RefusedResource::Secret => {
                let id = secret_id(&self.target, &self.plugin)
                    .ok_or_else(|| format!("{:?} is not one of its secrets", self.target))?;
                Ok(Addition::Secret(id))
            }
            RefusedResource::File => {
                let folder = folder_of(&self.target)
                    .ok_or_else(|| format!("{:?} has no folder to grant", self.target))?;
                check_path("permissions.files", &folder)?;
                // A file refusal is a write in a folder granted read-only: one that does not say
                // which would grant a read root the plugin already has, and call it allowed.
                let access = self.access.ok_or_else(|| {
                    format!("{:?} does not say whether it read or wrote", self.target)
                })?;
                Ok(Addition::Files { folder, access })
            }
        }
    }

    /// The card's plain text: `<plugin> was refused <resource> <target>.`
    pub fn fallback(&self) -> String {
        format!(
            "{} was refused {} {}.",
            self.plugin,
            self.resource.as_str(),
            self.target
        )
    }

    /// The tool call's error result: the turn does not wait for the card.
    pub fn tool_result(&self) -> String {
        format!(
            "refused by the sandbox: {} {}. The person has been asked; retry only if you are \
             told it is allowed.",
            self.resource.as_str(),
            self.target
        )
    }

    /// Whether the card offers **Allow once**: not for a file, whose grant applies only at the
    /// plugin's next start (the component's folders are fixed when it is instantiated).
    pub fn offers_allow_once(&self) -> bool {
        self.resource != RefusedResource::File
    }
}

/// `https://host:443/path?query` (as the runner reports a request) as the grant that allows it:
/// `https://host`, the port written only when it is not the scheme's default. Lowercase.
fn http_grant(target: &str) -> Option<String> {
    let (scheme, rest, default) = if let Some(rest) = target.strip_prefix("https://") {
        ("https", rest, 443)
    } else if let Some(rest) = target.strip_prefix("http://") {
        ("http", rest, 80)
    } else {
        return None;
    };
    // The authority ends at the path, the query or the fragment, whichever comes first.
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(rest)
        .to_ascii_lowercase();
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host.to_owned(), port.parse::<u16>().ok()?),
        None => (authority.clone(), default),
    };
    Some(if port == default {
        format!("{scheme}://{host}")
    } else {
        format!("{scheme}://{host}:{port}")
    })
}

/// The bare id of a secret of `plugin` named by `target`: a bare id, or a reference
/// `secret:<plugin>/<id>` to one of its own. `None` for another plugin's, or a malformed one.
fn secret_id(target: &str, plugin: &GrantOwner) -> Option<String> {
    let id = match target.strip_prefix("secret:") {
        Some(rest) => {
            let (owner, id) = rest.split_once('/')?;
            if owner != plugin.as_str() {
                return None;
            }
            id
        }
        None => target,
    };
    check_entry_id(id).ok()?;
    Some(id.to_owned())
}

/// The folder holding `path` (a host path), written as a grant writes a literal root: forward
/// slashes, no trailing one. `None` for a path with no parent.
fn folder_of(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let path = path.trim_end_matches('/');
    let (folder, name) = path.rsplit_once('/')?;
    if name.is_empty() || folder.is_empty() || folder.ends_with(':') {
        return None;
    }
    Some(folder.to_owned())
}

/// What an **Always allow** adds to a grant, or what an **Allow once** lends for a turn.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Addition {
    /// A `files.read` or `files.write` root: the folder of the refused file.
    Files {
        /// The folder, as a literal absolute root.
        folder: String,
        /// `files.read` or `files.write`.
        access: FileAccess,
    },
    /// A `programs.always` name.
    Program(String),
    /// A `network` entry.
    Network(String),
    /// A declared secret, by bare id.
    Secret(String),
}

/// The description a secret declared by **Always allow** gets (the manifest did not declare it).
pub const ALLOWED_SECRET: &str = "Allowed by the person after a refusal.";

impl Addition {
    /// Adds itself to `permissions` unless it is there already; the result is checked as the
    /// manifest reader checks a manifest's. Returns whether anything changed.
    pub fn add_to(&self, permissions: &mut Permissions) -> Result<bool, String> {
        fn push(list: &mut Vec<String>, entry: &str) -> bool {
            let new = !list.iter().any(|e| e == entry);
            if new {
                list.push(entry.to_owned());
            }
            new
        }
        let mut next = permissions.clone();
        let changed = match self {
            Addition::Files { folder, access } => match access {
                FileAccess::Read => push(&mut next.files.read, folder),
                FileAccess::Write => push(&mut next.files.write, folder),
            },
            Addition::Network(entry) => push(&mut next.network, entry),
            Addition::Program(name) => {
                let granted = next
                    .programs
                    .always
                    .iter()
                    .chain(&next.programs.detect)
                    .any(|p| parse_program(p).is_ok_and(|p| &p.name == name));
                if !granted {
                    next.programs.always.push(name.clone());
                }
                !granted
            }
            Addition::Secret(id) => {
                let new = !next.secrets.iter().any(|s| &s.id == id);
                if new {
                    next.secrets.push(SecretDecl {
                        id: id.clone(),
                        label: id.clone(),
                        description: ALLOWED_SECRET.to_owned(),
                    });
                }
                new
            }
        };
        next.validate()?;
        *permissions = next;
        Ok(changed)
    }
}

/// `permission-refused` data, written once when the card is raised.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PermissionRefusedData {
    /// What was refused: `plugin`, `resource`, `target`, `access`.
    #[serde(flatten)]
    #[ts(flatten)]
    pub refusal: Refusal,
    /// The tool call that hit it (dotted, `git.status`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tool: Option<String>,
    /// Whether **Allow once** is offered: `false` for a file, whose grant applies only at the
    /// plugin's next start. The card always offers **Always allow** and **Keep refused**.
    pub allow_once: bool,
    /// For a program, its class on the large list (`any-code` for `bash`, `node`…), so the
    /// card can say what **Always allow** gives; absent for an ordinary program and for every
    /// other resource. Computed from the program's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub large: Option<LargePermission>,
    /// Whether the plugin's call is waiting for the answer (a runner held an access its
    /// permissions do not list, [`crate::plugin::grant_desk`]): the answer lets that access go
    /// on or refuses it, and the call has not failed. Absent on a card raised after a call
    /// that failed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub waiting: bool,
    /// The refused item's size in the Risk sizes table, so the card says how much **Always
    /// allow** gives away; absent on a card raised before sizes existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<crate::permission_items::Size>,
}

impl PermissionRefusedData {
    /// The card for `refusal`, hit by the call of `tool`.
    pub fn new(refusal: Refusal, tool: Option<String>) -> Self {
        let large = match refusal.resource {
            RefusedResource::Program => classify_program(&refusal.target),
            _ => None,
        };
        Self {
            allow_once: refusal.offers_allow_once(),
            refusal,
            tool,
            large,
            waiting: false,
            size: None,
        }
    }

    /// This card with the refused item's size.
    pub fn sized(mut self, size: crate::permission_items::Size) -> Self {
        self.size = Some(size);
        self
    }

    /// This card, for a call that waits for its answer.
    pub fn while_waiting(mut self) -> Self {
        self.waiting = true;
        self
    }
}

/// The person's button on a `permission-refused` card, sent with `card.answer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PermissionChoice {
    /// **Allow once**: for the rest of the card's turn. Refused for a file card and once the
    /// turn has ended.
    AllowOnce,
    /// **Always allow**: added to the plugin's grant in this workspace.
    AlwaysAllow,
    /// **Keep refused**: nothing changes.
    KeepRefused,
    /// **Never**: added to the plugin's Blocked list in this workspace, so what it covers is
    /// refused at once, with no card, until the person unblocks it.
    Never,
    /// **Reload**, after **Always allow** on a file card: restarts the plugin in the card's
    /// workspace so the new folder applies.
    Reload,
}

/// What the person chose, as the outcome records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum RefusedChoice {
    /// **Allow once**.
    AllowedOnce,
    /// **Always allow**.
    AllowedAlways,
    /// **Keep refused**.
    Refused,
    /// **Never**: blocked.
    Blocked,
}

/// Where the **Reload** a file grant needs stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ReloadState {
    /// The grant applies at the plugin's next start: the card offers **Reload**.
    Pending,
    /// The person pressed **Reload**: the plugin was restarted.
    Done,
}

/// `permission-refused` outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PermissionRefusedOutcome {
    /// The button.
    pub choice: RefusedChoice,
    /// Only after **Always allow** on a file card: `pending` until **Reload**, then `done`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reload: Option<ReloadState>,
}

/// The note the model's next step gets after the answer. A file grant applies only once the
/// plugin restarts, so **Always allow** on a file says so; the other resources apply at once.
pub fn note(choice: RefusedChoice, resource: RefusedResource, target: &str) -> String {
    match choice {
        RefusedChoice::AllowedOnce => {
            format!("Allowed once for this turn: {target}. You may retry.")
        }
        RefusedChoice::AllowedAlways if resource == RefusedResource::File => {
            format!("Allowed always: {target}. It applies once the person reloads the plugin.")
        }
        RefusedChoice::AllowedAlways => format!("Allowed always: {target}."),
        RefusedChoice::Refused => "Kept refused.".to_owned(),
        RefusedChoice::Blocked => {
            format!("Blocked: {target}. The person said never: it is refused at once from now on.")
        }
    }
}

/// The note the model's next step gets after **Reload** on a file card: the grant now applies.
pub fn reloaded_note(plugin: &GrantOwner, target: &str) -> String {
    format!("The person reloaded {plugin}: {target} is now allowed. You may retry.")
}

#[cfg(test)]
#[path = "refused_tests.rs"]
mod tests;
