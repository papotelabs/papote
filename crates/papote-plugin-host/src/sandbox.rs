//! Wasm plugins: where the runner and the plugin's folders are, the start configuration the
//! runner gets on its first stdin line, and finding granted programs on the `PATH` (wiki: Plugin
//! sandbox › The runner; Grants and recorded paths).
//!
//! A `backend.kind: "wasm"` plugin is started as `papote-plugin-runner`, through
//! `papote-process` like any plugin, and the channel after the first line is the one a native
//! plugin has: the host's timeouts, stderr capture, restart and failure handling apply alike.

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::browser::{BrowserSource, NoBrowser, OriginDesk};
use papote_core::plugin::claude_status::{ClaudeStatusSource, NoClaudeStatus};
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::permissions::HostOs;
use papote_core::plugin::provider_status::{NoProviderStatus, ProviderStatusSource};
use papote_core::plugin::sandbox::{
    GrantError, ResolvedPaths, StartInputs, program_homes, start_config,
};
use papote_core::plugin::secrets::{NoSecretStore, SecretSource};
use papote_core::plugin::unusable::HostPlace;
use papote_proxy::ProxyHandle;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The runner's file name on this OS.
pub fn runner_file_name() -> String {
    format!("papote-plugin-runner{}", std::env::consts::EXE_SUFFIX)
}

/// The runner beside `exe` (the server's own executable): the app ships both in one folder,
/// as it does `papote-server` beside the app (wiki: MVP scope, row 125), so an update
/// replaces them together. `None` when `exe` has no folder.
pub fn runner_beside(exe: &Path) -> Option<PathBuf> {
    Some(exe.parent()?.join(runner_file_name()))
}

/// What the host needs to start wasm plugins. Without it, a wasm plugin fails to start with a
/// message saying so; native plugins are not concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sandbox {
    /// The `papote-plugin-runner` executable.
    pub runner: PathBuf,
    /// The app's data folder (the server's `--data-dir`). Holds the compiled-code cache,
    /// `compiled/<plugin id>/`, and the plugins' own folders ([`Sandbox::data_dir`],
    /// [`Sandbox::cache_dir`]); none of it is pre-opened except a plugin's own folders.
    pub app_data: PathBuf,
    /// `${home}`, when the machine has one; `None` means it has none, so a wasm plugin naming
    /// `${home}` is listed `noHome` and fails to start.
    pub home: Option<PathBuf>,
    /// The core proxy, for the programs wasm plugins run and for native plugins themselves: each
    /// start of a runner is issued a credential, carried in its start configuration, and each
    /// start of a native plugin one, in its proxy variables. `None`: no proxy variables.
    pub proxy: Option<ProxyHandle>,
    /// Where a runner's `secret.read` is answered from.
    pub secrets: Secrets,
    /// Where a runner's `claude.status` and `anthropic.status` are answered from.
    pub claude: ClaudeSource,
    /// Where a runner's `provider.status` is answered from, for its own provider only.
    pub providers: ProviderSource,
    /// Where a runner's `browser.*` requests are answered from (the Browser plugin's core
    /// requests), for a plugin granted `permissions.host: ["browser"]` only.
    pub browser: BrowserLink,
    /// Where a runner's `terminal.*` requests are answered from (the Terminal plugin's core
    /// requests), for a plugin granted `permissions.host: ["terminal"]` only.
    pub terminal: crate::terminal_link::TerminalLink,
    /// Where a runner's `run.*` requests are answered from (the Runner plugin's core
    /// requests), for a plugin granted `permissions.host: ["run"]` only.
    pub run: crate::run_link::RunLink,
}

/// The Claude Code provider's status, as the host reads it for runners (`claude.status`).
/// Compared by identity.
#[derive(Clone)]
pub struct ClaudeSource(pub Arc<dyn ClaudeStatusSource>);

impl Default for ClaudeSource {
    /// None: every `claude.status` is refused (a host in tests; the server binds its own).
    fn default() -> Self {
        Self(Arc::new(NoClaudeStatus))
    }
}

impl std::fmt::Debug for ClaudeSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClaudeSource")
    }
}

impl PartialEq for ClaudeSource {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ClaudeSource {}

/// The key-based providers' status, as the host reads it for runners (`provider.status`), each
/// plugin its own provider only. Compared by identity.
#[derive(Clone)]
pub struct ProviderSource(pub Arc<dyn ProviderStatusSource>);

impl Default for ProviderSource {
    /// None: every `provider.status` is refused (a host in tests; the server binds its own).
    fn default() -> Self {
        Self(Arc::new(NoProviderStatus))
    }
}

impl std::fmt::Debug for ProviderSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProviderSource")
    }
}

impl PartialEq for ProviderSource {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ProviderSource {}

/// The core's browser, as the host reaches it for runners (`browser.*`), and the desk it
/// shares with the engine, where an agent's `open` of a host the person must allow is held
/// (Browser plugin, piece 4). Compared by identity.
#[derive(Clone)]
pub struct BrowserLink {
    /// The browser.
    pub source: Arc<dyn BrowserSource>,
    /// The engine's desk ([`papote_core::engine::Engine::origin_desk`]); a desk of its own
    /// by default, which no engine reads: a held `open` then waits for nobody and is refused.
    pub origins: Arc<OriginDesk>,
    /// Told the plugin's `browser` setting (the program to run) of the workspace each request
    /// comes from, before the request is served; the engine reads it if that request starts it.
    pub program: Arc<dyn Fn(Option<PathBuf>) + Send + Sync>,
}

impl BrowserLink {
    /// `source`, with a desk of its own until [`BrowserLink::with_origins`], and no use for the
    /// `browser` setting until [`BrowserLink::with_program`].
    pub fn new(source: Arc<dyn BrowserSource>) -> Self {
        Self {
            source,
            origins: Arc::default(),
            program: Arc::new(|_| {}),
        }
    }

    /// Hands each request's `browser` setting to `offer`.
    pub fn with_program(mut self, offer: Arc<dyn Fn(Option<PathBuf>) + Send + Sync>) -> Self {
        self.program = offer;
        self
    }

    /// Shares `desk`, the engine's, for held `open`s.
    pub fn with_origins(mut self, desk: Arc<OriginDesk>) -> Self {
        self.origins = desk;
        self
    }
}

impl Default for BrowserLink {
    /// None: every `browser.*` request is refused (a host in tests; the server binds its own).
    fn default() -> Self {
        Self::new(Arc::new(NoBrowser))
    }
}

impl std::fmt::Debug for BrowserLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BrowserLink")
    }
}

impl PartialEq for BrowserLink {
    /// By identity, `program` included: two links that offer the `browser` setting to different
    /// engines are not the same link.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.source, &other.source)
            && Arc::ptr_eq(&self.origins, &other.origins)
            && Arc::ptr_eq(&self.program, &other.program)
    }
}

impl Eq for BrowserLink {}

/// The core's secret store, as the host reads it for runners (wiki: Secrets). Compared by
/// identity.
#[derive(Clone)]
pub struct Secrets(pub Arc<dyn SecretSource>);

impl Default for Secrets {
    /// No store: every secret is unset (a host in tests; the server binds its store).
    fn default() -> Self {
        Self(Arc::new(NoSecretStore))
    }
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secrets")
    }
}

impl PartialEq for Secrets {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Secrets {}

impl Sandbox {
    /// `${data}` of `plugin` in `ws`: `<app data>/plugin-data/<ws>/<plugin id>/`, per
    /// workspace as the runner and the grant are (decided 2026-11-15).
    pub fn data_dir(&self, ws: &WorkspaceSlug, plugin: &str) -> PathBuf {
        self.app_data
            .join("plugin-data")
            .join(ws.as_str())
            .join(plugin)
    }

    /// `${cache}` of `plugin` in `ws`: `<app data>/plugin-cache/<ws>/<plugin id>/`, per
    /// workspace like [`Sandbox::data_dir`] (decided 2026-11-15).
    pub fn cache_dir(&self, ws: &WorkspaceSlug, plugin: &str) -> PathBuf {
        self.app_data
            .join("plugin-cache")
            .join(ws.as_str())
            .join(plugin)
    }

    /// The folder of the runners' compiled-code caches, `<app data>/compiled/`: a plugin's is
    /// `<plugin id>/` inside it (decided 2026-11-15), shared by its workspaces. No pre-open may
    /// lie inside it, nor contain it read-write (`StartConfig`).
    pub fn compiled_root(&self) -> PathBuf {
        self.app_data.join("compiled")
    }

    /// Where Papote runs, for the roots a plugin could not start with (`unusableHere`).
    pub fn place(&self) -> HostPlace {
        HostPlace {
            os: HostOs::current(),
            app_data: Some(self.app_data.clone()),
            home: self.home.clone().into(),
            workspace_has_folder: None,
        }
    }

    /// The runner's first stdin line for `manifest`'s plugin in `ws`, computed from its
    /// recorded `grant` (never the manifest's permissions) with the component in `dir`.
    /// `folder` is the workspace's (`${workspace}`); without one, a grant that names it
    /// fails, saying to set the workspace's folder.
    pub(crate) fn start_line(
        &self,
        ws: &WorkspaceSlug,
        folder: Option<PathBuf>,
        dir: &Path,
        manifest: &Manifest,
        grant: &PluginGrant,
    ) -> Result<String, String> {
        if !self.runner.is_file() {
            return Err(format!(
                "the plugin runner {} is missing: it ships beside papote-server \
                 (build it with `cargo build -p papote-plugin-runner`)",
                self.runner.display()
            ));
        }
        let component = manifest
            .backend
            .as_ref()
            .and_then(|b| b.component.as_deref())
            .ok_or("a wasm backend needs backend.component")?;
        let id = manifest.id.as_str();
        // `manifest.id` and `grant.plugin` name the same plugin: the compiled cache is
        // `compiled_root/<grant.plugin>`.
        let inputs = StartInputs {
            workspace: ws.clone(),
            paths: ResolvedPaths {
                workspace: folder,
                home: self.home.clone(),
                cache: self.cache_dir(ws, id),
                data: self.data_dir(ws, id),
            },
            component: dir.join(component),
            compiled_root: self.compiled_root(),
            app_data: self.app_data.clone(),
        };
        let mut config = start_config(grant, &inputs).map_err(start_error)?;
        // The tool folders as the person set them for themselves (`RUSTUP_HOME` in their
        // environment, which the server inherited), else their defaults in `${home}`.
        config.homes = program_homes(grant, &inputs, &|variable: &str| {
            std::env::var_os(variable).map(PathBuf::from)
        })
        .map_err(start_error)?;
        if let Some(proxy) = &self.proxy {
            // A new credential per start: the previous runner's stops working.
            let access = proxy
                .access(ws, &grant.plugin, config.network.clone())
                .map_err(|e| format!("cannot make the proxy credential: {e}"))?;
            config.proxy = Some(access);
        }
        serde_json::to_string(&config).map_err(|e| e.to_string())
    }
}

/// A start refusal worded for the person. A condition of this machine or workspace (no
/// workspace folder, no home folder, a root this OS cannot use, a root reaching Papote's own
/// folders) is said as it is; only a malformed entry, which the add-time check should have
/// caught, names the grant as the fault.
fn start_error(e: GrantError) -> String {
    match e {
        GrantError::Unresolved("${home}") => format!(
            "this machine has no home folder ({} is not set to an absolute path), which the \
             plugin's ${{home}} grant needs",
            if HostOs::current() == HostOs::Windows {
                "USERPROFILE"
            } else {
                "HOME"
            }
        ),
        GrantError::NoWorkspaceFolder
        | GrantError::NotOnThisOs { .. }
        | GrantError::Unresolved(_)
        | GrantError::CacheReachable(_)
        | GrantError::AppDataReachable(_) => e.to_string(),
        GrantError::Root(_) | GrantError::Network(_) | GrantError::Program(_) => {
            format!("its grant: {e}")
        }
    }
}

/// Where each of `names` is found on `path` (a `PATH` value), with `exts` tried after a name
/// without extension (Windows' `PATHEXT`; empty elsewhere), by `papote-process`'s finder: the
/// first folder that has it wins. A path that is not valid Unicode is left out: a grant
/// records text. Blocking.
pub(crate) fn locate(
    names: &[String],
    path: Option<OsString>,
    exts: &[String],
) -> BTreeMap<String, PathBuf> {
    names
        .iter()
        .filter_map(|name| {
            let found = papote_process::which::find_in_path(name, path.as_deref(), exts)?;
            found.to_str()?;
            Some((name.clone(), found))
        })
        .collect()
}

/// This machine's `PATHEXT`, lowercase (`.com`, `.exe`, `.bat`, `.cmd` when unset); empty
/// outside Windows. Every extension it lists, `.js` included: a granted program is found as
/// the person's shell would find it.
pub(crate) fn path_exts() -> Vec<String> {
    papote_process::which::path_exts(std::env::var_os("PATHEXT").as_deref())
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn touch(path: &Path) {
        std::fs::write(path, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn programs_are_found_in_the_first_folder_that_has_them() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let exts: Vec<String> = if cfg!(windows) {
            vec![".exe".into(), ".cmd".into()]
        } else {
            Vec::new()
        };
        let file = |dir: &Path, name: &str| {
            let name = if cfg!(windows) {
                format!("{name}.exe")
            } else {
                name.to_owned()
            };
            dir.join(name)
        };
        touch(&file(&a, "git"));
        touch(&file(&b, "git"));
        touch(&file(&b, "node"));
        let path = std::env::join_paths([PathBuf::from("relative"), a.clone(), b.clone()]).unwrap();
        let names = ["git", "node", "cargo"].map(String::from);
        let found = locate(&names, Some(path), &exts);
        assert_eq!(found.get("git"), Some(&file(&a, "git")));
        assert_eq!(found.get("node"), Some(&file(&b, "node")));
        assert!(!found.contains_key("cargo"));
        assert!(locate(&names, None, &exts).is_empty());
    }

    #[test]
    fn the_runner_sits_beside_the_executable() {
        let exe = Path::new("install").join("papote-server");
        assert_eq!(
            runner_beside(&exe),
            Some(Path::new("install").join(runner_file_name()))
        );
    }

    #[test]
    fn a_missing_home_is_said_as_the_machines_not_the_grants() {
        let said = start_error(GrantError::Unresolved("${home}"));
        assert!(
            said.starts_with("this machine has no home folder"),
            "{said}"
        );
        assert!(said.contains("${home} grant needs"), "{said}");
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        assert!(said.contains(var), "{said}");
        assert!(!said.contains("its grant"), "{said}");
    }

    #[test]
    fn machine_conditions_are_said_as_is_and_malformed_entries_blame_the_grant() {
        for e in [
            GrantError::Unresolved("the app data folder"),
            GrantError::CacheReachable(PathBuf::from("/x")),
            GrantError::AppDataReachable(PathBuf::from("/x")),
            GrantError::NoWorkspaceFolder,
        ] {
            let said = start_error(e.clone());
            assert_eq!(said, e.to_string());
        }
        for e in [
            GrantError::Root("x".into()),
            GrantError::Network("x".into()),
            GrantError::Program("x".into()),
        ] {
            assert!(start_error(e).starts_with("its grant: "));
        }
    }
}
