//! typescript-language-server as a [`Server`] of `papote-plugin-common`: how it is found and
//! started, its configuration, and what sets it apart from other servers. The LSP session itself
//! is the common crate's.
//!
//! **Started without its `.cmd`, outside the repository.** npm installs the server on Windows as
//! a `.cmd` shim that runs `node`; `cmd.exe` looks for that `node` in the current folder first,
//! so a shim started in the workspace would run a cloned repository's own `node.cmd` or
//! `node.exe` as the person. The plugin runs nothing in the workspace: one `node` probe in its
//! own folder finds the workspace's real folder, the server's `.js` entry (its package's `bin`)
//! and the TypeScript beside it, from the granted programs' folders only; then the granted
//! `node` runs that `.js` with `--stdio`, in the plugin's folder too.
//!
//! Unlike rust-analyzer, typescript-language-server sends no `experimental/serverStatus`: it is
//! busy while it reports `$/progress` (loading a project), and idle otherwise.

use std::time::Duration;

use papote_language_server_plugin::budget;
use papote_language_server_plugin::launch::{DATA, launch, not_found, program_state};
use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_common::session::{Failure, Session};
use papote_plugin_sdk::programs::{ProgramState, Request};
use serde_json::{Value, json};

use crate::paths;
use crate::tools;

/// The server's name, in messages, and the program whose folder holds its install.
pub const SERVER: &str = "typescript-language-server";

/// The longest the probe may take, when the call's budget leaves that much.
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// typescript-language-server.
pub struct TypeScriptServer;

impl Server for TypeScriptServer {
    const NAME: &'static str = SERVER;
    const BUSY: &'static str = "loading the project";
    const PLUGIN: &'static str = "TypeScript";
    const FORGET_CLOSED_DIAGNOSTICS: bool = true;

    fn start(host: &mut dyn Host, settings: &Value) -> Result<Session<Self>, String> {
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
    fn prepare_symbol_search(session: &mut Session<Self>, host: &dyn Host) -> Result<(), Failure> {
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

/// Run by `node -e` in the plugin's folder, with the workspace's folder as its argument. Prints
/// `{ root, server, tsserver }`: the workspace's real folder; the `.js` the `bin` of the
/// typescript-language-server package names, the package found from the folders on the PATH (the
/// runner's PATH holds the granted programs' folders only) that hold the program, its link
/// followed; the `tsserver.js` of the TypeScript beside that package. `null` for what is not
/// found. Never looks in the workspace.
pub const PROBE: &str = "const fs=require('fs'),path=require('path'),NAME='typescript-language-server';\
const real=p=>{try{return fs.realpathSync(p)}catch{return null}};\
const read=p=>{try{return JSON.parse(fs.readFileSync(p,'utf8'))}catch{return null}};\
const pkgFrom=start=>{for(let dir=start,i=0;i<8;i++){\
const own=read(path.join(dir,'package.json'));if(own&&own.name===NAME)return dir;\
const nested=path.join(dir,'node_modules',NAME);if(read(path.join(nested,'package.json')))return nested;\
const up=path.dirname(dir);if(up===dir)break;dir=up}return null};\
const out={root:real(process.argv[1]),server:null,tsserver:null},starts=[];\
for(const dir of (process.env.PATH||'').split(path.delimiter).filter(Boolean))for(const name of [NAME,NAME+'.cmd']){\
const file=path.join(dir,name);if(!fs.existsSync(file))continue;const target=real(file);if(target)starts.push(path.dirname(target));starts.push(dir)}\
for(const start of starts){const pkg=pkgFrom(start);const meta=pkg&&read(path.join(pkg,'package.json'));if(!meta)continue;\
const bin=typeof meta.bin==='string'?meta.bin:meta.bin&&meta.bin[NAME];const entry=bin&&real(path.join(pkg,bin));\
if(entry){out.server=entry;starts.unshift(pkg);break}}\
for(const start of starts){try{out.tsserver=require.resolve('typescript/lib/tsserver.js',{paths:[start]});break}catch{}}\
console.log(JSON.stringify(out))";

/// The probe found no server. A tool answers it whole; the Diagnostics panel, whose title says the
/// server is not installed, shows it from "Install it" on (the shared `Watching` leaves out the
/// first sentence). The server is looked for in the folders of the programs Detect recorded: hence
/// Detect again, then the panel's Retry. A server not granted or blocked says so instead ([`start`]).
pub const NO_SERVER: &str = "typescript-language-server was not found. Install it with TypeScript, globally: \
     `npm install -g typescript-language-server typescript`. Then press Detect again under What it may touch \
     in Settings › Plugins › TypeScript, then press Retry.";
/// The probe found no TypeScript beside the server: not installed, too.
pub const NO_TYPESCRIPT: &str = "No TypeScript was found beside typescript-language-server. Install both globally: \
     `npm install -g typescript-language-server typescript`. Or, for a project you trust, turn on \
     \"Use the project's own TypeScript\" in the TypeScript plugin's settings.";

/// What the probe found: the workspace's folder on the host, the server's `.js` and the global
/// `tsserver.js`, all `/`-separated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub root: String,
    pub server: String,
    pub tsserver: Option<String>,
}

/// Runs the probe, in the plugin's folder.
pub fn probe(host: &mut dyn Host) -> Result<Found, String> {
    let request = Request::new("node", ["-e", PROBE, "${workspace}"]).timeout_ms(budget::step_ms(PROBE_TIMEOUT));
    let output = host.run(&request).map_err(|error| error.sentence("node", "TypeScript", DATA))?;
    if output.timed_out {
        return Err("node took too long to find typescript-language-server: try again".to_owned());
    }
    let printed = serde_json::from_slice::<Value>(&output.stdout).ok().filter(|_| output.exit_code == Some(0));
    let Some(printed) = printed else {
        return Err(format!("node could not look for typescript-language-server: {}", String::from_utf8_lossy(&output.stderr).trim()));
    };
    found(&printed)
}

/// A probe's failure, said again when it found no server because the server's program is not
/// granted or blocked (`state`, asked quietly): the probe sees only the granted programs' folders.
pub fn unfound(reason: String, state: ProgramState) -> String {
    if reason == NO_SERVER { not_found(SERVER, "TypeScript", state, NO_SERVER) } else { reason }
}

/// The probe's answer read: the server and TypeScript are taken only from outside the workspace.
pub fn found(printed: &Value) -> Result<Found, String> {
    let root = paths::root_of(printed["root"].as_str().unwrap_or_default()).map_err(|_| "node could not read the workspace's folder".to_owned())?;
    let outside = |path: &str| {
        let path = path.replace('\\', "/");
        papote_plugin_common::paths::relative(&root, &path).is_none().then_some(path)
    };
    let server = printed["server"].as_str().ok_or(NO_SERVER)?;
    let server = outside(server)
        .ok_or_else(|| format!("typescript-language-server was found inside the workspace ({server}): the plugin runs only one installed outside it."))?;
    let tsserver = printed["tsserver"].as_str().and_then(outside);
    Ok(Found { root, server, tsserver })
}

/// Whether the person lets the server load the project's own TypeScript (`useProjectTypescript`,
/// a `sensitive` setting: a repository's settings file cannot turn it on by itself).
pub fn uses_project_typescript(settings: &Value) -> bool {
    settings.get("useProjectTypescript").and_then(Value::as_bool).unwrap_or(false)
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
    json!({ "hostInfo": "papote", "disableAutomaticTypingAcquisition": true, "maxTsServerMemory": memory })
}

/// Finds the server and starts it on the workspace, initialised: `node <server .js> --stdio`,
/// in the plugin's folder, with the global TypeScript unless the person allows the project's.
pub fn start(host: &mut dyn Host, settings: &Value) -> Result<Session<TypeScriptServer>, String> {
    let found = probe(host).map_err(|reason| unfound(reason, program_state(SERVER)))?;
    let tsserver = if uses_project_typescript(settings) { None } else { Some(found.tsserver.ok_or(NO_TYPESCRIPT)?) };
    let request = Request::new("node", [found.server.as_str(), "--stdio"]);
    launch(host, request, "TypeScript", found.root, initialization_options(settings, tsserver.as_deref()))
}
