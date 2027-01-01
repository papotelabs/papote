//! The `claude -p` command of a segment: its flags, its environment (cleared, then an
//! allowlist) and its folder (wiki: Claude Code provider › The process). Pure but for reading
//! the variables it is handed.

use crate::TOOL_SEARCH;
use crate::tmp::TMP_VAR;
use papote_core::choice::Effort;
use papote_core::outside::{SegmentRequest, SessionStart};
use papote_process::{Io, Spec};
use std::ffi::OsString;
use std::path::Path;

pub(crate) use papote_provider_cli_common::command::CREDENTIAL_VAR;

/// Variables copied from the sidecar's environment when set, besides the common ones
/// ([`papote_provider_cli_common::command::allowed_env`]); every other one is left out,
/// `ANTHROPIC_API_KEY` first (in `-p` mode a set key replaces the subscription), and the
/// `CLAUDECODE`/`CLAUDE_CODE_*` variables of a session that started Papote.
const ALLOWED: &[&str] = &["CLAUDE_CONFIG_DIR"];

/// How long Claude Code waits for one Papote tool call, in milliseconds: a day, the longest a
/// command may run (`papote.run_trimmed`'s `timeoutSeconds`). Left unset, Claude Code gives up
/// on a long call (a nested `papote.call_agent`, a build) with "The operation timed out." while
/// Papote still runs it, and every later call waits behind it and times out too. Papote's own
/// limits (Stop, the per-turn cap, a tool's own timeout) end a call before this does.
///
/// It is the value of two limits: `MCP_TOOL_TIMEOUT`, the whole time a call may take, and
/// `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT`, the time a call may stay silent (five minutes when
/// unset: "sent no response or progress for 300s; aborting"). The endpoint also sends progress
/// while a call runs ([`crate::mcp_beat`]), which a `claude` that does not read the second
/// variable still counts.
pub(crate) const MCP_TOOL_TIMEOUT_MS: &str = "86400000";

/// Set on every segment: no `CLAUDE.md` memory (a second line behind `--setting-sources ""`),
/// no memory files written, no background work that keeps `-p` alive after the answer, and
/// Papote's tool calls waited on as long as they run, silent or not ([`MCP_TOOL_TIMEOUT_MS`]).
pub(crate) const SET: &[(&str, &str)] = &[
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1"),
    ("MCP_TOOL_TIMEOUT", MCP_TOOL_TIMEOUT_MS),
    ("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", MCP_TOOL_TIMEOUT_MS),
];

/// The allowlisted variables of `vars` (the sidecar's environment): the common ones, those of
/// [`ALLOWED`] and `LC_*`.
pub(crate) fn allowed_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    papote_provider_cli_common::command::allowed_env(vars, ALLOWED)
}

/// Instructions longer than this go in a file (`--system-prompt-file`, a flag `--help` does
/// not list but 2.1.319 takes): Windows caps a command line near 32,767 characters.
pub(crate) const INLINE_SYSTEM_MAX: usize = 24_000;

/// The `--model` for a Papote model id: none for `default` (the plan's default model).
pub(crate) fn model_flag(model: &str) -> Option<&str> {
    papote_provider_cli_common::command::model_flag(model, "default")
}

/// Where a segment's files are and what it runs with.
pub(crate) struct Setup<'a> {
    /// The `claude` program.
    pub program: &'a Path,
    /// The file naming Papote's endpoint.
    pub mcp_config: &'a Path,
    /// The file holding the instructions, when they are too long for an argument.
    pub system_file: Option<&'a Path>,
    /// The folder it runs in.
    pub folder: &'a Path,
    /// The conversation's temporary folder, Claude Code's `CLAUDE_CODE_TMPDIR`.
    pub tmp: &'a Path,
    /// The allowlisted environment.
    pub env: &'a [(OsString, OsString)],
    /// The segment's credential, passed in the environment only.
    pub credential: &'a str,
}

/// Whether a segment of `request` runs with Claude Code's tool search on: when it has tools.
/// One with none (a title, a summary) has nothing to defer and runs with every built-in off.
pub(crate) fn searches(request: &SegmentRequest) -> bool {
    !request.tools.is_empty()
}

/// The spec of a segment's process. `request` is the segment as it is sent
/// ([`crate::kept::planned`]): its system prompt is the session's first.
pub(crate) fn segment_spec(request: &SegmentRequest, setup: &Setup<'_>) -> Spec {
    let Setup {
        program,
        mcp_config,
        system_file,
        folder,
        tmp,
        env,
        credential,
    } = *setup;
    // The built-in tools left on: none, or the tool search alone, which needs no
    // `--allowedTools` of its own under `dontAsk` (checked on 2.1.358).
    let builtin = if searches(request) { TOOL_SEARCH } else { "" };
    let mut spec = Spec::new(program)
        .args([
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--tools",
            builtin,
            "--allowedTools",
            "mcp__papote",
            "--permission-mode",
            "dontAsk",
            "--permission-prompts",
            "none",
            "--system-prompt-snapshot",
            "off",
            // A `prompt_suggestion` line after the result: the person's likely next message.
            "--prompt-suggestions",
            "true",
            // The person's messages as stream-json user lines on stdin, which stays open: one
            // queued while the segment runs is read between two steps of the same turn.
            "--input-format",
            "stream-json",
            // Each user line is echoed on stdout when read: the engine records it read there.
            "--replay-user-messages",
        ])
        .arg("--mcp-config")
        .arg(mcp_config);
    spec = match system_file {
        Some(file) => spec.arg("--system-prompt-file").arg(file),
        None => spec.arg("--system-prompt").arg(&request.system),
    };
    if let Some(model) = model_flag(&request.model) {
        spec = spec.arg("--model").arg(model);
    }
    // Passed for a model declared to take effort, even when none is set: Claude Code's own
    // default is not reported, so the shell could not say it. A model not listed takes none.
    let takes_effort = crate::models()
        .iter()
        .any(|m| m.id == request.model && m.takes_effort);
    if let Some(effort) = request
        .effort
        .or(takes_effort.then_some(crate::DEFAULT_EFFORT))
    {
        spec = spec.arg("--effort").arg(effort_flag(effort));
    }
    // No budget: the turn has no cost cap, so Claude Code gets no backstop either.
    if let Some(budget) = request.budget_micros {
        spec = spec
            .arg("--max-budget-usd")
            .arg(format!("{:.6}", budget as f64 / 1_000_000.0));
    }
    spec = match &request.session {
        SessionStart::New(id) => spec.arg("--session-id").arg(id),
        // Never for a secret conversation: Papote resends its whole history each segment.
        SessionStart::Resume(id) if !request.secret => spec.arg("--resume").arg(id),
        SessionStart::Resume(id) => spec.arg("--session-id").arg(id),
    };
    // A secret conversation leaves no session file of Claude Code's behind.
    if request.secret {
        spec = spec.arg("--no-session-persistence");
    }
    spec = spec.env_clear();
    for (k, v) in env.iter() {
        spec = spec.env(k, v);
    }
    for (k, v) in SET {
        spec = spec.env(k, v);
    }
    spec.env(TMP_VAR, tmp)
        .env(CREDENTIAL_VAR, credential)
        .cwd(folder)
        // The Job object's hard cap on Windows, behind the segment's own readings.
        .memory_limit(request.limits.max_memory)
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Piped)
}

fn effort_flag(effort: Effort) -> &'static str {
    effort.as_str()
}

/// The MCP config of a segment: Papote's endpoint, the credential taken from the environment.
/// With tool search on (`search`: [`searches`]), the server's tools are loaded upfront
/// (`alwaysLoad`) but those its list defers ([`crate::mcp_list`]); else it is left to say
/// nothing of it, as before.
pub(crate) fn mcp_config(port: u16, run: &str, search: bool) -> serde_json::Value {
    let mut config = serde_json::json!({
        "mcpServers": {
            "papote": {
                "type": "http",
                "url": format!("http://127.0.0.1:{port}/mcp/{run}"),
                "headers": { "Authorization": format!("Bearer ${{{CREDENTIAL_VAR}}}") }
            }
        }
    });
    if search {
        config["mcpServers"]["papote"]["alwaysLoad"] = true.into();
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::ids::{IdGen, RunId};

    struct One;
    impl IdGen for One {
        fn ulid(&self) -> String {
            "01ARZ3NDEKTSV4RRFFQ69G5FAV".into()
        }
    }

    pub(super) fn request(session: SessionStart, model: &str) -> SegmentRequest {
        SegmentRequest {
            run: RunId::generate(&One),
            conversation: papote_core::ids::ConversationId::generate(&One),
            agent: "assistant".into(),
            model: model.into(),
            effort: Some(Effort::High),
            system: "Be brief.".into(),
            prompt: "secret plans".into(),
            images: Vec::new(),
            session,
            working_folder: None,
            tools: Vec::new(),
            budget_micros: Some(2_500_000),
            limits: Default::default(),
            slot_wait: Default::default(),
            secret: false,
        }
    }

    pub(super) fn args(spec: &Spec) -> Vec<String> {
        spec.arg_list()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    pub(super) fn spec_without_env_or_system_file(request: &SegmentRequest) -> Spec {
        segment_spec(
            request,
            &Setup {
                program: Path::new("claude.exe"),
                mcp_config: Path::new("cfg.json"),
                system_file: None,
                folder: Path::new("."),
                tmp: Path::new("tmp"),
                env: &[],
                credential: "cred",
            },
        )
    }

    pub(super) fn value_after(args: &[String], flag: &str) -> Option<String> {
        args.iter()
            .position(|x| x == flag)
            .map(|i| args[i + 1].clone())
    }

    #[test]
    fn a_first_segment_names_its_session_and_never_carries_the_prompt() {
        let env = vec![("PATH".into(), "p".into())];
        let spec = segment_spec(
            &request(SessionStart::New("u-1".into()), "default"),
            &Setup {
                program: Path::new("claude.exe"),
                mcp_config: Path::new("cfg.json"),
                system_file: None,
                folder: Path::new("."),
                tmp: Path::new("tmp"),
                env: &env,
                credential: "cred",
            },
        );
        let a = args(&spec);
        assert_eq!(a[0], "-p");
        for flag in ["--strict-mcp-config", "--disable-slash-commands", "dontAsk"] {
            assert!(a.iter().any(|x| x == flag), "{flag} in {a:?}");
        }
        let at = |f: &str| a.iter().position(|x| x == f).map(|i| a[i + 1].clone());
        assert_eq!(at("--session-id").as_deref(), Some("u-1"));
        assert_eq!(at("--tools").as_deref(), Some(""));
        assert_eq!(at("--setting-sources").as_deref(), Some(""));
        assert_eq!(at("--effort").as_deref(), Some("high"));
        assert_eq!(at("--max-budget-usd").as_deref(), Some("2.500000"));
        assert_eq!(at("--prompt-suggestions").as_deref(), Some("true"));
        assert_eq!(at("--model"), None, "default leaves the plan's model");
        assert!(!a.iter().any(|x| x.contains("secret") || x.contains("cred")));
        assert_eq!(
            at("--input-format").as_deref(),
            Some("stream-json"),
            "the person's messages are stream-json lines, with or without images"
        );
        assert!(a.iter().any(|x| x == "--replay-user-messages"));
        assert_eq!(spec.env_var("CLAUDE_CODE_TMPDIR"), Some("tmp".as_ref()));
        assert_eq!(
            spec.env_var("MCP_TOOL_TIMEOUT"),
            Some(MCP_TOOL_TIMEOUT_MS.as_ref()),
            "a long Papote call is waited on, not dropped"
        );
        assert_eq!(
            spec.env_var("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT"),
            Some(MCP_TOOL_TIMEOUT_MS.as_ref()),
            "nor is a call that stays silent for five minutes"
        );
        assert_eq!(spec.memory_limit_bytes(), Some(4096 * 1024 * 1024));
    }

    #[test]
    fn a_turn_with_no_cost_cap_passes_no_budget() {
        let mut uncapped = request(SessionStart::New("u-1".into()), "default");
        uncapped.budget_micros = None;
        let spec = segment_spec(
            &uncapped,
            &Setup {
                program: Path::new("claude.exe"),
                mcp_config: Path::new("cfg.json"),
                system_file: None,
                folder: Path::new("."),
                tmp: Path::new("tmp"),
                env: &[],
                credential: "cred",
            },
        );
        assert!(!args(&spec).iter().any(|x| x == "--max-budget-usd"));
    }

    #[test]
    fn no_effort_sends_the_default_effort_each_model_announces() {
        let env = Vec::new();
        for model in crate::models() {
            let mut unset = request(SessionStart::New("u-1".into()), &model.id);
            unset.effort = None;
            let spec = segment_spec(
                &unset,
                &Setup {
                    program: Path::new("claude.exe"),
                    mcp_config: Path::new("cfg.json"),
                    system_file: None,
                    folder: Path::new("."),
                    tmp: Path::new("tmp"),
                    env: &env,
                    credential: "cred",
                },
            );
            let a = args(&spec);
            let sent = a
                .iter()
                .position(|x| x == "--effort")
                .and_then(|i| a.get(i + 1))
                .cloned();
            assert_eq!(
                sent.as_deref(),
                model.default_effort.map(Effort::as_str),
                "{}: the shell shows the effort that is sent",
                model.id
            );
        }
    }

    #[test]
    fn no_effort_for_an_unlisted_model_sends_none() {
        let env = Vec::new();
        let mut unset = request(SessionStart::New("u-1".into()), "claude-haiku-4-5");
        unset.effort = None;
        let spec = segment_spec(
            &unset,
            &Setup {
                program: Path::new("claude.exe"),
                mcp_config: Path::new("cfg.json"),
                system_file: None,
                folder: Path::new("."),
                tmp: Path::new("tmp"),
                env: &env,
                credential: "cred",
            },
        );
        assert!(!args(&spec).iter().any(|x| x == "--effort"));
    }

    #[test]
    fn images_keep_stdin_stream_json() {
        let mut with_image = request(SessionStart::Resume("u-1".into()), "haiku");
        with_image.images = vec![papote_core::outside::SegmentImage {
            mime: papote_core::attachment::ImageMime::Png,
            data: b"png".to_vec(),
        }];
        let a = args(&spec_without_env_or_system_file(&with_image));
        let at = |f: &str| value_after(&a, f);
        assert_eq!(at("--input-format").as_deref(), Some("stream-json"));
        assert_eq!(at("--output-format").as_deref(), Some("stream-json"));
        assert_eq!(at("--resume").as_deref(), Some("u-1"));
    }

    #[test]
    fn a_later_segment_resumes_on_the_alias() {
        let spec =
            spec_without_env_or_system_file(&request(SessionStart::Resume("u-1".into()), "haiku"));
        let a = args(&spec);
        let at = |f: &str| value_after(&a, f);
        assert_eq!(at("--resume").as_deref(), Some("u-1"));
        assert_eq!(at("--model").as_deref(), Some("haiku"));
        assert_eq!(at("--session-id"), None);
    }

    #[test]
    fn a_secret_segment_keeps_no_session_and_never_resumes() {
        for session in [
            SessionStart::New("u-1".into()),
            SessionStart::Resume("u-1".into()),
        ] {
            let mut secret = request(session, "haiku");
            secret.secret = true;
            let a = args(&spec_without_env_or_system_file(&secret));
            assert!(a.iter().any(|x| x == "--no-session-persistence"));
            assert!(!a.iter().any(|x| x == "--resume"), "never resumed: {a:?}");
        }
        let plain = args(&spec_without_env_or_system_file(&request(
            SessionStart::New("u-1".into()),
            "haiku",
        )));
        assert!(!plain.iter().any(|x| x == "--no-session-persistence"));
    }

    #[test]
    fn long_instructions_go_in_a_file() {
        let setup = Setup {
            program: Path::new("claude.exe"),
            mcp_config: Path::new("cfg.json"),
            system_file: Some(Path::new("r_1.prompt.txt")),
            folder: Path::new("."),
            tmp: Path::new("tmp"),
            env: &[],
            credential: "cred",
        };
        let a = args(&segment_spec(
            &request(SessionStart::New("u".into()), "default"),
            &setup,
        ));
        let at = |f: &str| a.iter().position(|x| x == f).map(|i| a[i + 1].clone());
        assert_eq!(
            at("--system-prompt-file").as_deref(),
            Some("r_1.prompt.txt")
        );
        assert_eq!(at("--system-prompt"), None);
    }

    #[test]
    fn only_allowlisted_variables_pass() {
        let vars = [
            ("PATH", "p"),
            ("ANTHROPIC_API_KEY", "sk"),
            ("CLAUDECODE", "1"),
            ("CLAUDE_CODE_SESSION_ID", "x"),
            ("LC_ALL", "C"),
            ("USERPROFILE", "C:\\Users\\a"),
        ]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
        let kept: Vec<String> = allowed_env(vars)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, ["PATH", "LC_ALL", "USERPROFILE"]);
    }

    #[test]
    fn the_config_refers_to_the_credential_by_name() {
        let cfg = mcp_config(4100, "r_1", false).to_string();
        assert!(cfg.contains("http://127.0.0.1:4100/mcp/r_1"));
        assert!(cfg.contains("Bearer ${PAPOTE_MCP_CREDENTIAL}"));
        assert!(cfg.contains("\"type\":\"http\""));
    }
}

#[cfg(test)]
#[path = "command_search_tests.rs"]
mod search_tests;
