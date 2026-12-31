//! `papote:plugin/process`: a granted program started by name, as the person, in a clean
//! environment (wiki: Plugin sandbox › Programs; papote-core's `program_env`).
//!
//! - The program is a **granted name**, run from the path recorded in the grant; a name not
//!   granted is refused, a granted one with no recorded path or nothing there is
//!   `program-missing` (the person installs it and detects again; Papote installs nothing). A
//!   `detect` program the last detection did not find is missing too, but raises no notice: the
//!   plugin may do without it.
//! - `cwd` is a folder inside a pre-open, named as the component sees it; `/data` by default.
//! - `args` are passed verbatim, but for `${workspace}`, `${data}` and `${cache}`, replaced as
//!   text by the folders they name.
//! - The environment is built ([`clean_environment`]): `PATH` of the granted programs' folders,
//!   a home and a temporary folder under `${data}` made for the run and removed after, the
//!   proxy with this runner's credential, and the plugin's own variables: any name off the
//!   denylist, with a literal value, a folder in a read-write pre-open (a tool's cache) or a
//!   declared secret, resolved here.
//! - At most [`MAX_RUNS`](crate::broker::MAX_RUNS) at once; a timeout (120 s unless asked
//!   otherwise) kills the whole tree. The started program is a [`Child`]: the plugin writes its
//!   input, reads its outputs as they come, waits for it or kills it. [`run`] is that, to
//!   completion, with each output capped at 4 MiB. Every start, end and refusal is reported.
//! - Run folders are named `<pid>-<n>` by the runner's process; at start the runner sweeps
//!   those of runners that died ([`sweep_stale`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome, PROCESS_STARTED};
use papote_core::plugin::grant_desk::GrantAskAnswer;
use papote_core::plugin::missing_program::PROGRAM_MISSING;
use papote_core::plugin::permissions::HostOs;
use papote_core::plugin::program_env::{
    EnvValue, ProgramEnv, check_variable, classify, clean_environment,
};
use papote_core::plugin::sandbox::{Access, GrantedProgram, ProgramHome};
use papote_process::{Io, Spec, run_folders};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::OwnedSemaphorePermit;

use crate::broker::Broker;
use crate::child::{Child, Supervision};
use crate::plugin::bindings::papote::plugin::process::{Request, RunError, RunOutput};
use crate::run_folder::Folder;

#[path = "program_state.rs"]
mod state;
pub use state::{state_of, status_of};

/// A run's time limit when the plugin names none.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// The folder of the runs' home and temporary folders, inside `${data}`.
pub const RUNS_FOLDER: &str = ".papote-runs";

/// What [`run`] keeps of each output stream (wiki: Plugin sandbox › Limits, 4 MiB per stream);
/// the rest is read and dropped. Its own limit, equal to the channel's line limit only by chance.
pub const RUN_OUTPUT_CAP: usize = 4 * 1024 * 1024;

/// Removes, off the async threads, the run folders under `own_data` that a crashed runner left:
/// those whose owner process is gone ([`run_folders::sweep`]), never one of this runner or of
/// another runner still running. A folder that cannot be removed is logged and left.
pub fn sweep_stale(own_data: PathBuf) {
    // Nobody waits for it: the plugin starts meanwhile, and its runs never use another
    // process's folders.
    let _sweep = tokio::task::spawn_blocking(move || {
        let swept = run_folders::sweep(&own_data.join(RUNS_FOLDER));
        for path in &swept.removed {
            eprintln!("runner: removed the leftover run folder {}", path.display());
        }
        for (path, e) in &swept.failed {
            eprintln!(
                "runner: cannot remove the leftover run folder {}: {e}",
                path.display()
            );
        }
    });
}

/// Starts `request` for the plugin of `broker`, after the checks; reported as started.
pub async fn spawn(broker: &Arc<Broker>, request: Request) -> Result<Child, RunError> {
    let checked = check(broker, &request).await?;
    let folders = RunFolders::make(broker, &checked.name).await?;
    start(broker, &request, checked, folders).await
}

/// Adds the tool folders the grant gives `program` (`permissions.programs.homes`) to its
/// variables, over any the plugin set under the same names, letter case ignored: the grant's
/// folder is the person's, the plugin's could only be one of its own.
pub(crate) fn with_homes(extra: &mut Vec<(String, String)>, homes: &[ProgramHome], program: &str) {
    for home in homes.iter().filter(|h| h.program == program) {
        extra.retain(|(name, _)| !name.eq_ignore_ascii_case(&home.variable));
        extra.push((
            home.variable.clone(),
            home.folder.to_string_lossy().into_owned(),
        ));
    }
}

/// What the checks of a request found: the program to run, where, with which of the plugin's
/// variables, and its place among the runs.
struct Checked {
    name: String,
    path: PathBuf,
    cwd: PathBuf,
    extra: Vec<(String, String)>,
    /// The granted programs, whose folders make up the run's `PATH`.
    programs: Vec<GrantedProgram>,
    permit: OwnedSemaphorePermit,
}

/// Checks `request` against the grant: the program granted and where it was recorded, the
/// `cwd` inside a pre-open, each variable allowed, and a free place among the runs. Each
/// refusal is reported.
async fn check(broker: &Arc<Broker>, request: &Request) -> Result<Checked, RunError> {
    let name = request.program.clone();
    let refuse = |error: RunError, why: String| {
        broker.report(
            ActivityInterface::Process,
            name.clone(),
            ActivityOutcome::Refused,
            0,
            Some(why),
        );
        error
    };
    // The runner is ending ([`crate::child::stop_all`]): even when it could not take every
    // place among the runs in time, nothing starts now.
    if *broker.stopping.borrow() {
        let why = "the plugin is stopping".to_owned();
        return Err(refuse(RunError::Failed(why.clone()), why));
    }
    let mut programs = broker.programs();
    let mut granted_when_asked = false;
    if !programs.iter().any(|p| p.name == name) {
        // Not listed: the run waits while the agent's approval level and the person answer
        // (wiki: Permissions and approval levels › 5, step ③).
        match broker.ask_grant(&format!("program:{name}")).await {
            GrantAskAnswer::Granted => {
                programs = broker.programs();
                granted_when_asked = true;
            }
            GrantAskAnswer::Refused { message } => {
                // The answer was given: no card of the sandbox's own follows.
                let error = refuse(RunError::NotGranted(message.clone()), message);
                return Err(error);
            }
            GrantAskAnswer::Unavailable => {}
        }
    }
    let Some(granted) = programs.iter().find(|p| p.name == name) else {
        if granted_when_asked {
            // Granted, yet still not listed: granted by an item the live grant cannot list (a
            // glob, `program:py*`), so with no recorded path (papote-core's `sandbox::programs`
            // lists every named one, found or not). It is missing, not refused: a refusal would
            // raise a card no grant can cure, at every run. No Detect-again notice either.
            return Err(missing(
                broker,
                &name,
                format!("{name} has no usable recorded path: detect the programs again"),
                true,
            ));
        }
        let why = format!("{name} is not a program the plugin was granted");
        broker.report_not_granted(ActivityInterface::Process, name.clone(), why.clone());
        return Err(RunError::NotGranted(why));
    };
    let Some(path) = state::usable_path(granted) else {
        let why = match &granted.path {
            Some(p) => format!(
                "{name} is no longer at {}: detect the programs again",
                p.display()
            ),
            // Not on the `PATH`, or not in the version the manifest asks, when the programs
            // were last detected (papote-core's `program_check`).
            None => format!("{name} has no usable recorded path: detect the programs again"),
        };
        return Err(missing(broker, &name, why, granted.optional));
    };
    let cwd = match &request.cwd {
        Some(guest) => match broker
            .host_folder(guest, Access::Read, Folder::Existing)
            .await
        {
            Some(host) => host,
            None => {
                let why = format!("{guest} is not a folder inside the plugin's granted folders");
                return Err(refuse(RunError::CwdRefused(why.clone()), why));
            }
        },
        None => broker.own_data.clone(),
    };
    // A place among the runs before the variables: a run refused as busy reads no secret.
    let Ok(permit) = broker.runs.clone().try_acquire_owned() else {
        return Err(refuse(
            RunError::Busy,
            format!("{} runs are under way already", crate::broker::MAX_RUNS),
        ));
    };
    let mut extra = Vec::new();
    for (key, value) in &request.env {
        match variable(broker, key, value).await {
            Ok(v) => extra.push((key.clone(), v)),
            Err(why) => return Err(refuse(RunError::EnvRefused(why.clone()), why)),
        }
    }
    with_homes(&mut extra, &broker.homes, &name);
    Ok(Checked {
        name,
        path,
        cwd,
        extra,
        programs,
        permit,
    })
}

/// Fails unless `path` is a folder that is no link (symbolic, junction, reparse point), read
/// without following it.
async fn plain_folder(path: &Path) -> std::io::Result<()> {
    let meta = tokio::fs::symlink_metadata(path).await?;
    if crate::workspace_folders::is_link(&meta) || !meta.is_dir() {
        return Err(std::io::Error::other(format!(
            "{} is not a plain folder",
            path.display()
        )));
    }
    Ok(())
}

/// A run's own folder under `${data}`, with its home and temporary folders.
struct RunFolders {
    base: PathBuf,
    home: PathBuf,
    temp: PathBuf,
}

impl RunFolders {
    /// Makes the next run's folders; a failure is reported for `name`. They are made anew,
    /// never followed: `${data}` is the plugin's, so the component may have left a link under
    /// the runs folder, or at the next run's predictable name, which would put the run's home
    /// (and the runner's own writes) wherever it leads. A name taken by anything is a failure,
    /// and what was there is left alone.
    async fn make(broker: &Broker, name: &str) -> Result<Self, RunError> {
        let n = broker.run_count.fetch_add(1, Ordering::Relaxed);
        let runs = broker.own_data.join(RUNS_FOLDER);
        let base = runs.join(run_folders::run_folder_name(n));
        let (home, temp) = (base.join("home"), base.join("tmp"));
        let claimed = async {
            tokio::fs::create_dir_all(&runs).await?;
            plain_folder(&runs).await?;
            tokio::fs::create_dir(&base).await?;
            // Checked again once made: the runs folder may have been swapped for a link
            // between the check and the creation.
            plain_folder(&runs).await?;
            plain_folder(&base).await
        };
        if let Err(e) = claimed.await {
            return Err(failed(
                broker,
                name,
                format!("cannot make its folders: {e}"),
            ));
        }
        let made = async {
            tokio::fs::create_dir(&home).await?;
            tokio::fs::create_dir(&temp).await?;
            plain_folder(&base).await?;
            plain_folder(&home).await?;
            plain_folder(&temp).await
        };
        if let Err(e) = made.await {
            crate::child::remove_folder(&base).await;
            return Err(failed(
                broker,
                name,
                format!("cannot make its folders: {e}"),
            ));
        }
        Ok(Self { base, home, temp })
    }
}

/// Starts the checked program in its clean environment and hands it to its supervisor.
async fn start(
    broker: &Arc<Broker>,
    request: &Request,
    checked: Checked,
    folders: RunFolders,
) -> Result<Child, RunError> {
    let env = clean_environment(&ProgramEnv {
        os: HostOs::current(),
        program_dirs: checked
            .programs
            .iter()
            .filter_map(|p| p.path.as_deref()?.parent().map(Path::to_path_buf))
            .collect(),
        home: Some(folders.home),
        temp: folders.temp,
        proxy: broker.proxy.clone(),
        system_root: std::env::var_os("SystemRoot").map(PathBuf::from),
        extra: checked.extra,
    });
    let mut spec = Spec::new(&checked.path)
        .args(request.args.iter().map(|a| replace_variables(broker, a)))
        .cwd(&checked.cwd)
        .env_clear()
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Piped)
        // A granted `.cmd`/`.bat` (npm, pnpm) must not let an argument inject commands.
        .require_plain_batch_args();
    for (key, value) in env {
        spec = spec.env(key, value);
    }
    let process = match papote_process::spawn(&spec) {
        Ok(p) => p,
        Err(e) => {
            crate::child::remove_folder(&folders.base).await;
            return Err(failed(broker, &checked.name, e.to_string()));
        }
    };
    broker.report(
        ActivityInterface::Process,
        checked.name.clone(),
        ActivityOutcome::Allowed,
        0,
        Some(PROCESS_STARTED.into()),
    );
    let timeout = request
        .timeout_ms
        .map(|ms| Duration::from_millis(u64::from(ms)))
        .unwrap_or(DEFAULT_TIMEOUT);
    Ok(Child::start(
        process,
        Supervision {
            broker: broker.clone(),
            name: checked.name,
            base: folders.base,
            permit: checked.permit,
            timeout,
        },
    ))
}

/// Starts `request`, writes `stdin` (or closes the input at once), reads both outputs to the
/// end, each capped at 4 MiB (the rest read and dropped, so the program never blocks), and
/// waits for it: the convenience of a run to completion, on [`spawn`].
pub async fn run(
    broker: &Arc<Broker>,
    request: Request,
    stdin: Option<Vec<u8>>,
) -> Result<RunOutput, RunError> {
    let mut child = spawn(broker, request).await?;
    let (input, out, err) = child.take_pipes();
    let writing = async move {
        if let (Some(bytes), Some(mut pipe)) = (stdin, input) {
            // A program that stops reading closes the pipe: what is left is dropped.
            let _ = pipe.write_all(&bytes).await;
        }
        // The pipe dropped here: the program reads the end of its input.
    };
    let ((), (stdout, d_out), (stderr, d_err)) =
        tokio::join!(writing, read_capped(out), read_capped(err));
    child.count((stdout.len() + stderr.len()) as u64);
    let ended = child.wait().await;
    Ok(RunOutput {
        exit_code: ended.exit_code,
        timed_out: ended.timed_out,
        stdout,
        stderr,
        dropped: d_out + d_err,
    })
}

/// A pipe read to its end: the first 4 MiB kept, the count of the rest.
async fn read_capped<R: AsyncRead + Unpin>(pipe: Option<R>) -> (Vec<u8>, u64) {
    let Some(mut pipe) = pipe else {
        return (Vec::new(), 0);
    };
    let (mut kept, mut dropped) = (Vec::new(), 0u64);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match pipe.read(&mut buf).await {
            Ok(0) => return (kept, dropped),
            Ok(n) => n,
            Err(e) => {
                eprintln!("runner: reading a program's output: {e}");
                return (kept, dropped);
            }
        };
        let room = RUN_OUTPUT_CAP.saturating_sub(kept.len()).min(n);
        kept.extend_from_slice(&buf[..room]);
        dropped += (n - room) as u64;
    }
}

/// `program-missing`, reported as a failure the person cures by installing the program and
/// detecting again (the notice with **Detect again**), never as a refusal.
///
/// With `optional` (a `detect` program, which the plugin may do without: the Security plugin
/// falls back to Docker), the plugin still gets `program-missing` but the report carries the
/// bare `why`, without [`PROGRAM_MISSING`]: no notice is raised for a program nobody needs.
fn missing(broker: &Broker, name: &str, why: String, optional: bool) -> RunError {
    let reason = if optional {
        why.clone()
    } else {
        format!("{PROGRAM_MISSING}{why}")
    };
    broker.report(
        ActivityInterface::Process,
        name,
        ActivityOutcome::Failed,
        0,
        Some(reason),
    );
    RunError::ProgramMissing(why)
}

fn failed(broker: &Broker, name: &str, why: String) -> RunError {
    broker.report(
        ActivityInterface::Process,
        name,
        ActivityOutcome::Failed,
        0,
        Some(why.clone()),
    );
    RunError::Failed(why)
}

/// The value of one of the plugin's variables, for a name off the denylist (or a compiler
/// wrapper turned off, [`check_variable`]): a declared secret, resolved; a folder in a
/// read-write pre-open, as the host sees it; or a literal, as is.
async fn variable(broker: &Arc<Broker>, key: &str, value: &str) -> Result<String, String> {
    check_variable(key, value)?;
    match classify(value).map_err(|e| format!("{key}: {e}"))? {
        EnvValue::Secret(reference) => broker.resolve(reference).await,
        EnvValue::Folder(guest) => broker
            .host_folder(guest, Access::ReadWrite, Folder::MayBeMade)
            .await
            .map(|p| p.to_string_lossy().into_owned())
            .ok_or_else(|| {
                format!(
                    "{key}: a path is a folder inside a read-write granted folder, as the \
                     plugin sees it (such as /cache/tool)"
                )
            }),
        EnvValue::Literal(text) => Ok(text.to_owned()),
    }
}

/// `arg` with `${workspace}`, `${data}` and `${cache}` replaced by their folders, as text.
/// `${workspace}` stays as written when the workspace folder is not pre-opened.
fn replace_variables(broker: &Broker, arg: &str) -> String {
    let mut out = arg.to_owned();
    let workspace = broker
        .preopens
        .iter()
        .find(|p| p.guest == "/workspace")
        .map(|p| p.host.clone());
    let pairs = [
        ("${workspace}", workspace),
        ("${data}", Some(broker.own_data.clone())),
        ("${cache}", Some(broker.own_cache.clone())),
    ];
    for (variable, folder) in pairs {
        if let Some(folder) = folder {
            out = out.replace(variable, &folder.to_string_lossy());
        }
    }
    out
}

#[cfg(test)]
#[path = "programs_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "programs_spawn_tests.rs"]
mod spawn_tests;
