//! What a plugin gives Files' editor through its slots (wiki: Code editor widget, Extension
//! points): `files.editor.definition`, `.typeDefinition`, `.implementation`, `.references`,
//! `files.editor.hover`, `.diagnostics`, `.completion` and `.signature`. The core calls a handler
//! with `{ workspace, slot, args }`; `args` holds `path`, `version`, `rev` and, for a place,
//! `position` (`line` from 1, `col` from 0 in UTF-16 units; `trigger` too, for completion and
//! signature). Each answers `{ items, rev }` (completion adds `incomplete`, signature
//! `activeSignature`). It reads the saved file, or, for a live call (`args.text`, the unsaved
//! text), tells the server that text first; live diagnostics then wait for the server's list for it.
//!
//! The editor never waits long: a busy server answers no item rather than an error. So does a
//! question about the project while the plugin says it is not loaded ([`Readiness`]): the server
//! is not asked, since it would answer nothing as if final. The editor's slots have no "not yet"
//! of their own but completion's `incomplete` (ask again), which that answer carries while the
//! project loads, and not once it failed to load.

use std::time::Duration;

use serde_json::{Value, json};

use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Readiness, Session};

mod completions;
mod formatting;
mod navigation;
mod outline;
mod position;
mod refactor;

use completions::{completion, signature};
use formatting::{folding, format, format_on_save, inlay_hints};
use navigation::{diagnostics, highlights, hover, jump, references};
use outline::symbols;
pub use outline::workspace_symbols;
use refactor::{actions, rename};

/// The longest wait for an editor's question: the person is looking at the screen.
pub const EDITOR_TIMEOUT: Duration = Duration::from_secs(3);

/// The handlers the manifest names.
pub const HANDLERS: [&str; 17] = [
    "definition",
    "typeDefinition",
    "implementation",
    "references",
    "hover",
    "diagnostics",
    "completion",
    "signature",
    "rename",
    "actions",
    "symbols",
    "highlights",
    "workspaceSymbols",
    "format",
    "inlayHints",
    "folding",
    "formatOnSave",
];

/// The one handler that is about no file (`files.symbols`: `args { query, limit? }`).
pub const WORKSPACE_SYMBOLS: &str = "workspaceSymbols";

/// The handlers that read the file alone, answered while the project is not loaded: its
/// formatting, outline, folds and diagnostics. The others ask about the project.
const ABOUT_THE_FILE: [&str; 5] = [
    "format",
    FORMAT_ON_SAVE,
    "symbols",
    "folding",
    "diagnostics",
];

/// The save chain's handler (`files.save.transform`): `args { path, text, .. }` in, the same
/// object with the formatted `text` out. It never fails: the text comes back as it was.
pub const FORMAT_ON_SAVE: &str = "formatOnSave";

/// The longest wait for a format on save (the save is waiting, the chain's call has 10 s).
const FORMAT_SAVE_TIMEOUT: Duration = Duration::from_secs(5);
/// The text changes of one `format`, the inlay hints and the folding ranges one answer carries
/// at most.
const MAX_FORMAT_EDITS: usize = 5000;
const MAX_HINTS: usize = 5000;
const MAX_FOLDS: usize = 5000;

/// The longest wait for a workspace symbol search (the slot call has 10 s).
const WORKSPACE_TIMEOUT: Duration = Duration::from_secs(5);
/// The workspace symbols one answer lists by default, and at most.
const DEFAULT_SYMBOLS: u64 = 100;
const MAX_WORKSPACE_SYMBOLS: u64 = 500;
/// The symbols of one file's outline, and its deepest nesting, one answer carries at most.
const MAX_SYMBOLS: usize = 5000;
const MAX_DEPTH: usize = 32;
/// The marks one answer of `highlights` carries at most.
const MAX_HIGHLIGHTS: usize = 2000;

/// The most files, and changes in one file, a rename or an action lists: more is cut, and the
/// answer says it is partial.
const MAX_EDIT_FILES: usize = 200;
const MAX_FILE_CHANGES: usize = 5000;
/// The code actions one answer lists at most, and the server's the editor looks at.
const MAX_ACTIONS: usize = 50;
const MAX_CANDIDATES: usize = 100;
/// The time `actions` has in all (the call has 10 s), resolving included.
const ACTIONS_BUDGET: Duration = Duration::from_secs(9);

/// The completion items one answer lists at most.
pub const MAX_COMPLETIONS: usize = 200;
/// The signatures, and the parameters of each, one answer lists at most.
const MAX_SIGNATURES: usize = 20;
const MAX_PARAMETERS: usize = 100;

/// The longest line text a reference carries.
const MAX_TEXT: usize = 200;

/// The file an editor call is about, when the server `S` handles it ([`Server::is_source`]).
pub fn source_path<S: Server>(params: &Value) -> Result<Option<String>, String> {
    let path = params
        .pointer("/args/path")
        .and_then(Value::as_str)
        .ok_or("args.path is required")?;
    let path = paths::checked(path)?;
    Ok(S::is_source(&path).then_some(path))
}

/// `{ items: [], rev }`: nothing to say.
pub fn none(params: &Value) -> Value {
    json!({ "items": [], "rev": params.pointer("/args/rev") })
}

/// [`Server::tend`] before an editor's call, as before an agent's tool, on what the server has
/// written so far, read first; when it refuses, the server is stopped and the refusal is the
/// answer. Then whether the project is loaded.
pub fn tended<S: Server>(session: &mut Session<S>, host: &dyn Host) -> Result<bool, String> {
    session.pump(0);
    S::tend(session, host).inspect_err(|why| session.stop_because(why))?;
    Ok(*session.readiness() == Readiness::Ready)
}

/// What a handler about the project answers while it is not loaded: no item, with `incomplete`
/// for completion while it loads (the editor asks again), never once it failed to load (it would
/// ask for ever). The unsaved text of a live call is still told, so the server holds it once the
/// project is loaded.
fn not_yet<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    method: &str,
    path: &str,
    params: &Value,
) -> Result<Value, Failure> {
    if params
        .pointer("/args/text")
        .is_some_and(|text| !text.is_null())
    {
        position::synced(session, host, path, params)?;
    }
    let mut answer = none(params);
    if method == "completion" && session.readiness().is_loading() {
        answer["incomplete"] = json!(true);
    }
    Ok(answer)
}

/// Answers handler `method` about the source file `path`, after [`tended`]. The save chain's
/// handler never fails: a refusal, or a stopped server, gives the text back as it was.
pub fn call<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    method: &str,
    path: &str,
    params: &Value,
) -> Result<Value, String> {
    let ready = match tended(session, host) {
        Ok(ready) => ready,
        Err(why) if method == FORMAT_ON_SAVE => {
            eprintln!("{}: not formatted on save: {why}", S::NAME);
            return Ok(params.get("args").cloned().unwrap_or_else(|| json!({})));
        }
        Err(why) => return Err(why),
    };
    let answer = match method {
        _ if !ready && !ABOUT_THE_FILE.contains(&method) => {
            not_yet(session, host, method, path, params)
        }
        "completion" => completion(session, host, path, params),
        "signature" => signature(session, host, path, params),
        "rename" => rename(session, host, path, params),
        "actions" => actions(session, host, path, params),
        FORMAT_ON_SAVE => Ok(format_on_save(session, host, path, params)),
        _ => {
            let items = match method {
                "definition" => jump(session, host, "textDocument/definition", path, params),
                "typeDefinition" => {
                    jump(session, host, "textDocument/typeDefinition", path, params)
                }
                "implementation" => {
                    jump(session, host, "textDocument/implementation", path, params)
                }
                "references" => references(session, host, path, params),
                "hover" => hover(session, host, path, params),
                "diagnostics" => diagnostics(session, host, path, params),
                "symbols" => symbols(session, host, path, params),
                "highlights" => highlights(session, host, path, params),
                "format" => format(session, host, path, params),
                "inlayHints" => inlay_hints(session, host, path, params),
                "folding" => folding(session, host, path, params),
                _ => return Err(format!("no handler {method}")),
            };
            items.map(|items| json!({ "items": items, "rev": params.pointer("/args/rev") }))
        }
    };
    match answer {
        Ok(answer) => Ok(answer),
        Err(Failure::Busy) => Ok(none(params)),
        Err(failure) => Err(failure.message::<S>()),
    }
}
