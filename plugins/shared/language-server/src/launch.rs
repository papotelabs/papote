//! A server started from a request the plugin builds, and initialised. The common crate's
//! `Session::launch` starts the program named after the server in the workspace folder; a
//! plugin that must choose the program, its folder or its variables (a server's `.js` run by
//! `node`, a folder that is not the repository) starts it here.

use std::time::Duration;

use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_common::session::Session;
use papote_plugin_sdk::programs::{ProgramState, Request};
use serde_json::Value;

use crate::budget;

/// The longest wait for the answer to `initialize`, when the call's budget leaves that much.
const INITIALIZE: Duration = Duration::from_secs(20);
/// The folder a program runs in when its request names none.
pub const DATA: &str = "/data";

/// Why a probe did not find `program`, from how it stands for the plugin (`state`): `missing`
/// when it may run (so it is not installed), else that it is not granted or blocked, with what
/// to press. A probe sees only the folders of the programs Papote lets the plugin run.
pub fn not_found(program: &str, plugin: &str, state: ProgramState, missing: &str) -> String {
    let grants = format!("under What it may touch in Settings › Plugins › {plugin}");
    match state {
        ProgramState::Ready | ProgramState::Missing => missing.to_owned(),
        ProgramState::NotGranted => format!("{program} is not granted to {plugin}: press Grant again beside program:{program} {grants}, then press Retry"),
        ProgramState::Blocked => {
            format!("{program} is blocked for {plugin}: press Unblock beside program:{program}, then Grant again, {grants}, then press Retry")
        }
    }
}

/// How `program` stands for the plugin, asked quietly: unlike a run, the question raises no
/// refusal for the person. Outside the component (native tests) it reads as ready.
pub fn program_state(program: &str) -> ProgramState {
    #[cfg(target_arch = "wasm32")]
    return papote_plugin_sdk::programs::state(program);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = program;
        ProgramState::Ready
    }
}

/// Starts `request`, the server, and initialises it on `root` (the project's folder on the
/// host, `/`-separated) with `config`. `plugin` names the plugin in the sentence that says a
/// program is not granted. The server lives as long as the runner allows: the plugin stops it.
/// On failure the server is stopped and the `Err` says why, for the agent.
pub fn launch<S: Server>(host: &mut dyn Host, request: Request, plugin: &str, root: String, config: Value) -> Result<Session<S>, String> {
    let request = request.timeout_ms(u32::MAX);
    let folder = request.cwd.clone().unwrap_or_else(|| DATA.to_owned());
    let pipe = host.spawn(&request).map_err(|error| error.sentence(&request.program, plugin, &folder))?;
    let mut session = Session::new(pipe, root, config);
    match session.initialize(budget::step(INITIALIZE)) {
        Ok(()) => Ok(session),
        Err(failure) => {
            session.stop();
            Err(format!("{} did not start: {}", S::NAME, failure.message::<S>()))
        }
    }
}
