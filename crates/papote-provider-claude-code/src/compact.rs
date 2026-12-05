//! Claude Code's own compaction of a session, on the person's **Compact**: `claude -p --resume
//! <session>` with `/compact` on stdin, slash commands left on (a segment turns them off), no
//! tool and no MCP server. Its stream-json says `compact_boundary` once the session shrank,
//! with the tokens before; the `result` line gives the cost. Without a boundary the engine
//! falls back on Papote's own summary.

use crate::Shared;
use crate::command::{SET, allowed_env, model_flag};
use crate::tmp::TMP_VAR;
use papote_core::outside::{CompactRequest, NativeCompaction};
use papote_core::provider::{ProviderError, ProviderErrorKind};
use papote_process::{Limits, Spec, run_with_input};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a compaction may take before its process is killed.
const TIMEOUT: Duration = Duration::from_secs(600);

/// Bytes of its output kept: the boundary and the result come in the first lines.
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

/// The spec of a compaction's process.
pub(crate) fn compact_spec(
    program: &Path,
    request: &CompactRequest,
    folder: &Path,
    tmp: &Path,
    env: &[(OsString, OsString)],
) -> Spec {
    let mut spec = Spec::new(program).args([
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--tools",
        "",
        "--permission-mode",
        "dontAsk",
    ]);
    if let Some(model) = model_flag(&request.model) {
        spec = spec.arg("--model").arg(model);
    }
    spec = spec.arg("--resume").arg(&request.session).env_clear();
    for (k, v) in env {
        spec = spec.env(k, v);
    }
    for (k, v) in SET {
        spec = spec.env(k, v);
    }
    spec.env(TMP_VAR, tmp).cwd(folder)
}

/// What the output said: the tokens before when the session compacted, and the cost.
pub(crate) fn read_output(stdout: &str) -> (Option<Option<u64>>, u64, Option<String>) {
    let mut boundary = None;
    let mut cost = 0u64;
    let mut error = None;
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match (v["type"].as_str(), v["subtype"].as_str()) {
            (Some("system"), Some("compact_boundary")) => {
                boundary = Some(v["compact_metadata"]["pre_tokens"].as_u64());
            }
            (Some("result"), _) => {
                if let Some(usd) = v["total_cost_usd"].as_f64() {
                    cost = (usd.max(0.0) * 1_000_000.0).round() as u64;
                }
                if v["is_error"].as_bool() == Some(true) {
                    error = Some(v["result"].as_str().unwrap_or("it failed").to_owned());
                }
            }
            _ => {}
        }
    }
    (boundary, cost, error)
}

/// Compacts the session; `Ok(None)` when it ran but did not compact.
pub(crate) async fn compact(
    shared: &Shared,
    request: CompactRequest,
) -> Result<Option<NativeCompaction>, ProviderError> {
    let unavailable = |m: String| ProviderError::new(ProviderErrorKind::Unavailable, m);
    let Some(program) = shared.config.program.clone() else {
        return Ok(None);
    };
    let _slot = shared.slots.acquire(request.limits.max_processes).await;
    let root = shared.config.data_dir.join("claude-code");
    // The folder its segments ran in: Claude Code finds a session from it.
    let folder = match &request.working_folder {
        Some(f) => PathBuf::from(f),
        None => root.join("home"),
    };
    let tmp = crate::tmp::folder(&shared.config.data_dir, &request.conversation);
    tokio::fs::create_dir_all(&tmp)
        .await
        .map_err(|e| unavailable(format!("Claude Code's folder could not be made: {e}")))?;
    let env = allowed_env(std::env::vars_os());
    let spec = compact_spec(&program, &request, &folder, &tmp, &env);
    let limits = Limits {
        timeout: TIMEOUT,
        max_output: MAX_OUTPUT,
    };
    let done = run_with_input(&spec, Some(b"/compact".to_vec()), limits)
        .await
        .map_err(|e| unavailable(e.to_string()))?;
    if done.timed_out() {
        return Err(unavailable("Claude Code's /compact took too long".into()));
    }
    let (boundary, cost_micros, error) = read_output(&String::from_utf8_lossy(&done.stdout));
    match (boundary, error) {
        (Some(tokens_before), _) => Ok(Some(NativeCompaction {
            tokens_before,
            cost_micros,
        })),
        (None, Some(e)) => Err(ProviderError::new(ProviderErrorKind::Other, e)),
        (None, None) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::ids::{ConversationId, IdGen};

    struct One;
    impl IdGen for One {
        fn ulid(&self) -> String {
            "01ARZ3NDEKTSV4RRFFQ69G5FAV".into()
        }
    }

    #[test]
    fn it_resumes_the_session_with_slash_commands_on_and_no_tools() {
        let request = CompactRequest {
            conversation: ConversationId::generate(&One),
            session: "u-1".into(),
            model: "opus".into(),
            working_folder: None,
            limits: Default::default(),
        };
        let spec = compact_spec(
            Path::new("claude"),
            &request,
            Path::new("."),
            Path::new("t"),
            &[],
        );
        let a: Vec<String> = spec
            .arg_list()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let at = |f: &str| a.iter().position(|x| x == f).map(|i| a[i + 1].clone());
        assert_eq!(at("--resume").as_deref(), Some("u-1"));
        assert_eq!(at("--model").as_deref(), Some("opus"));
        assert_eq!(at("--tools").as_deref(), Some(""));
        assert!(!a.iter().any(|x| x == "--disable-slash-commands"));
        assert!(!a.iter().any(|x| x == "--mcp-config"));
    }

    #[test]
    fn a_boundary_says_it_compacted() {
        let out = "{\"type\":\"system\",\"subtype\":\"init\"}\n\
            {\"type\":\"system\",\"subtype\":\"compact_boundary\",\"compact_metadata\":{\"trigger\":\"manual\",\"pre_tokens\":182000}}\n\
            {\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"total_cost_usd\":0.09}";
        assert_eq!(read_output(out), (Some(Some(182_000)), 90_000, None));
    }

    #[test]
    fn no_boundary_is_no_compaction() {
        let out = "{\"type\":\"result\",\"is_error\":true,\"result\":\"No conversation found\"}";
        let (boundary, _, error) = read_output(out);
        assert_eq!(boundary, None);
        assert_eq!(error.as_deref(), Some("No conversation found"));
    }
}
