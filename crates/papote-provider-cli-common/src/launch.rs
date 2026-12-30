//! Starting a segment, in the two halves a CLI's [`Cli::start`] puts its own work between:
//! [`prepare`] gets the slot, the endpoint and the folders, and [`launch`] starts the process.

use crate::cli::{Cli, CliEndpoint};
use crate::memory::Watch;
use crate::output::{keep_lines, read_stdout, write_prompt};
use crate::running::Tree;
use crate::segment::{CHANNEL, Segment, unavailable};
use crate::shared::Shared;
use crate::slots::Slot;
use crate::stream::{Item, Stream};
use papote_core::outside::SegmentRequest;
use papote_core::provider::ProviderError;
use papote_process::{Spec, spawn};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc;

/// What a segment needs before its CLI's own files are written.
pub struct Ground<C: Cli> {
    /// The conversation's process slot.
    pub slot: Slot,
    /// The segment's run id, its route on the endpoint.
    pub run: String,
    /// The segment's place in the registry of the segments running now.
    pub tree: Tree,
    /// The MCP endpoint.
    pub endpoint: Arc<CliEndpoint<C>>,
    /// Where the segment's files go.
    pub runs: PathBuf,
    /// The folder the CLI runs in: the request's working folder when the CLI runs there
    /// ([`Cli::RUNS_IN_WORKING_FOLDER`]), else its scratch folder.
    pub folder: PathBuf,
}

/// The request's working folder when the CLI runs in it; none when it runs in its scratch
/// folder. [`prepare`] and [`Ground::write_files`] both follow it, so the folder made is the
/// one the process gets.
fn runs_in<C: Cli>(request: &SegmentRequest) -> Option<&str> {
    request
        .working_folder
        .as_deref()
        .filter(|_| C::RUNS_IN_WORKING_FOLDER)
}

/// Gets a segment's slot, registers it, sweeps the files a crash left, starts the endpoint
/// when it is not yet, and says where the segment's files and process go.
pub async fn prepare<C: Cli>(
    shared: &Shared<C>,
    request: &SegmentRequest,
) -> Result<Ground<C>, ProviderError> {
    let slot = shared
        .slots
        .acquire(
            &request.conversation,
            request.limits.max_processes,
            &request.slot_wait,
        )
        .await;
    let run = request.run.to_string();
    // Registered before the sweep, so the sweep leaves this segment's files alone.
    let tree = shared.running.add_run(request.conversation.clone(), &run);
    shared.sweep_once().await;
    let endpoint = shared.endpoint().await?;
    let folder = match runs_in::<C>(request) {
        Some(f) => PathBuf::from(f),
        None => shared.config.data_dir.join(C::ID).join("home"),
    };
    Ok(Ground {
        slot,
        run,
        tree,
        endpoint,
        runs: shared.runs_dir(),
        folder,
    })
}

impl<C: Cli> Ground<C> {
    /// Writes `files` (a path and its text) in the runs folder, making it and the scratch
    /// folder first. `what` names them in the failure.
    pub async fn write_files(
        &self,
        request: &SegmentRequest,
        files: &[(&Path, &str)],
        what: &str,
    ) -> Result<(), ProviderError> {
        let written = async {
            tokio::fs::create_dir_all(&self.runs).await?;
            // The scratch folder is Papote's to make; the request's is the person's, never made.
            if runs_in::<C>(request).is_none() {
                tokio::fs::create_dir_all(&self.folder).await?;
            }
            for (path, text) in files {
                tokio::fs::write(path, text).await?;
            }
            Ok::<(), std::io::Error>(())
        };
        written
            .await
            .map_err(|e| unavailable(format!("{}'s {what} could not be written: {e}", C::LABEL)))
    }
}

/// Starts the CLI's process: the route on the endpoint, then the process with the spec `spec`
/// makes from the ground, the request and the segment's credential, the prompt on its stdin.
/// `files` are deleted with the segment.
pub async fn launch<C: Cli>(
    ground: Ground<C>,
    request: SegmentRequest,
    files: Vec<PathBuf>,
    parser: C::Parser,
    spec: impl FnOnce(&Ground<C>, &SegmentRequest, &str) -> Spec,
) -> Result<Segment<C>, ProviderError> {
    let credential = crate::random_hex(32)
        .ok_or_else(|| unavailable("the OS gave no random bytes for a credential"))?;
    let (tx, rx) = mpsc::channel(CHANNEL);
    let route = ground.endpoint.register(
        &ground.run,
        credential.clone(),
        request.tools.clone(),
        tx.clone(),
    );
    let spec = spec(&ground, &request, &credential);
    let mut segment = Segment {
        tree: ground.tree,
        rx,
        endpoint: ground.endpoint,
        route: route.clone(),
        run: ground.run,
        files,
        stderr: Arc::default(),
        stderr_task: None,
        tasks: Vec::new(),
        steps: C::steps(&request),
        pending: VecDeque::new(),
        over: false,
        resuming: C::resume_id(&request.session).is_some(),
        start_timeout: request.limits.start_timeout,
        idle_timeout: request.limits.idle_timeout,
        memory: Watch::new(
            C::LABEL,
            request.limits.max_memory,
            Item::<C::Parsed>::OverMemory,
        ),
        _slot: ground.slot,
    };
    let mut child = spawn(&spec).map_err(|e| unavailable(e.to_string()))?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.take_stdin(), child.take_stdout(), child.take_stderr())
    else {
        return Err(unavailable(format!("a pipe to {} is missing", C::BIN)));
    };
    let meter = child.memory_meter();
    segment.tree.hold(child);
    let watching = segment.memory.start(meter, tx.clone());
    segment.tasks.push(watching);
    segment
        .tasks
        .push(tokio::spawn(write_prompt(stdin, request.prompt)));
    segment.tasks.push(tokio::spawn(async move {
        read_stdout(stdout, tx, &route.seen, Stream(parser)).await;
    }));
    let tail = segment.stderr.clone();
    segment.stderr_task = Some(tokio::spawn(async move {
        keep_lines(C::ID, stderr, &tail, &credential).await;
    }));
    Ok(segment)
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
