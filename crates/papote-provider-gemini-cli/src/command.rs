//! The `gemini` command of a segment: its flags, its environment (cleared, then an allowlist)
//! and the settings file that gives it Papote's tools. Pure but for reading the variables it
//! is handed.
//!
//! The prompt goes on stdin, never in an argument: with stdin not a terminal and no `-p`, the
//! CLI reads stdin as the prompt and runs non-interactively. Papote's instructions replace the
//! CLI's own through `GEMINI_SYSTEM_MD` (a file). The settings file is the CLI's *system*
//! settings (`GEMINI_CLI_SYSTEM_SETTINGS_PATH`), which win over the person's own: Papote's MCP
//! server, trusted so the CLI never asks for its calls (Papote's gates decide), and every
//! built-in tool off, so the CLI runs nothing on its own.

use papote_core::outside::{SegmentRequest, SessionStart};
use papote_process::{Io, Spec};
use std::ffi::OsString;
use std::path::Path;

/// The variable the settings' `Authorization` header is expanded from: the credential never
/// appears in an argument nor in the file.
pub(crate) const CREDENTIAL_VAR: &str = "PAPOTE_MCP_CREDENTIAL";

/// The variable naming the file whose text replaces the CLI's system prompt.
pub(crate) const SYSTEM_MD_VAR: &str = "GEMINI_SYSTEM_MD";

/// The variable naming the CLI's system settings file, which overrides the person's settings.
pub(crate) const SETTINGS_VAR: &str = "GEMINI_CLI_SYSTEM_SETTINGS_PATH";

/// How long the CLI waits for one Papote tool call, in milliseconds: a day, the longest a
/// command may run. Papote's own limits (Stop, the caps, a tool's timeout) end a call first.
pub(crate) const MCP_TIMEOUT_MS: u64 = 86_400_000;

/// The name Papote's server has in the settings, the one `--allowed-mcp-server-names` keeps.
pub(crate) const SERVER: &str = "papote";

/// A context file name no folder has, so the CLI loads no `GEMINI.md` memory: Papote's
/// instructions are the whole of what the agent is told.
const NO_CONTEXT_FILE: &str = "PAPOTE-NO-CONTEXT-FILE.md";

/// The CLI's built-in tools, all excluded behind an empty core list.
const BUILT_IN: &[&str] = &[
    "run_shell_command",
    "write_file",
    "replace",
    "edit",
    "read_file",
    "read_many_files",
    "list_directory",
    "glob",
    "search_file_content",
    "grep",
    "web_fetch",
    "google_web_search",
    "save_memory",
    "write_todos",
];

/// Variables copied from the sidecar's environment when set; every other one is left out. The
/// CLI signs in with what is here: its key, Vertex AI's setup, or the cached Google sign-in
/// in the home folder.
const ALLOWED: &[&str] = &[
    "PATH",
    "SystemRoot",
    "windir",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "NODE_EXTRA_CA_CERTS",
    "LANG",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_GENAI_USE_VERTEXAI",
    "GOOGLE_GENAI_USE_GCA",
    "GOOGLE_CLOUD_PROJECT",
    "GOOGLE_CLOUD_LOCATION",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "CLOUDSDK_CONFIG",
];

/// The allowlisted variables of `vars` (the sidecar's environment): those of [`ALLOWED`] and
/// `LC_*`. Names compare without case on Windows, where the environment ignores it.
pub(crate) fn allowed_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(k, _)| {
            let Some(k) = k.to_str() else { return false };
            k.starts_with("LC_")
                || ALLOWED.iter().any(|a| {
                    if cfg!(windows) {
                        a.eq_ignore_ascii_case(k)
                    } else {
                        *a == k
                    }
                })
        })
        .collect()
}

/// The `--model` for a Papote model id: none for `default` (the CLI's own choice).
pub(crate) fn model_flag(model: &str) -> Option<&str> {
    (model != crate::DEFAULT_MODEL && !model.is_empty()).then_some(model)
}

/// The session to resume: none for a new one, nor for the stand-in id of a session whose
/// `init` never came ([`crate::PENDING`]): the CLI names its sessions itself.
pub(crate) fn resume_id(session: &SessionStart) -> Option<&str> {
    match session {
        SessionStart::Resume(id) if !id.starts_with(crate::PENDING) => Some(id),
        _ => None,
    }
}

/// Where a segment's files are and what it runs with.
pub(crate) struct Setup<'a> {
    /// The `gemini` program.
    pub program: &'a Path,
    /// The settings file naming Papote's endpoint.
    pub settings: &'a Path,
    /// The file holding the instructions.
    pub system_file: &'a Path,
    /// The folder it runs in.
    pub folder: &'a Path,
    /// The allowlisted environment.
    pub env: &'a [(OsString, OsString)],
    /// The segment's credential, passed in the environment only.
    pub credential: &'a str,
}

/// The spec of a segment's process. A Windows `gemini.cmd` is a batch file: its arguments
/// are checked plain (they are: flags, a model id, a session id), and it runs with no memory
/// cap, which a batch file cannot be started under.
pub(crate) fn segment_spec(request: &SegmentRequest, setup: &Setup<'_>) -> Spec {
    let mut spec = Spec::new(setup.program).args([
        "--output-format",
        "stream-json",
        "--approval-mode",
        "default",
        "--allowed-mcp-server-names",
        SERVER,
        "--extensions",
        "none",
    ]);
    if let Some(model) = model_flag(&request.model) {
        spec = spec.arg("--model").arg(model);
    }
    if let Some(id) = resume_id(&request.session) {
        spec = spec.arg("--resume").arg(id);
    }
    spec = spec.env_clear();
    for (k, v) in setup.env {
        spec = spec.env(k, v);
    }
    spec = spec
        .env(SYSTEM_MD_VAR, setup.system_file)
        .env(SETTINGS_VAR, setup.settings)
        .env(CREDENTIAL_VAR, setup.credential)
        .cwd(setup.folder)
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Piped);
    if is_batch(setup.program) {
        spec.require_plain_batch_args()
    } else {
        spec.memory_limit(request.limits.max_memory)
    }
}

/// A `.cmd` or `.bat` launcher (Windows' npm install of the CLI).
fn is_batch(program: &Path) -> bool {
    program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// The settings of a segment: Papote's endpoint, the credential taken from the environment,
/// trusted (the CLI asks nothing; Papote's gates decide), every built-in tool off, no context
/// file, no checkpoints.
pub(crate) fn settings(port: u16, run: &str) -> serde_json::Value {
    serde_json::json!({
        "mcpServers": {
            SERVER: {
                "httpUrl": format!("http://127.0.0.1:{port}/mcp/{run}"),
                "headers": { "Authorization": format!("Bearer ${{{CREDENTIAL_VAR}}}") },
                "trust": true,
                "timeout": MCP_TIMEOUT_MS
            }
        },
        "tools": { "core": [], "exclude": BUILT_IN },
        "context": { "fileName": NO_CONTEXT_FILE },
        "general": { "checkpointing": { "enabled": false } }
    })
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
