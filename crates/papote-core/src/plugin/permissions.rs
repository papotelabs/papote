//! The manifest's `permissions` block (wiki: Plugin manifest, 7. Permissions).
//!
//! Parsed and validated here; enforced outside the core: the sandbox launcher turns it into
//! the runner's grant ([`super::sandbox`]) and the network proxy holds each run to its
//! `network` entries. The add card lists it.

use super::host::{HostCapability, check_host_list};
use super::names::check_secret_id;
use super::root_paths::{PATH_VARIABLES, variable_of};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// Everything a plugin may touch, all granted when it is added.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "PluginPermissions")]
pub struct Permissions {
    /// Files it reads, writes, and uses as caches.
    #[serde(default)]
    pub files: FilePermissions,
    /// Programs it runs.
    #[serde(default)]
    pub programs: ProgramPermissions,
    /// `https://host`, `http://host` or `tcp://host:port`.
    #[serde(default)]
    pub network: Vec<String>,
    /// Origins allowed in sandboxed iframes (`http://localhost:*`).
    #[serde(default)]
    pub embed: Vec<String>,
    /// Secrets it declares; the core gives them at call time.
    #[serde(default)]
    pub secrets: Vec<SecretDecl>,
    /// What its views may ask the shell and the desktop app to do (`capture.window`,
    /// `capture.screen`, `clipboard.write`, `globalKey`): enforced by them, not the runner
    /// ([`super::host`]). An unknown value refuses the manifest; absent from a grant recorded
    /// before it existed (read as none).
    #[serde(default)]
    pub host: Vec<HostCapability>,
}

/// `permissions.files`: lists of paths, starting with a path variable or absolute.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct FilePermissions {
    /// Read access.
    #[serde(default)]
    pub read: Vec<String>,
    /// Read and write access.
    #[serde(default)]
    pub write: Vec<String>,
    /// Caches and config folders of the programs it runs.
    #[serde(default)]
    pub cache: Vec<String>,
}

impl FilePermissions {
    /// Whether a root, of any access, is the workspace's folder or lies in it
    /// (`${workspace}`, `${workspace}/out`): such a plugin's pre-opens change with the folder,
    /// so a folder change restarts it; any other plugin is left running.
    pub fn names_workspace(&self) -> bool {
        self.read
            .iter()
            .chain(&self.write)
            .chain(&self.cache)
            .any(|root| variable_of(root).is_some_and(|(v, _)| v == "${workspace}"))
    }
}

/// `permissions.programs`: `"git>=2.40"`-style entries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ProgramPermissions {
    /// Needed in every workspace.
    #[serde(default)]
    pub always: Vec<String>,
    /// May be used, granted when the workspace uses them.
    #[serde(default)]
    pub detect: Vec<String>,
    /// The person's own tool folders a program is given, by program name
    /// (`{ "cargo": ["RUSTUP_HOME", "CARGO_HOME"] }`): its runs get these variables set to the
    /// person's folders, instead of finding nothing in their own home (wiki: Rust plugin, The
    /// home folder). Only the program gets them, never the component; the add card lists them
    /// as large. Absent from a grant recorded before it existed (read as none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub homes: Option<BTreeMap<String, Vec<ToolHome>>>,
}

impl ProgramPermissions {
    /// The tool folders the program `name` is given; none when it has none.
    pub fn homes_of(&self, name: &str) -> &[ToolHome] {
        match self.homes.as_ref().and_then(|homes| homes.get(name)) {
            Some(list) => list,
            None => &[],
        }
    }
}

/// A tool's folder of the person's that a program may be given, by the variable that names it.
/// A closed list: each is known to the core, which resolves it and says it on the add card, so
/// a plugin cannot hand a program an arbitrary folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ToolHome {
    /// rustup's toolchains and settings: `~/.rustup` unless the person set `RUSTUP_HOME`.
    #[serde(rename = "RUSTUP_HOME")]
    RustupHome,
    /// Cargo's registry, git checkouts, installed binaries and configuration: `~/.cargo` unless
    /// the person set `CARGO_HOME`.
    #[serde(rename = "CARGO_HOME")]
    CargoHome,
}

impl ToolHome {
    /// Every tool folder the core knows.
    pub const ALL: [ToolHome; 2] = [ToolHome::RustupHome, ToolHome::CargoHome];

    /// The variable the program reads it from.
    pub fn variable(self) -> &'static str {
        match self {
            Self::RustupHome => "RUSTUP_HOME",
            Self::CargoHome => "CARGO_HOME",
        }
    }

    /// Its folder in the person's home when they did not set the variable.
    pub fn default_folder(self) -> &'static str {
        match self {
            Self::RustupHome => ".rustup",
            Self::CargoHome => ".cargo",
        }
    }
}

/// A declared secret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SecretDecl {
    /// Bare id ([`check_secret_id`]: camelCase allowed, unique by case within the plugin);
    /// referred to as `secret:<plugin>/<id>`, and the key of its `"type": "secret"` setting.
    pub id: String,
    /// Shown on the add card.
    pub label: String,
    /// Why it is needed.
    pub description: String,
}

/// A program and its optional version constraint, from `"node>=22.6"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramRequirement {
    /// The program's name on the `PATH`.
    pub name: String,
    /// `>=22.6`, kept as written; `None` for any version.
    pub constraint: Option<String>,
}

/// Reads `"name[op version]"`; `op` is one of `>=`, `<=`, `>`, `<`, `=`.
pub fn parse_program(text: &str) -> Result<ProgramRequirement, String> {
    let split = text.find(['<', '>', '=']).unwrap_or(text.len());
    let (name, constraint) = text.split_at(split);
    // A name of dots only (`.`, `..`) is a path component, not a program on the `PATH`.
    let name_ok = !name.is_empty()
        && !name.chars().all(|c| c == '.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'));
    if !name_ok {
        return Err(format!("program {text:?}: bad program name"));
    }
    if constraint.is_empty() {
        return Ok(ProgramRequirement {
            name: name.to_owned(),
            constraint: None,
        });
    }
    let version = [">=", "<=", ">", "<", "="]
        .iter()
        .find_map(|op| constraint.strip_prefix(op))
        .unwrap_or("");
    let parts: Vec<&str> = version.split('.').collect();
    let version_ok = (1..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    if !version_ok {
        return Err(format!(
            "program {text:?}: the version must read like >=1.2.3"
        ));
    }
    Ok(ProgramRequirement {
        name: name.to_owned(),
        constraint: Some(constraint.to_owned()),
    })
}

pub(super) fn check_path(field: &str, path: &str) -> Result<(), String> {
    // The variable is a whole folder: `${workspace}-other` would name a sibling of it.
    let known = variable_of(path).is_some();
    // `/x`, or a drive and a slash (`C:/x`); not `//server` or `/\server`, which Windows reads
    // as a UNC path. Whether the root is absolute on the host OS is checked again at start.
    let unc = path.starts_with("//") || path.starts_with("/\\");
    let drive = path.get(1..3) == Some(":/") && path.starts_with(|c: char| c.is_ascii_alphabetic());
    let absolute = !unc && (path.starts_with('/') || drive);
    if path.contains("${") && !known {
        return Err(format!(
            "{field}: {path:?} uses an unknown variable (known: {})",
            PATH_VARIABLES.join(", ")
        ));
    }
    if !known && !absolute {
        return Err(format!(
            "{field}: {path:?} must start with a path variable or be absolute"
        ));
    }
    if path.split(['/', '\\']).any(|s| s == "..") {
        return Err(format!("{field}: {path:?} must not contain '..'"));
    }
    // The folders after the variable or the drive: joined onto a Windows folder, `C:` would
    // replace it, and `NUL` names a device.
    let rest = if known {
        path.split_once(['/', '\\']).map_or("", |(_, rest)| rest)
    } else if drive {
        &path[2..]
    } else {
        path
    };
    if let Some(bad) = rest.split(['/', '\\']).find(|s| !plain_segment(s)) {
        return Err(format!(
            "{field}: {path:?} has a folder name a file system would misread: {bad:?}"
        ));
    }
    Ok(())
}

/// The OS family a root is judged for. Passed in rather than read inside, so the judgement is
/// testable for either; [`HostOs::current`] is this build's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    /// Absolute paths need a drive (`C:/x`); `/x` is relative to the current drive.
    Windows,
    /// macOS and Linux: absolute paths start with `/`; `C:/x` is a relative path.
    Unix,
}

impl HostOs {
    /// The OS this build runs on.
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }

    /// The other family: a manifest is written once for both, so its paths may be either's.
    pub fn other(self) -> Self {
        match self {
            Self::Windows => Self::Unix,
            Self::Unix => Self::Windows,
        }
    }
}

impl std::fmt::Display for HostOs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Windows => "Windows",
            Self::Unix => "macOS or Linux",
        })
    }
}

/// Whether a checked `files.*` root can be absolute on `os`: a path variable always is; a
/// literal needs a drive on Windows and a leading `/` elsewhere.
pub(super) fn root_usable_on(root: &str, os: HostOs) -> bool {
    if variable_of(root).is_some() {
        return true;
    }
    let drive = root.get(1..3) == Some(":/") && root.starts_with(|c: char| c.is_ascii_alphabetic());
    match os {
        HostOs::Windows => drive,
        HostOs::Unix => root.starts_with('/'),
    }
}

/// Windows device names, which name a device in any folder and with any extension (the
/// superscript digits `¹²³` count as digits there).
const DEVICE_NAMES: [&str; 31] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9", "com¹", "com²",
    "com³", "lpt¹", "lpt²", "lpt³", "conin$", "conout$", "clock$",
];

/// A folder name every supported OS reads as just that folder: none of Windows' reserved
/// characters (`:` makes a drive or a stream, `?` a verbatim path), no control character, and
/// not a device name, nor ending in `.` or a space, which Win32 drops (`out.` is `out`, so
/// two roots written apart would name one folder). Empty and `.` parts are allowed: they add
/// nothing.
fn plain_segment(segment: &str) -> bool {
    if !matches!(segment, "" | ".") && segment.ends_with(['.', ' ']) {
        return false;
    }
    let reserved = segment
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'));
    let stem = segment.split('.').next().unwrap_or_default().trim_end();
    let device = DEVICE_NAMES.iter().any(|d| stem.eq_ignore_ascii_case(d));
    !reserved && !device
}

/// `host` or `host:port`; lowercase letters, digits, `-`, `.`.
fn check_host(text: &str, port_required: bool) -> bool {
    let (host, port) = match text.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (text, None),
    };
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.');
    let port_ok = match port {
        Some(p) => p.parse::<u16>().is_ok_and(|n| n > 0),
        None => !port_required,
    };
    host_ok && port_ok
}

/// Checks one network entry: `https://host[:port]`, `http://host[:port]` or `tcp://host:port`,
/// as a plugin's `permissions.network` and the core's command grant hold them; one with a `*`
/// is a wildcard `http(s)://*.<domain>[:port]` ([`super::host_pattern`]).
pub fn check_network(grant: &str) -> Result<(), String> {
    if let Some(checked) = super::host_pattern::check_wildcard_entry(grant) {
        return checked;
    }
    let ok = if let Some(rest) = grant.strip_prefix("https://") {
        check_host(rest, false)
    } else if let Some(rest) = grant.strip_prefix("http://") {
        check_host(rest, false)
    } else if let Some(rest) = grant.strip_prefix("tcp://") {
        check_host(rest, true)
    } else {
        false
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "permissions.network: {grant:?} must be https://host, http://host or tcp://host:port"
        ))
    }
}

/// Whether `host` names the local machine as an entry writes it: `localhost`, `127.0.0.1` or
/// `[::1]` (bracketed, never bare), the only hosts an entry may give every port to.
pub fn is_loopback_name(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Checks one network entry of the core's command grant: [`check_network`]'s entries, and
/// `scheme://host:*` (every port) for a loopback host only (`https://127.0.0.1:*`,
/// `http://[::1]:*`, `tcp://localhost:*`), and `[::1]` itself. A program run by the command tool
/// starts test servers on random loopback ports; a plugin's manifest never gets this form.
pub fn check_core_network(grant: &str) -> Result<(), String> {
    let wildcard = grant.strip_suffix(":*").and_then(|rest| {
        ["https://", "http://", "tcp://"]
            .iter()
            .find_map(|scheme| rest.strip_prefix(scheme))
    });
    match wildcard {
        Some(host) if is_loopback_name(host) => Ok(()),
        Some(_) => Err(format!(
            "network: {grant:?}: every port is granted for localhost, 127.0.0.1 and [::1] only"
        )),
        None if super::loopback::is_loopback_v6(grant) => Ok(()),
        None => check_network(grant),
    }
}

/// Checks one origin of `permissions.embed` (or a key of the manifest's `frames`):
/// `http(s)://host[:port]`, or `http(s)://host:*` for every port.
pub(crate) fn check_origin(origin: &str) -> Result<(), String> {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    let ok = rest.is_some_and(|r| match r.strip_suffix(":*") {
        Some(host) => check_host(host, false),
        None => check_host(r, false),
    });
    if ok {
        Ok(())
    } else {
        Err(format!(
            "permissions.embed: {origin:?} must be an origin like http://localhost:*"
        ))
    }
}

impl FilePermissions {
    /// Each path's syntax: absolute, or under a root variable, and never climbing out.
    fn validate(&self) -> Result<(), String> {
        let lists = [
            ("permissions.files.read", &self.read),
            ("permissions.files.write", &self.write),
            ("permissions.files.cache", &self.cache),
        ];
        lists
            .into_iter()
            .flat_map(|(field, list)| list.iter().map(move |path| (field, path)))
            .try_for_each(|(field, path)| check_path(field, path))
    }
}

impl ProgramPermissions {
    /// Each program parses, and each `homes` entry names one of them and at least a folder.
    fn validate(&self) -> Result<(), String> {
        let names = self
            .always
            .iter()
            .chain(&self.detect)
            .map(|p| parse_program(p).map(|p| p.name))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("permissions.programs: {e}"))?;
        for (program, homes) in self.homes.iter().flatten() {
            if !names.contains(program) {
                return Err(format!(
                    "permissions.programs.homes: {program:?} is not a program of always or detect"
                ));
            }
            if homes.is_empty() {
                return Err(format!(
                    "permissions.programs.homes: {program:?} names no folder"
                ));
            }
        }
        Ok(())
    }
}

/// Each secret: a secret id ([`check_secret_id`]), a label, and declared once,
/// two ids differing only by case counting as one (`token` and `Token` would read alike to the
/// person on the add card and the settings page).
fn check_secrets(secrets: &[SecretDecl]) -> Result<(), String> {
    let mut seen = std::collections::BTreeMap::new();
    for s in secrets {
        check_secret_id(&s.id).map_err(|e| format!("permissions.secrets: {e}"))?;
        if s.label.trim().is_empty() {
            return Err(format!("permissions.secrets: {:?} needs a label", s.id));
        }
        if let Some(first) = seen.insert(s.id.to_ascii_lowercase(), s.id.as_str()) {
            return Err(if first == s.id {
                format!("permissions.secrets: {:?} is declared twice", s.id)
            } else {
                format!(
                    "permissions.secrets: {first:?} and {:?} differ only by case; declare one",
                    s.id
                )
            });
        }
    }
    Ok(())
}

impl Permissions {
    /// Checks every entry's syntax; returns the first fault.
    pub fn validate(&self) -> Result<(), String> {
        self.files.validate()?;
        self.programs.validate()?;
        self.network.iter().try_for_each(|g| check_network(g))?;
        self.embed.iter().try_for_each(|o| check_origin(o))?;
        check_secrets(&self.secrets)?;
        check_host_list(&self.host)?;
        Ok(())
    }

    /// The programs needed in every workspace, parsed. Call after [`Permissions::validate`].
    pub fn programs_always(&self) -> Vec<ProgramRequirement> {
        self.programs
            .always
            .iter()
            .filter_map(|p| parse_program(p).ok())
            .collect()
    }

    /// The programs granted where they are found, parsed. Call after [`Permissions::validate`].
    pub fn programs_detect(&self) -> Vec<ProgramRequirement> {
        self.programs
            .detect
            .iter()
            .filter_map(|p| parse_program(p).ok())
            .collect()
    }
}

#[cfg(test)]
#[path = "permissions_tests.rs"]
mod tests;
