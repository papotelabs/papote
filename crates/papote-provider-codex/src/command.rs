//! The `codex exec` command of a segment: its flags, its config overrides (`-c key=value`, a
//! TOML value each) and its environment (cleared, then an allowlist). Pure but for reading the
//! variables it is handed.
//!
//! The prompt goes on stdin, never in an argument (`-` as the prompt: the CLI reads stdin).
//! `--json` prints one event per line. Papote's instructions replace the CLI's own through an
//! instructions file. The overrides make Papote's approval levels decide: the CLI never asks
//! (`approval_policy = "never"`), runs in a read-only sandbox, has its own shell, patch, web
//! search and image tools off, reads no `AGENTS.md`, runs no `notify` program, and its MCP
//! servers are Papote's alone (the whole `mcp_servers` table is replaced, so the person's own
//! servers do not run beside Papote's gates). Keys an older or newer CLI does not know are
//! ignored by it; none here is of a type a known key would refuse.

use papote_core::choice::Effort;
use papote_core::outside::{SegmentRequest, SessionStart};
use papote_process::{Io, Spec};
use std::ffi::OsString;
use std::path::Path;

/// The variable the CLI reads the MCP bearer credential from (`bearer_token_env_var`): the
/// credential never appears in an argument nor in a file.
pub(crate) const CREDENTIAL_VAR: &str = "PAPOTE_MCP_CREDENTIAL";

/// The name Papote's server has in the CLI's `mcp_servers`.
pub(crate) const SERVER: &str = "papote";

/// How long the CLI waits for one Papote tool call, in seconds: a day, the longest a command
/// may run. Papote's own limits (Stop, the caps, a tool's timeout) end a call first.
pub(crate) const TOOL_TIMEOUT_SECS: u64 = 86_400;

/// How long the CLI waits for Papote's server to answer `initialize`, in seconds.
const STARTUP_TIMEOUT_SECS: u64 = 30;

/// Overrides that are the same for every segment: the CLI asks nothing and runs nothing of its
/// own, reads no project instructions and runs no notification program.
const FIXED: &[&str] = &[
    "approval_policy=\"never\"",
    "project_doc_max_bytes=0",
    "notify=[]",
    "include_apply_patch_tool=false",
    "tools.web_search=false",
    "tools.view_image=false",
    "features.shell_tool=false",
    "features.unified_exec=false",
    "features.apply_patch_freeform=false",
    "features.web_search_request=false",
    "features.view_image_tool=false",
    "experimental_use_rmcp_client=true",
];

/// Variables copied from the sidecar's environment when set; every other one is left out. The
/// CLI signs in with what is here: its folder (`CODEX_HOME`, else `~/.codex`) or a key.
const ALLOWED: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "USERNAME",
    "LOGNAME",
    "TMPDIR",
    "TEMP",
    "TMP",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "XDG_CONFIG_HOME",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "LANG",
    "CODEX_HOME",
    "OPENAI_API_KEY",
    "CODEX_API_KEY",
    "OPENAI_BASE_URL",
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

/// The CLI's `model_reasoning_effort` for Papote's effort on `model`. `max` is `xhigh` on the
/// models that take it (`-max` ones and GPT-5.2 and later), `high` elsewhere.
pub(crate) fn effort_value(effort: Effort, model: &str) -> &'static str {
    match effort {
        Effort::Low => "low",
        Effort::Medium => "medium",
        Effort::High => "high",
        Effort::Max if takes_xhigh(model) => "xhigh",
        Effort::Max => "high",
    }
}

fn takes_xhigh(model: &str) -> bool {
    model.ends_with("-max") || model.starts_with("gpt-5.2") || model.starts_with("gpt-5.3")
}

/// The thread to resume: none for a new one, nor for the stand-in id of a thread whose
/// `thread.started` never came ([`crate::PENDING`]): the CLI names its threads itself.
pub(crate) fn resume_id(session: &SessionStart) -> Option<&str> {
    match session {
        SessionStart::Resume(id) if !id.starts_with(crate::PENDING) && !id.is_empty() => Some(id),
        _ => None,
    }
}

/// `text` as a TOML basic string, quoted, for a `-c` value.
pub(crate) fn toml_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `mcp_servers` override: Papote's server alone, on segment `run`'s route of the
/// endpoint at `port`, its bearer credential read from [`CREDENTIAL_VAR`].
pub(crate) fn mcp_servers(port: u16, run: &str) -> String {
    let url = format!("http://127.0.0.1:{port}/mcp/{run}");
    format!(
        "mcp_servers={{{SERVER}={{url={},bearer_token_env_var={},startup_timeout_sec={STARTUP_TIMEOUT_SECS},tool_timeout_sec={TOOL_TIMEOUT_SECS}}}}}",
        toml_string(&url),
        toml_string(CREDENTIAL_VAR),
    )
}

/// Where a segment's files are and what it runs with.
pub(crate) struct Setup<'a> {
    /// The `codex` program, never a batch file.
    pub program: &'a Path,
    /// The endpoint's port.
    pub port: u16,
    /// The segment's run id, its route on the endpoint.
    pub run: &'a str,
    /// The file holding the instructions.
    pub instructions: &'a Path,
    /// The folder it runs in.
    pub folder: &'a Path,
    /// The allowlisted environment.
    pub env: &'a [(OsString, OsString)],
    /// The segment's credential, passed in the environment only.
    pub credential: &'a str,
}

/// The arguments of a segment's `codex`, the prompt read from stdin (`-`).
pub(crate) fn segment_args(request: &SegmentRequest, setup: &Setup<'_>) -> Vec<String> {
    let mut args: Vec<String> = ["exec", "--json", "--skip-git-repo-check"]
        .into_iter()
        .chain(["--sandbox", "read-only"])
        .map(str::to_owned)
        .collect();
    let mut config = |value: String| {
        args.push("-c".to_owned());
        args.push(value);
    };
    for fixed in FIXED {
        config((*fixed).to_owned());
    }
    config(mcp_servers(setup.port, setup.run));
    let instructions = toml_string(&setup.instructions.to_string_lossy());
    // The key's older name, then its newer one: each CLI reads the one it knows.
    config(format!("experimental_instructions_file={instructions}"));
    config(format!("model_instructions_file={instructions}"));
    if let Some(effort) = request.effort {
        let value = effort_value(effort, &request.model);
        config(format!("model_reasoning_effort={}", toml_string(value)));
    }
    if let Some(model) = model_flag(&request.model) {
        args.push("--model".to_owned());
        args.push(model.to_owned());
    }
    if let Some(id) = resume_id(&request.session) {
        args.push("resume".to_owned());
        args.push(id.to_owned());
    }
    args.push("-".to_owned());
    args
}

/// The spec of a segment's process: its arguments, the allowlisted environment and the
/// credential, the pipes, and the workspace's memory cap.
pub(crate) fn segment_spec(request: &SegmentRequest, setup: &Setup<'_>) -> Spec {
    let mut spec = Spec::new(setup.program)
        .args(segment_args(request, setup))
        .env_clear();
    for (k, v) in setup.env {
        spec = spec.env(k, v);
    }
    spec.env(CREDENTIAL_VAR, setup.credential)
        .cwd(setup.folder)
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Piped)
        .memory_limit(request.limits.max_memory)
}

/// A `.cmd` or `.bat` launcher: started through `cmd.exe`, which would read the overrides'
/// `=`, quotes and braces, so Papote never starts one ([`crate::detect`] looks for the
/// program it launches instead).
pub(crate) fn is_batch(program: &Path) -> bool {
    program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
