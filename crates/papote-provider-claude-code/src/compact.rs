//! Claude Code's own compaction of a session, on the person's **Compact**: `claude -p --resume
//! <session>` with `/compact` on stdin, slash commands left on (a segment turns them off), no
//! tool and no MCP server. Its stream-json says `compact_boundary` once the session shrank,
//! with the tokens before; the `result` line gives this process's own cost, read as a
//! segment's ([`crate::own_cost`]). Without a boundary the engine
//! falls back on Papote's own summary. What was kept of the session's start is forgotten with
//! it ([`crate::kept`]). Its process takes the conversation's process slot and
//! runs under the segments' memory cap ([`crate::compact_run`]); past it, the compaction fails
//! naming the cap.

use crate::Shared;
use crate::command::{SET, allowed_env, model_flag};
use crate::compact_run::{self, Ran};
use crate::memory::over_cap_ending;
use crate::tmp::TMP_VAR;
use papote_core::outside::{CompactRequest, NativeCompaction};
use papote_core::process_owners::ProcessOwner;
use papote_core::provider::{PriceTable, ProviderError, ProviderErrorKind};
use papote_process::Spec;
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
///
/// The cost is this process's own: `result.model_usage_since_last_result` (per model, "the
/// calls this process counted since it started, for its first" result), each model at the
/// `costUSD` Claude Code gives it, else its tokens priced from `prices`
/// ([`crate::own_cost::or_priced`]). `total_cost_usd` and `modelUsage` are not read: after
/// `--resume` they are the whole session's (wiki: Claude Code provider › Cost and usage). A
/// result without that field costs 0.
pub(crate) fn read_output(
    stdout: &str,
    prices: &PriceTable,
) -> (Option<Option<u64>>, u64, Option<String>) {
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
                cost = crate::own_cost::or_priced(&v["model_usage_since_last_result"], prices);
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
    let _slot = shared
        .slots
        .acquire(
            &request.conversation,
            request.limits.max_processes,
            &request.slot_wait,
        )
        .await;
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
    let cap = request.limits.max_memory;
    let owner = ProcessOwner::Compaction {
        conversation: request.conversation.clone(),
        workspace: None,
        title: None,
    };
    let owned = |pid| shared.config.owners.register(pid, owner);
    let ran = compact_run::run(&spec, b"/compact", cap, TIMEOUT, MAX_OUTPUT, owned)
        .await
        .map_err(|e| unavailable(e.to_string()))?;
    let ended = verdict(ran, cap, &shared.config.prices);
    if may_have_compacted(&ended) {
        crate::kept::forget_session(&tmp, &request.session).await;
    }
    ended
}

/// Whether the session may be compacted after a compaction that ended as `ended`: it is, or
/// the compaction failed, and its process may have compacted before it was cut off. A
/// compaction takes the notes of changed instructions out of the session's context, so what
/// was kept of its start is then forgotten and its next segment starts over ([`crate::kept`]);
/// done for nothing, that costs one prompt cache.
fn may_have_compacted(ended: &Result<Option<NativeCompaction>, ProviderError>) -> bool {
    !matches!(ended, Ok(None))
}

/// What the end of a compaction capped at `cap` bytes says: the session compacted (a
/// boundary), it did not (`Ok(None)`), or it failed. A tree over the cap fails `Other`, naming
/// the cap, as does one that ended with no result within a tenth of it (on Windows the Job
/// object refused an allocation). A failure is the engine's cue to summarise with Papote's own
/// compaction (wiki: Agent protocol › Compaction).
pub(crate) fn verdict(
    ran: Ran,
    cap: u64,
    prices: &PriceTable,
) -> Result<Option<NativeCompaction>, ProviderError> {
    let over_cap = || over_cap_ending(cap, "the compaction failed");
    let (stdout, near_cap) = match ran {
        Ran::Printed { stdout, near_cap } => (stdout, near_cap),
        Ran::OverMemory => return Err(over_cap()),
        Ran::TooLong => {
            let said = "Claude Code's /compact took too long";
            return Err(ProviderError::new(ProviderErrorKind::Unavailable, said));
        }
    };
    let (boundary, cost_micros, error) = read_output(&String::from_utf8_lossy(&stdout), prices);
    match (boundary, error) {
        (Some(tokens_before), _) => Ok(Some(NativeCompaction {
            tokens_before,
            cost_micros,
        })),
        (None, Some(e)) => Err(ProviderError::new(ProviderErrorKind::Other, e)),
        (None, None) if near_cap => Err(over_cap()),
        (None, None) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::ids::{ConversationId, IdGen};
    use papote_core::provider::ModelPrice;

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
            slot_wait: Default::default(),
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

    /// $1 per million tokens of each kind, $10 for `claude-opus-5-5`.
    fn prices() -> PriceTable {
        let at = |usd| ModelPrice {
            input: usd,
            output: usd,
            cache_read: usd,
            cache_write: usd,
        };
        PriceTable {
            models: vec![("claude-opus-5-5".into(), at(10.0))],
            fallback: at(1.0),
        }
    }

    /// A `--resume` run's result: `total_cost_usd` and `modelUsage` are the whole session's
    /// ($4.20), `model_usage_since_last_result` this process's own calls.
    const RESUMED_RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false,
        "total_cost_usd":4.2,
        "modelUsage":{"claude-opus-5-5":{"inputTokens":400000,"outputTokens":20000,"costUSD":4.2}},
        "model_usage_since_last_result":{
            "claude-opus-5-5":{"inputTokens":1000,"outputTokens":500,"cacheReadInputTokens":200,
                "cacheCreationInputTokens":300,"costUSD":0.02},
            "claude-haiku-5-5":{"inputTokens":100}}}"#;

    #[test]
    fn a_boundary_says_it_compacted_and_costs_this_process_only() {
        let out = [
            r#"{"type":"system","subtype":"init"}"#,
            r#"{"type":"system","subtype":"compact_boundary","compact_metadata":{"trigger":"manual","pre_tokens":182000}}"#,
            &RESUMED_RESULT.replace('\n', ""),
        ]
        .join("\n");
        // Opus at the $0.02 Claude Code gives it, and 100 haiku tokens, which have no cost of
        // their own, at $1 the million: not the session's $4.20.
        let read = read_output(&out, &prices());
        assert_eq!(read, (Some(Some(182_000)), 20_100, None));
        // Without a cost of its own, opus is priced by its tokens: 1,700 at $10 and 300 cache
        // writes at $20 (1 hour, no breakdown).
        let unpriced = out.replace(r#","costUSD":0.02"#, "");
        assert_eq!(read_output(&unpriced, &prices()).1, 23_100);
    }

    fn cost_of(usage: &str) -> u64 {
        let out = format!(
            r#"{{"type":"result","is_error":false,"model_usage_since_last_result":{{"claude-opus-5-5":{usage}}}}}"#
        );
        read_output(&out, &prices()).1
    }

    #[test]
    fn cache_writes_with_a_breakdown_cost_5_minutes_and_1_hour_apart() {
        // 100 at the table's write price ($10) and 900 at 2 × input ($20) the million.
        let usage = r#"{"cacheCreationInputTokens":1000,"cacheCreationEphemeral5mInputTokens":100,"cacheCreationEphemeral1hInputTokens":900}"#;
        assert_eq!(cost_of(usage), 1_000 + 18_000);
        // All 1 hour: the CLI's usual.
        let hour = r#"{"cacheCreationInputTokens":1000,"cacheCreationEphemeral5mInputTokens":0,"cacheCreationEphemeral1hInputTokens":1000}"#;
        assert_eq!(cost_of(hour), 20_000);
    }

    #[test]
    fn cache_writes_without_a_breakdown_cost_1_hour() {
        assert_eq!(cost_of(r#"{"cacheCreationInputTokens":1000}"#), 20_000);
    }

    #[test]
    fn a_result_without_its_own_usage_costs_nothing() {
        let out = r#"{"type":"result","subtype":"success","is_error":false,"total_cost_usd":4.2,"modelUsage":{"claude-opus-5-5":{"inputTokens":400000}}}"#;
        assert_eq!(read_output(out, &prices()).1, 0);
    }

    const MIB: u64 = 1024 * 1024;
    const OVER_4096: &str = "Claude Code's processes used more than 4096 MB (the workspace's \
                             claudeMaxMemoryMb limit); the compaction failed";
    const BOUNDARY: &str = "{\"type\":\"system\",\"subtype\":\"compact_boundary\",\
        \"compact_metadata\":{\"pre_tokens\":1000}}";

    fn printed(stdout: &str, near_cap: bool) -> Ran {
        let stdout = stdout.as_bytes().to_vec();
        Ran::Printed { stdout, near_cap }
    }

    #[test]
    fn a_compaction_over_the_memory_cap_fails_naming_the_cap() {
        let failure = verdict(Ran::OverMemory, 4096 * MIB, &prices()).unwrap_err();
        assert_eq!(failure.kind, ProviderErrorKind::Other);
        assert_eq!(failure.message, OVER_4096);
    }

    #[test]
    fn an_end_with_no_result_near_the_cap_names_the_cap() {
        let failure = verdict(printed("", true), 4096 * MIB, &prices()).unwrap_err();
        assert_eq!(failure.message, OVER_4096);
        assert_eq!(
            verdict(printed("", false), 4096 * MIB, &prices()).unwrap(),
            None
        );
        let compacted = verdict(printed(BOUNDARY, true), 4096 * MIB, &prices()).unwrap();
        assert_eq!(compacted.and_then(|c| c.tokens_before), Some(1000));
    }

    #[test]
    fn what_was_kept_of_the_session_is_forgotten_unless_it_did_not_compact() {
        let ended = |ran| verdict(ran, 4096 * MIB, &prices());
        assert!(may_have_compacted(&ended(printed(BOUNDARY, false))));
        assert!(may_have_compacted(&ended(Ran::TooLong)), "cut off: unknown");
        assert!(may_have_compacted(&ended(Ran::OverMemory)));
        assert!(!may_have_compacted(&ended(printed("", false))), "it ran");
    }

    #[test]
    fn a_compaction_past_its_timeout_fails_unavailable() {
        let failure = verdict(Ran::TooLong, 4096 * MIB, &prices()).unwrap_err();
        assert_eq!(failure.kind, ProviderErrorKind::Unavailable);
    }

    #[test]
    fn no_boundary_is_no_compaction() {
        let out = "{\"type\":\"result\",\"is_error\":true,\"result\":\"No conversation found\"}";
        let (boundary, _, error) = read_output(out, &prices());
        assert_eq!(boundary, None);
        assert_eq!(error.as_deref(), Some("No conversation found"));
    }
}
