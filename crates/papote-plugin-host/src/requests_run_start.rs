//! `run.start` (wiki: Runner plugin, Runs; Agent tools; Security): starts a run of a script
//! the plugin read from `runner.json`, for the caller, in the plugin's table of its workspace.
//!
//! - **The plugin splits the command:** it sends the script's `name`, its `program` and
//!   `args`, its `cwd` and `env`. Whether the person allowed the script is the plugin's to
//!   check (its digests); the core checks what it is sent, here and in `papote-runs`: sizes,
//!   the folder inside the workspace (no `..`, no drive, no network path), the `env` names and
//!   the `PAPOTE_` ban, the program on the `PATH`, the `.cmd` launcher rule.
//! - **An agent's start** needs `agentsMayStart` (default on) and follows the conversation's
//!   approval mode, through the engine's desk: held for the person, the request is refused and
//!   the engine shows the gate's card. A script that is already running is refused before the
//!   person is asked.
//! - **The limits** are the plugin's settings when it is asked (`maxRuns`, `logRingMiB`).

use papote_core::plugin::run::{RunAction, RunHold};
use papote_runs::{Limits, NewRun, Owner, RunError};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

use crate::requests::{Refusal, Reply};
use crate::requests_run::{Ctx, record, versioned};
use crate::requests_run_reason::reason;
use crate::rpc_codes::INVALID_PARAMS;

/// The most bytes the program and its arguments may hold together: under Windows' command
/// line limit (32,767 characters), with room for the quoting.
const COMMAND_MAX_BYTES: usize = 30 * 1024;
/// The most arguments a command may have.
const ARGS_MAX: usize = 1_000;
/// The most `env` entries a script may add.
const ENV_MAX: usize = 200;
/// The longest `env` value, in bytes: under Windows' limit of 32,767 characters a variable.
const ENV_VALUE_MAX_BYTES: usize = 32_000;
/// The most bytes the `env` names and values may hold together.
const ENV_TOTAL_MAX_BYTES: usize = 256 * 1024;
/// The longest `cwd`, in bytes.
const CWD_MAX_BYTES: usize = 4 * 1024;
const MIB: usize = 1024 * 1024;

/// The plugin's settings `run.start` reads, each falling back to its default when absent or of
/// the wrong type; `papote-runs` clamps the limits to their ranges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RunSettings {
    /// `agentsMayStart`.
    pub agents_may_start: bool,
    /// `maxRuns` and `logRingMiB`.
    pub limits: Limits,
}

impl RunSettings {
    /// From the resolved settings object (`settings.get`'s answer); the defaults for `None`.
    pub(crate) fn read(values: Option<&Value>) -> Self {
        let get = |key: &str| values.and_then(|v| v.get(key));
        let size = |key: &str| {
            get(key)
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
        };
        let base = Limits::default();
        Self {
            agents_may_start: get("agentsMayStart")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            limits: Limits {
                max_runs: size("maxRuns").unwrap_or(base.max_runs),
                ring_bytes: size("logRingMiB")
                    .map_or(base.ring_bytes, |mib| mib.saturating_mul(MIB)),
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StartParams {
    v: Option<u64>,
    /// The script's name, 1 to 60 characters: one live run per name, compared without case.
    script: String,
    /// A bare name searched on the `PATH`, or a path from the run's folder.
    program: String,
    /// Passed whole: no shell reads them.
    #[serde(default)]
    args: Vec<String>,
    /// Relative to the workspace's folder; absent or empty for the folder itself.
    cwd: Option<String>,
    /// Additions to the person's environment.
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// Stops the script's live run first, then starts the new one. Without it a live script
    /// is refused.
    #[serde(default)]
    restart: bool,
}

versioned!(StartParams);

/// The new run's record. Each refusal carries its reason code (`error.data.reason`):
/// `no-folder`, `agents-off`, `removed`, those of `papote-runs` ([`Ctx::run_failed`]) and of
/// the approval ([`Ctx::approve`]); a request too large has none (`-32602`).
pub(crate) async fn start(ctx: &Ctx<'_>, p: StartParams) -> Reply {
    check_sizes(ctx.method, &p)?;
    let settings = RunSettings::read((ctx.access.settings)().as_ref());
    let Some(workspace) = (ctx.access.folder)() else {
        return Err(ctx.refuse(
            reason::NO_FOLDER,
            "this workspace has no folder, so it has no scripts to run",
        ));
    };
    let runs = ctx.runs();
    if let Owner::Agent { conversation } = &ctx.asker {
        if !settings.agents_may_start {
            return Err(ctx.refuse(
                reason::AGENTS_OFF,
                "the person has turned off agents starting runs (the setting agentsMayStart)",
            ));
        }
        let live = runs.live_of(&p.script).map(|r| r.info());
        // Refused before the person is asked: a second run of a script never starts.
        if let (Some(live), false) = (&live, p.restart) {
            return Err(ctx.run_failed(&RunError::AlreadyRunning {
                script: p.script.clone(),
                run: live.id.clone(),
            }));
        }
        // One hold for a restart, so the live run is not stopped while the card waits.
        let hold = RunHold {
            action: if live.is_some() {
                RunAction::Restart
            } else {
                RunAction::Start
            },
            script: p.script.clone(),
            argv: std::iter::once(p.program.clone())
                .chain(p.args.iter().cloned())
                .collect(),
            cwd: p.cwd.clone().unwrap_or_default(),
            run: live.as_ref().map(|l| l.id.to_string()),
            started_by: live
                .as_ref()
                .map(|l| started_by(&l.owner, &ctx.asker).to_owned()),
        };
        ctx.approve(conversation, hold)?;
    }
    let new = NewRun {
        script: p.script,
        program: p.program,
        args: p.args,
        cwd: p.cwd.filter(|c| !c.is_empty()),
        env: p.env.into_iter().collect(),
        owner: ctx.asker.clone(),
        workspace,
    };
    let started = if p.restart {
        runs.restart(new, settings.limits).await
    } else {
        runs.start(new, settings.limits).await
    };
    let run = started.map_err(|e| ctx.run_failed(&e))?;
    let (ws, plugin) = (&ctx.access.ws, &ctx.access.plugin);
    if !ctx.tables.is_current(ws, plugin, &runs) {
        // The plugin was removed while the run started: it goes with the others.
        run.stop().await;
        return Err(ctx.refuse(
            reason::REMOVED,
            "the plugin was removed from this workspace",
        ));
    }
    Ok(record(&run.info())?)
}

/// How the card names who started a live run an agent would stop.
pub(crate) fn started_by(owner: &Owner, asker: &Owner) -> &'static str {
    match owner {
        _ if owner == asker => "this conversation",
        Owner::Person => "you",
        Owner::Agent { .. } => "another conversation",
    }
}

/// Refuses a request of `method` too large to be a script (`-32602`), before anything is
/// looked up: a spawn would fail on the OS's limits with a less clear error.
fn check_sizes(method: &str, p: &StartParams) -> Result<(), Refusal> {
    let bad = |why: String| Err(Refusal::from((INVALID_PARAMS, format!("{method}: {why}"))));
    let command: usize = p.program.len() + p.args.iter().map(String::len).sum::<usize>();
    if p.args.len() > ARGS_MAX {
        return bad(format!("a command has at most {ARGS_MAX} arguments"));
    }
    if command > COMMAND_MAX_BYTES {
        return bad(format!(
            "a command line holds at most {COMMAND_MAX_BYTES} bytes"
        ));
    }
    if p.env.len() > ENV_MAX {
        return bad(format!(
            "a script adds at most {ENV_MAX} environment variables"
        ));
    }
    if p.env.values().any(|v| v.len() > ENV_VALUE_MAX_BYTES) {
        return bad(format!(
            "an environment variable holds at most {ENV_VALUE_MAX_BYTES} bytes"
        ));
    }
    let env_bytes: usize = p.env.iter().map(|(k, v)| k.len() + v.len()).sum();
    if env_bytes > ENV_TOTAL_MAX_BYTES {
        return bad(format!(
            "the environment a script adds holds at most {ENV_TOTAL_MAX_BYTES} bytes"
        ));
    }
    if p.cwd.as_ref().is_some_and(|c| c.len() > CWD_MAX_BYTES) {
        return bad(format!("cwd holds at most {CWD_MAX_BYTES} bytes"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use serde_json::json;

    fn refused(p: Value) -> Option<String> {
        let p: StartParams = serde_json::from_value(p).unwrap();
        check_sizes("run.start", &p).err().map(|r| {
            assert_eq!((r.code, r.reason), (INVALID_PARAMS, None));
            r.message
        })
    }

    #[test]
    fn a_start_too_large_to_be_a_script_is_refused_before_anything_is_looked_up() {
        let base = json!({ "script": "dev", "program": "node", "args": ["a"], "cwd": "web" });
        assert_eq!(refused(base.clone()), None);
        let mut p = base.clone();
        p["args"] = json!(vec!["a"; ARGS_MAX + 1]);
        assert!(refused(p).unwrap().contains("arguments"));
        let mut p = base.clone();
        p["program"] = json!("x".repeat(COMMAND_MAX_BYTES + 1));
        assert!(refused(p).unwrap().contains("command line"));
        let mut p = base.clone();
        p["cwd"] = json!("x".repeat(CWD_MAX_BYTES + 1));
        assert!(refused(p).unwrap().contains("cwd"));
        let mut p = base.clone();
        let many: BTreeMap<String, String> = (0..=ENV_MAX)
            .map(|i| (format!("V{i}"), "1".into()))
            .collect();
        p["env"] = json!(many);
        assert!(refused(p).unwrap().contains("environment variables"));
    }

    #[test]
    fn an_env_value_or_the_whole_env_past_its_cap_is_refused() {
        let base = json!({ "script": "dev", "program": "node" });
        let mut p = base.clone();
        p["env"] = json!({ "BIG": "x".repeat(ENV_VALUE_MAX_BYTES) });
        assert_eq!(refused(p), None);
        let mut p = base.clone();
        p["env"] = json!({ "BIG": "x".repeat(ENV_VALUE_MAX_BYTES + 1) });
        assert!(refused(p).unwrap().contains("environment variable holds"));
        let mut p = base;
        let wide: BTreeMap<String, String> = (0..10)
            .map(|i| (format!("V{i}"), "x".repeat(ENV_VALUE_MAX_BYTES)))
            .collect();
        p["env"] = json!(wide);
        assert!(refused(p).unwrap().contains("environment a script adds"));
    }
}
