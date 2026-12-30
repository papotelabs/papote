//! What differs between the language servers a plugin can drive: [`Server`]. A plugin writes one
//! unit type that implements it, and the rest of this crate ([`Session`], the tools, the
//! editor's handlers, [`Backend`](crate::backend::Backend)) is generic over it.

use serde_json::Value;

use crate::host::Host;
use crate::paths;
use crate::session::{Failure, Session};

/// One kind of language server, and how its plugin differs from the others.
pub trait Server: Sized + 'static {
    /// The server's name, in messages and as the `source` of a diagnostic that has none
    /// (`rust-analyzer`). Also the program it is started as, when the plugin starts it with
    /// [`Session::launch`].
    const NAME: &'static str;
    /// What it is busy doing, to finish "X is busy (…)" and "X is still …": `indexing or
    /// checking`, `loading the project`.
    const BUSY: &'static str;
    /// The plugin's name, as a title (`Rust`), in what the plugin tells the server.
    const PLUGIN: &'static str;
    /// The settings section the server reads its configuration under, when it pulls it with
    /// `workspace/configuration`. Then the configuration is its answer, and a change of it is
    /// announced with `workspace/didChangeConfiguration`. `None`: the server reads its
    /// configuration once, from `initializationOptions`, and every section it asks for is null.
    const CONFIG_SECTION: Option<&'static str> = None;
    /// Whether the server sends `experimental/serverStatus` (rust-analyzer does): it is then busy
    /// until it says it is quiescent, and not only while it reports `$/progress`.
    const SERVER_STATUS: bool = false;
    /// Whether a file that vanished from the disk also loses the diagnostics the server
    /// published for it, when the session closes it.
    const FORGET_CLOSED_DIAGNOSTICS: bool = false;

    /// Starts the server on the workspace, initialised (the plugin finds the project's root,
    /// then [`Session::launch`]es the server on it). `Err` says, for the agent, why it cannot.
    fn start(host: &mut dyn Host, settings: &Value) -> Result<Session<Self>, String>;

    /// The server's configuration from the plugin's settings.
    fn config_of(settings: &Value) -> Value;

    /// The `workspace` client capabilities `initialize` announces.
    fn workspace_capabilities() -> Value;

    /// The LSP language id `didOpen` carries for the file `path` (relative); `Err` says why the
    /// server is not told about that file.
    fn language_id(path: &str) -> Result<&'static str, String>;

    /// Whether `path` is a file this server handles: the editor asks nothing about any other.
    fn is_source(path: &str) -> bool;

    /// A path the agent gave, checked: relative to the workspace, `/`-separated, and of a file
    /// this server handles when it is strict about that.
    fn tool_path(path: &str) -> Result<String, String> {
        paths::checked(path)
    }

    /// Whether `c` is part of a name, for finding a symbol on a line as a whole word.
    fn is_ident(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    /// A diagnostic's code as text.
    fn code_of(item: &Value) -> Option<String> {
        match item.get("code") {
            Some(Value::String(code)) => Some(code.clone()),
            Some(Value::Number(code)) => Some(code.to_string()),
            _ => None,
        }
    }

    /// Run before a workspace-wide symbol search, to give the server what it needs to search.
    fn prepare_symbol_search(session: &mut Session<Self>, host: &dyn Host) -> Result<(), Failure> {
        let _ = (session, host);
        Ok(())
    }

    /// Acts on what the server said, run after the session read it: at each tick of the timer
    /// that reads its notifications, before an agent's tool, again while a tool about a place
    /// waits for the project ([`Readiness::Loading`](crate::session::Readiness)), and before an
    /// editor's call ([`crate::editor::tended`]). It is
    /// where a plugin sets the session's readiness and asks the server for what it will not do
    /// on its own (the Rust plugin's reload of a project it does not trust). `Err` stops the
    /// server, with why: the answer of the tool it ran for, and its next start checks again.
    fn tend(session: &mut Session<Self>, host: &dyn Host) -> Result<(), String> {
        let _ = (session, host);
        Ok(())
    }

    /// A note the `diagnostics` tool adds to an answer when the server is not busy.
    /// `only_file` says the answer is about one file.
    fn diagnostics_note(only_file: bool) -> Option<&'static str> {
        let _ = only_file;
        None
    }
}
