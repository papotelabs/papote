//! The runner's start configuration, computed from a plugin's recorded grant (wiki: Plugin
//! sandbox › The runner; names of the pre-opens: Plugin sandbox › Names inside the component).
//!
//! The core never hands the runner the manifest on disk: it hands it [`StartConfig`], computed
//! here from the [`PluginGrant`] recorded when the plugin was added, so an edited manifest
//! changes nothing; the program paths are those the grant recorded. Pure: the caller resolves
//! the path variables; nothing here touches the disk.
//!
//! Pre-open names (decided 2026-11-14, row 130): a root under `${workspace}`, `${cache}` or
//! `${data}` is seen as `/workspace`, `/cache` or `/data` followed by the rest of the path as
//! written (`${workspace}/.git` is `/workspace/.git`); any other root (`${home}`, an absolute
//! path) is `/roots/<name>`, `<name>` being the last folder of the path **as the grant writes
//! it** (`${home}` alone is `home`), with `-2`, `-3` on a clash. Host paths and the person's
//! user name never reach the plugin.

use super::added::PluginGrant;
use super::names::PluginId;
use super::permissions::{HostOs, check_core_network, check_network, check_path, parse_program};
use super::root_paths::{reaches_app_data, within};
use super::sandbox_roots::{Roots, resolve};
use crate::ids::WorkspaceSlug;
pub use homes::program_homes;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Memory cap of a component (Plugin sandbox › Limits).
pub const MEMORY_BYTES: u64 = 256 * 1024 * 1024;
/// Time limit of a `tools/call` (the existing tool timeout).
pub const TOOL_CALL_MS: u64 = 120_000;
/// Time limit of any other request: handler calls, the handshake.
pub const HANDLER_CALL_MS: u64 = 15_000;

/// Everything the runner is started with. Written by the core, read once by the runner at
/// start; it is the runner's only source of what the plugin may reach. Not shared with the
/// shell, so it has no TypeScript twin.
///
/// Invariant: `preopens` have distinct `guest` names and distinct `host` paths;
/// `compiled_cache` is `compiled_root/<plugin id>`; no pre-open, read-only included, lies
/// inside, equals or contains `app_data`, except inside `own_data` or `own_cache`, nor
/// `compiled_root` (decided 2026-11-15: a read-only `${home}` around the app data is refused
/// too; plugins name narrower roots). See [`overlap`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartConfig {
    /// The plugin, for `PAPOTE_PLUGIN` and the runner's log.
    pub plugin: PluginId,
    /// The workspace, for `PAPOTE_WORKSPACE` (its slug, never its folder).
    pub workspace: WorkspaceSlug,
    /// The component file (`.wasm`).
    pub component: PathBuf,
    /// The folder of every plugin's compiled-code cache (`<app data>/compiled`), which the
    /// runner checks again against the pre-opens once links are resolved.
    pub compiled_root: PathBuf,
    /// This plugin's compiled-code cache, `compiled_root/<plugin id>`.
    pub compiled_cache: PathBuf,
    /// The app's data folder, which the runner checks again against the pre-opens once links
    /// are resolved: no plugin reaches it but through its own folders.
    pub app_data: PathBuf,
    /// The plugin's `${data}` folder, which a pre-open may lie inside although it is inside
    /// `app_data`.
    pub own_data: PathBuf,
    /// The plugin's `${cache}` folder, likewise.
    pub own_cache: PathBuf,
    /// The directories the component sees: exactly these.
    pub preopens: Vec<Preopen>,
    /// The hosts it may reach.
    pub network: Vec<NetworkEntry>,
    /// The programs it may run, by granted name.
    pub programs: Vec<GrantedProgram>,
    /// The ids of the secrets it declared.
    pub secrets: Vec<String>,
    /// Memory and time limits.
    pub limits: RunnerLimits,
    /// The core proxy, for the programs the plugin runs; `None` without a proxy (the programs
    /// then get no proxy variables). Filled by the host, which issues the credential when it
    /// starts the runner: [`start_config`] leaves it `None`.
    #[serde(default)]
    pub proxy: Option<ProxyAccess>,
    /// The person's tool folders each program is given (`permissions.programs.homes`),
    /// resolved: set as variables of that program's runs only ([`program_homes`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub homes: Vec<ProgramHome>,
}

/// One tool folder a program's runs get, as a variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramHome {
    /// The granted program's name (`cargo`).
    pub program: String,
    /// The variable (`CARGO_HOME`).
    pub variable: String,
    /// The person's folder, absolute.
    pub folder: PathBuf,
}

/// How a plugin's programs reach the core proxy: its loopback address and the credential
/// issued for this start of the runner, which tells the proxy whose allowlist applies.
///
/// The credential is a secret of the core: it travels only on the runner's stdin and in the
/// programs' environment, never in a file, a command line or a log, so `Debug` hides it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProxyAccess {
    /// `127.0.0.1:<port>`.
    pub address: String,
    /// The per-run credential, as the proxy URL's password.
    pub credential: String,
}

impl std::fmt::Debug for ProxyAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyAccess")
            .field("address", &self.address)
            .field("credential", &"<hidden>")
            .finish()
    }
}

/// One pre-opened directory: a host folder under a fixed name inside the component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preopen {
    /// The folder on the host, absolute.
    pub host: PathBuf,
    /// The name the component sees (`/workspace`, `/cache/git`, `/roots/home`).
    pub guest: String,
    /// What the component may do there.
    pub access: Access,
}

/// Access to a pre-open. Ordered: `ReadWrite` is more than `Read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    /// List and read only (`files.read`).
    Read,
    /// Also create, write, rename and remove (`files.write`, `files.cache`, `${data}`).
    ReadWrite,
}

/// What a `permissions.network` entry allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NetworkScheme {
    /// `https://host[:port]`, through `wasi:http` over TLS.
    Https,
    /// `http://host[:port]`, through `wasi:http` in clear.
    Http,
    /// `tcp://host:port`, through `wasi:sockets`.
    Tcp,
}

/// The port of an entry that allows every port (`https://127.0.0.1:*`), loopback hosts only
/// and only in the core's command grant. Port 0 is no real port, so no entry can mean it.
pub const ANY_PORT: u16 = 0;

/// One allowed `host:port`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkEntry {
    /// How it is reached.
    pub scheme: NetworkScheme,
    /// The name as granted, lowercase.
    pub host: String,
    /// 443 for `https://` and 80 for `http://` unless written; always written for `tcp://`.
    pub port: u16,
}

/// A program the plugin may run, by the name it was granted under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GrantedProgram {
    /// The granted name (`git`).
    pub name: String,
    /// The path recorded when it was resolved; `None` when none is recorded, which the runner
    /// answers with `program-missing`.
    pub path: Option<PathBuf>,
}

/// The limits of one component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunnerLimits {
    /// Linear memory of all its memories together.
    pub memory_bytes: u64,
    /// Time a `tools/call` may run.
    pub tool_call_ms: u64,
    /// Time any other request may run.
    pub handler_call_ms: u64,
}

impl Default for RunnerLimits {
    fn default() -> Self {
        Self {
            memory_bytes: MEMORY_BYTES,
            tool_call_ms: TOOL_CALL_MS,
            handler_call_ms: HANDLER_CALL_MS,
        }
    }
}

/// The path variables, resolved by the caller to absolute host folders.
///
/// `${workspace}` and `${home}` may be unknown (`None`): a workspace may have no folder
/// (`Workspace::folder`), and a machine may have no home. Only a grant that names an unknown
/// one fails, with [`GrantError::NoWorkspaceFolder`] or [`GrantError::Unresolved`];
/// `${cache}` and `${data}` are the plugin's own and always known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPaths {
    /// `${workspace}`: the workspace folder.
    pub workspace: Option<PathBuf>,
    /// `${home}`: the person's home.
    pub home: Option<PathBuf>,
    /// `${cache}`: the plugin's cache folder.
    pub cache: PathBuf,
    /// `${data}`: the plugin's data folder.
    pub data: PathBuf,
}

/// What the computation needs besides the grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartInputs {
    /// The workspace the runner serves.
    pub workspace: WorkspaceSlug,
    /// The path variables.
    pub paths: ResolvedPaths,
    /// The component file.
    pub component: PathBuf,
    /// The folder of every plugin's compiled-code cache (`<app data>/compiled`); this plugin's
    /// is `<plugin id>` inside it.
    pub compiled_root: PathBuf,
    /// The app's data folder (the server's `--data-dir`): its store, other plugins' folders and
    /// the compiled code. No pre-open may lie inside it except under the plugin's own
    /// `${data}` and `${cache}`, and none may contain it, read-only included.
    pub app_data: PathBuf,
}

/// Why no start configuration could be computed. Each means a recorded grant that should not
/// exist (grants are validated when added) or a caller's mistake: the runner is not started.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GrantError {
    /// A `files.*` entry is not a path variable or absolute path, or contains `..`.
    #[error("bad file root: {0}")]
    Root(String),
    /// A literal `files.*` root that is valid in a manifest but can never be absolute on this
    /// OS (`/opt/tool` on Windows). The add card warned of it
    /// ([`super::permissions::Permissions::unusable_roots`]).
    #[error("the file root {root} cannot be used on {os}")]
    NotOnThisOs {
        /// The root as written.
        root: String,
        /// The OS it cannot be used on.
        os: HostOs,
    },
    /// A path variable was not resolved to an absolute folder.
    #[error("{0} is not resolved to an absolute folder")]
    Unresolved(&'static str),
    /// The grant names `${workspace}` and the workspace has no folder: the person sets one
    /// (`Workspace::folder`), which starts the plugin again.
    #[error(
        "it uses the workspace folder (${{workspace}}) and this workspace has none: \
         set the workspace's folder in its settings"
    )]
    NoWorkspaceFolder,
    /// A `permissions.network` entry is malformed.
    #[error("bad network entry: {0}")]
    Network(String),
    /// A `permissions.programs` entry is malformed.
    #[error("bad program entry: {0}")]
    Program(String),
    /// A pre-open lies inside the compiled-code folder, or contains it where that folder is
    /// not inside the app data: the plugin could plant or read machine code that a runner
    /// loads ([`Overlap::Compiled`]).
    #[error("the folder {0} overlaps the plugins' compiled code, which no plugin may reach")]
    CacheReachable(PathBuf),
    /// A pre-open lies inside the app's data folder (outside the plugin's own `${data}` and
    /// `${cache}`), equals it or contains it, read-only included: the plugin could read or
    /// change Papote's store or another plugin's folders ([`Overlap::AppData`]).
    #[error(
        "the folder {0} overlaps Papote's own data folder, which no plugin may reach except \
         its own data and cache folders: grant narrower folders (such as ${{home}}/.cargo) \
         instead of one that contains it"
    )]
    AppDataReachable(PathBuf),
}

/// Computes the runner's start configuration from the recorded `grant`.
///
/// Pre-opens: the `files.read` roots read-only, the `files.write` and `files.cache` roots and
/// `${data}` read-write. A root given twice is one pre-open with the larger access; a root
/// inside another written under the same variable that would add nothing (its access is not
/// larger) is left out, being reachable through its parent (`Roots::finish`).
pub fn start_config(grant: &PluginGrant, inputs: &StartInputs) -> Result<StartConfig, GrantError> {
    let files = &grant.permissions.files;
    let preopens = file_preopens(
        &[
            (&files.read, Access::Read),
            (&files.write, Access::ReadWrite),
            (&files.cache, Access::ReadWrite),
        ],
        true,
        inputs,
    )?;
    let paths = &inputs.paths;
    let network = network_entries(grant)?;

    Ok(StartConfig {
        plugin: grant.plugin.clone(),
        workspace: inputs.workspace.clone(),
        component: inputs.component.clone(),
        compiled_root: inputs.compiled_root.clone(),
        compiled_cache: inputs.compiled_root.join(grant.plugin.as_str()),
        app_data: inputs.app_data.clone(),
        own_data: paths.data.clone(),
        own_cache: paths.cache.clone(),
        preopens,
        network,
        programs: programs(grant)?,
        secrets: grant
            .permissions
            .secrets
            .iter()
            .map(|s| s.id.clone())
            .collect(),
        limits: RunnerLimits::default(),
        proxy: None,
        homes: program_homes(grant, inputs, &|_: &str| None)?,
    })
}

/// The pre-opens of the `files.*` `lists`, each with the access it grants, plus `${data}`
/// read-write when `with_data`: resolved, merged and named as [`start_config`] says, and
/// refused as a whole when a path variable is not absolute or one reaches Papote's own
/// folders ([`overlap`]). The one resolution of a grant's folders: the runner's pre-opens and
/// the file selector's roots ([`super::granted_roots`]) both come from it.
pub(super) fn file_preopens(
    lists: &[(&Vec<String>, Access)],
    with_data: bool,
    inputs: &StartInputs,
) -> Result<Vec<Preopen>, GrantError> {
    let paths = &inputs.paths;
    for (name, path) in [
        ("${workspace}", paths.workspace.as_ref()),
        ("${home}", paths.home.as_ref()),
        ("${cache}", Some(&paths.cache)),
        ("${data}", Some(&paths.data)),
    ] {
        if path.is_some_and(|p| !p.is_absolute()) {
            return Err(GrantError::Unresolved(name));
        }
    }
    let mut roots = Roots::default();
    for (list, access) in lists {
        for text in list.iter() {
            check_path("permissions.files", text).map_err(GrantError::Root)?;
            roots.add(resolve(text, paths)?, *access);
        }
    }
    if with_data {
        roots.add(resolve("${data}", paths)?, Access::ReadWrite);
    }
    let preopens = roots.finish();
    if !inputs.compiled_root.is_absolute() {
        return Err(GrantError::Unresolved("the compiled-code folder"));
    }
    if !inputs.app_data.is_absolute() {
        return Err(GrantError::Unresolved("the app data folder"));
    }
    let own = [paths.data.as_path(), paths.cache.as_path()];
    for p in &preopens {
        refuse_reach(&p.host, inputs, &own)?;
    }
    Ok(preopens)
}

/// Refuses a folder that would reach the plugins' compiled code or Papote's app data
/// ([`overlap`]), with the error naming which.
pub(super) fn refuse_reach(
    folder: &Path,
    inputs: &StartInputs,
    own: &[&Path],
) -> Result<(), GrantError> {
    match overlap(folder, &inputs.compiled_root, &inputs.app_data, own) {
        Some(Overlap::Compiled) => Err(GrantError::CacheReachable(folder.to_owned())),
        Some(Overlap::AppData) => Err(GrantError::AppDataReachable(folder.to_owned())),
        None => Ok(()),
    }
}

/// What a pre-open would reach that no plugin may: see [`overlap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlap {
    /// The plugins' compiled code ([`GrantError::CacheReachable`]).
    Compiled,
    /// Papote's app data folder ([`GrantError::AppDataReachable`]).
    AppData,
}

/// What a pre-open of `host` would reach, whatever its access (decided 2026-11-15: reading
/// Papote's store or another plugin's folders is a leak too, so read-only is no exception).
///
/// Checked in this order, so that each case gets the error that names it best:
/// 1. inside `compiled_root`: [`Overlap::Compiled`] (its files are machine code to a runner);
/// 2. inside `app_data` but not inside one of the plugin's `own` folders (its `${data}` and
///    `${cache}`, exempt only when they themselves lie in `app_data`), or equal to or
///    containing `app_data` (a `${home}` around it): [`Overlap::AppData`];
/// 3. containing `compiled_root`: [`Overlap::Compiled`]. With the app's layout
///    (`compiled_root` inside `app_data`) rule 2 already refuses every such folder; this one
///    stays for a compiled root kept elsewhere.
///
/// Folder by folder, regardless of letter case on Windows (the rule `HostPlace` warns with,
/// [`super::root_paths`]); lexical here, and the runner checks again on the resolved paths of
/// the folders it opened, which catches links.
pub fn overlap(
    host: &Path,
    compiled_root: &Path,
    app_data: &Path,
    own: &[&Path],
) -> Option<Overlap> {
    let os = HostOs::current();
    let inside = |inner: &Path, outer: &Path| within(inner, outer, os);
    if inside(host, compiled_root) {
        Some(Overlap::Compiled)
    } else if reaches_app_data(host, app_data, own, os) {
        Some(Overlap::AppData)
    } else if inside(compiled_root, host) {
        Some(Overlap::Compiled)
    } else {
        None
    }
}

/// The `permissions.network` entries of `grant`, read, each once: what its runner checks, and
/// what the proxy credential of its programs, or of a native plugin, is scoped to.
pub fn network_entries(grant: &PluginGrant) -> Result<Vec<NetworkEntry>, GrantError> {
    let mut network: Vec<NetworkEntry> = Vec::new();
    for text in &grant.permissions.network {
        // A plugin's entry never has the every-port form of the core's grant.
        check_network(text).map_err(GrantError::Network)?;
        let entry = network_entry(text)?;
        if !network.contains(&entry) {
            network.push(entry);
        }
    }
    Ok(network)
}

/// Reads one entry of the core's own command grant: a `permissions.network` entry, or
/// `scheme://localhost:*` / `scheme://127.0.0.1:*`, read with port [`ANY_PORT`].
pub fn network_entry(text: &str) -> Result<NetworkEntry, GrantError> {
    check_core_network(text).map_err(GrantError::Network)?;
    let (scheme, rest, default_port) = if let Some(rest) = text.strip_prefix("https://") {
        (NetworkScheme::Https, rest, Some(443))
    } else if let Some(rest) = text.strip_prefix("http://") {
        (NetworkScheme::Http, rest, Some(80))
    } else if let Some(rest) = text.strip_prefix("tcp://") {
        (NetworkScheme::Tcp, rest, None)
    } else {
        return Err(GrantError::Network(text.to_owned()));
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, "*")) => (host, Some(ANY_PORT)),
        Some((host, port)) => (host, port.parse::<u16>().ok()),
        None => (rest, default_port),
    };
    let port = port.ok_or_else(|| GrantError::Network(text.to_owned()))?;
    Ok(NetworkEntry {
        scheme,
        host: host.to_owned(),
        port,
    })
}

/// The granted programs, with the paths the grant recorded: every `always` entry, then each
/// `detect` entry with a recorded path (a detected program is granted when the workspace uses
/// it, which the recorded path shows).
pub(super) fn programs(grant: &PluginGrant) -> Result<Vec<GrantedProgram>, GrantError> {
    let recorded = &grant.program_paths;
    let mut out: Vec<GrantedProgram> = Vec::new();
    let lists = [
        (&grant.permissions.programs.always, true),
        (&grant.permissions.programs.detect, false),
    ];
    for (list, always) in lists {
        for text in list {
            let name = parse_program(text).map_err(GrantError::Program)?.name;
            let path = recorded.get(&name).cloned();
            if out.iter().any(|p| p.name == name) || (!always && path.is_none()) {
                continue;
            }
            out.push(GrantedProgram { name, path });
        }
    }
    Ok(out)
}

#[path = "sandbox_homes.rs"]
mod homes;
