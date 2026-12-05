//! typescript-language-server as a [`Server`] of `papote-plugin-common`: how it is found and
//! started on the workspace, its configuration, and what sets it apart from other servers. The
//! LSP session itself is the common crate's.
//!
//! Unlike rust-analyzer, typescript-language-server sends no `experimental/serverStatus`: it is
//! busy while it reports `$/progress` (loading a project), and idle otherwise.

use papote_plugin_common::server::Server;
pub use papote_plugin_common::session::{Failure, Progress};
use papote_plugin_sdk::programs::Request;
use serde_json::{Value, json};

use crate::host::Host;
use crate::paths::{self, WORKSPACE};
use crate::tools;

/// The server's name, in messages.
pub const SERVER: &str = "typescript-language-server";

/// The session with typescript-language-server.
pub type Session = papote_plugin_common::session::Session<TypeScriptServer>;

/// typescript-language-server.
pub struct TypeScriptServer;

impl Server for TypeScriptServer {
    const NAME: &'static str = SERVER;
    const BUSY: &'static str = "loading the project";
    const PLUGIN: &'static str = "TypeScript";
    const FORGET_CLOSED_DIAGNOSTICS: bool = true;

    fn start(host: &mut dyn Host, settings: &Value) -> Result<Session, String> {
        start(host, settings)
    }

    fn config_of(settings: &Value) -> Value {
        config_of(settings)
    }

    fn workspace_capabilities() -> Value {
        json!({ "configuration": true, "workspaceFolders": true, "symbol": {} })
    }

    fn language_id(path: &str) -> Result<&'static str, String> {
        paths::language_id(path).ok_or_else(|| format!("{path} is not a TypeScript or JavaScript file"))
    }

    fn is_source(path: &str) -> bool {
        paths::is_source(path)
    }

    /// A path the agent gave, checked, and refused when it is not TypeScript or JavaScript.
    fn tool_path(path: &str) -> Result<String, String> {
        let path = paths::checked(path)?;
        if !paths::is_source(&path) {
            return Err(format!("{path} is not a TypeScript or JavaScript file (.ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs)"));
        }
        Ok(path)
    }

    /// A JavaScript identifier holds letters, digits, `_` and `$`.
    fn is_ident(c: char) -> bool {
        c.is_alphanumeric() || c == '_' || c == '$'
    }

    fn code_of(item: &Value) -> Option<String> {
        tools::code_of(item)
    }

    /// tsserver searches the projects of the files it has open: open one first.
    fn prepare_symbol_search(session: &mut Session, host: &dyn Host) -> Result<(), Failure> {
        if !session.has_opened() {
            let first = host.project_file().ok_or_else(|| Failure::Error("this workspace has no TypeScript or JavaScript file to search from".to_owned()))?;
            session.sync(host, &first)?;
        }
        Ok(())
    }

    fn diagnostics_note(only_file: bool) -> Option<&'static str> {
        (!only_file).then_some("Only the files the server has opened are checked. Run `tsc --noEmit` for the whole project.")
    }
}

/// Prints the `tsserver.js` of the TypeScript installed beside typescript-language-server (the
/// global one of `npm install -g typescript-language-server typescript`), found from the folder of
/// the server on the PATH (the runner's PATH holds the granted programs' folders only), its link
/// followed. Exits 3 when there is none. Never looks in the workspace.
const FIND_TSSERVER: &str = "const fs=require('fs'),path=require('path');\
const starts=[];\
for(const dir of (process.env.PATH||'').split(path.delimiter).filter(Boolean)){\
for(const name of ['typescript-language-server','typescript-language-server.cmd']){\
const file=path.join(dir,name);if(!fs.existsSync(file))continue;\
try{starts.push(path.dirname(fs.realpathSync(file)))}catch{}starts.push(dir)}}\
for(const start of starts){try{console.log(require.resolve('typescript/lib/tsserver.js',{paths:[start]}));process.exit(0)}catch{}}\
process.exit(3)";

/// Whether the person lets the server load the project's own TypeScript (`useProjectTypescript`,
/// a `sensitive` setting: a repository's settings file cannot turn it on by itself).
pub fn uses_project_typescript(settings: &Value) -> bool {
    settings.get("useProjectTypescript").and_then(Value::as_bool).unwrap_or(false)
}

/// The `tsserver.js` the plugin controls: the TypeScript installed beside
/// typescript-language-server, never the workspace's `node_modules/typescript`, whose
/// `tsserver.js` (and the `compilerOptions.plugins` tsserver loads from beside it) would run as
/// the person on open. Run in `/data`, not the workspace.
pub fn find_tsserver(host: &mut dyn Host) -> Result<String, String> {
    let find = Request::new("node", ["-e", FIND_TSSERVER]).timeout_ms(30_000);
    let output = host.run(&find).map_err(|error| error.sentence("node", "typescript", "/data"))?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.exit_code != Some(0) || path.is_empty() || path.contains('\n') {
        return Err("no TypeScript was found beside typescript-language-server: install both globally \
             (`npm install -g typescript-language-server typescript`), or turn on \"Use the project's own TypeScript\" \
             in the TypeScript plugin's settings for a project you trust."
            .to_owned());
    }
    Ok(path)
}

/// The `initializationOptions` of a start: [`config_of`], with `tsserver.path` set to `tsserver`
/// when given. typescript-language-server takes `tsserver.path` before the workspace's own
/// TypeScript, and reads it at `initialize` only.
pub fn initialization_options(settings: &Value, tsserver: Option<&str>) -> Value {
    let mut options = config_of(settings);
    if let Some(path) = tsserver {
        options["tsserver"] = json!({ "path": path });
    }
    options
}

/// The server's `initializationOptions` from the plugin's settings. Automatic type acquisition
/// is off: it would run npm and reach the network.
pub fn config_of(settings: &Value) -> Value {
    let memory = settings.get("tsserverMemory").and_then(Value::as_u64).unwrap_or(3072).clamp(512, 16384);
    json!({
        "hostInfo": "papote",
        "disableAutomaticTypingAcquisition": true,
        "maxTsServerMemory": memory,
        "preferences": {
            "includeCompletionsForModuleExports": false,
        },
    })
}

/// Finds the workspace's real folder and starts the server on it, initialised.
pub fn start(host: &mut dyn Host, settings: &Value) -> Result<Session, String> {
    let locate = Request::new("node", ["-p", "process.cwd()"]).cwd(WORKSPACE).timeout_ms(30_000);
    let output = host.run(&locate).map_err(|error| error.sentence("node", "typescript", WORKSPACE))?;
    if output.exit_code != Some(0) {
        return Err(format!("node could not tell the workspace's folder: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    let root = paths::root_of_cwd(&String::from_utf8_lossy(&output.stdout))?;
    let tsserver = if uses_project_typescript(settings) { None } else { Some(find_tsserver(host)?) };
    Session::launch(host, &["--stdio"], "typescript", root, initialization_options(settings, tsserver.as_deref()))
}
