//! A fake of the command ports, for tests (feature `fakes`): scripted runs that record what
//! they were asked and whether a stop dropped them, a scripted `rtk`, files in memory, and the
//! output and grant stores in memory.

use super::grant::{CoreGrant, CoreGrantStore};
use super::output::{NewOutput, OutputId, OutputStore, SavedOutput};
use super::runner::{
    CommandError, CommandFinished, CommandRequest, CommandRunner, CompactError, Compactor,
};
use super::{CommandLimits, CommandPorts};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::activity::Activity;
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// What one scripted run does.
#[derive(Debug, Clone)]
pub enum RunScript {
    /// It ends with this.
    Ends(Result<CommandFinished, CommandError>),
    /// It never ends, as a long build; only a drop (a stop) ends it.
    Hangs,
}

/// The fake. Runs not scripted end with exit code 0 and no output.
#[derive(Debug, Default)]
pub struct FakeCommands {
    scripts: Mutex<VecDeque<RunScript>>,
    requests: Mutex<Vec<CommandRequest>>,
    dropped: Arc<AtomicUsize>,
    rtk: Mutex<Option<Result<String, CompactError>>>,
    compacted: Mutex<Vec<(String, String)>>,
    files: Mutex<BTreeMap<PathBuf, String>>,
    activities: Mutex<Vec<Activity>>,
    outputs: Mutex<Vec<SavedOutput>>,
    grants: Mutex<BTreeMap<WorkspaceSlug, CoreGrant>>,
}

impl FakeCommands {
    /// Ports over this fake, with the default limits.
    pub fn ports(self: &Arc<Self>) -> CommandPorts {
        CommandPorts {
            runner: self.clone(),
            compactor: self.clone(),
            outputs: self.clone(),
            grants: self.clone(),
            limits: CommandLimits::default(),
        }
    }

    /// Queues one run's script.
    pub fn push(&self, script: RunScript) {
        lock(&self.scripts).push_back(script);
    }

    /// Queues a run that prints `stdout` and exits with `code`.
    pub fn push_exit(&self, code: i32, stdout: &str) {
        self.push(RunScript::Ends(Ok(CommandFinished {
            exit_code: Some(code),
            stdout: stdout.to_owned(),
            ..Default::default()
        })));
    }

    /// What every run was asked, in order.
    pub fn requests(&self) -> Vec<CommandRequest> {
        lock(&self.requests).clone()
    }

    /// Runs dropped before they ended (each would have killed its process tree).
    pub fn dropped(&self) -> usize {
        self.dropped.load(Ordering::SeqCst)
    }

    /// What `rtk` answers from now on; unset, it is unavailable.
    pub fn set_rtk(&self, answer: Result<String, CompactError>) {
        *lock(&self.rtk) = Some(answer);
    }

    /// The (filter, raw text) of each compaction asked.
    pub fn compacted(&self) -> Vec<(String, String)> {
        lock(&self.compacted).clone()
    }

    /// A file `papote.trim_log` may read.
    pub fn put_file(&self, path: PathBuf, text: &str) {
        lock(&self.files).insert(path, text.to_owned());
    }

    /// The activities reported.
    pub fn activities(&self) -> Vec<Activity> {
        lock(&self.activities).clone()
    }

    /// The outputs saved.
    pub fn outputs(&self) -> Vec<SavedOutput> {
        lock(&self.outputs).clone()
    }

    /// Sets a workspace's grant directly.
    pub fn grant(&self, workspace: &WorkspaceSlug, grant: CoreGrant) {
        lock(&self.grants).insert(workspace.clone(), grant);
    }
}

/// Counts a run dropped before it ended.
struct DropWatch {
    count: Arc<AtomicUsize>,
    armed: bool,
}

impl Drop for DropWatch {
    fn drop(&mut self) {
        if self.armed {
            self.count.fetch_add(1, Ordering::SeqCst);
        }
    }
}

#[async_trait]
impl CommandRunner for FakeCommands {
    async fn run(&self, request: CommandRequest) -> Result<CommandFinished, CommandError> {
        lock(&self.requests).push(request);
        let script = lock(&self.scripts).pop_front();
        let mut watch = DropWatch {
            count: self.dropped.clone(),
            armed: true,
        };
        let out = match script {
            None => Ok(CommandFinished {
                exit_code: Some(0),
                ..Default::default()
            }),
            Some(RunScript::Ends(result)) => result,
            Some(RunScript::Hangs) => std::future::pending().await,
        };
        watch.armed = false;
        out
    }

    async fn read_file(
        &self,
        path: PathBuf,
        root: PathBuf,
        max_bytes: usize,
    ) -> Result<String, String> {
        // The contract's last check, lexically: the fake has no links to resolve.
        if !path.starts_with(&root) {
            return Err(format!("{} is outside {}", path.display(), root.display()));
        }
        let files = lock(&self.files);
        let text = files
            .get(&path)
            .ok_or_else(|| format!("{} cannot be read: not found", path.display()))?;
        Ok(text.chars().take(max_bytes).collect())
    }

    fn report(&self, activity: Activity) {
        lock(&self.activities).push(activity);
    }
}

#[async_trait]
impl Compactor for FakeCommands {
    async fn compact(&self, filter: &str, raw: &str) -> Result<String, CompactError> {
        lock(&self.compacted).push((filter.to_owned(), raw.to_owned()));
        lock(&self.rtk)
            .clone()
            .unwrap_or_else(|| Err(CompactError::Unavailable("not bundled".into())))
    }
}

#[async_trait]
impl OutputStore for FakeCommands {
    async fn save_output(&self, output: NewOutput) -> Result<OutputId, StoreError> {
        let mut outputs = lock(&self.outputs);
        let n = outputs
            .iter()
            .filter(|o| o.conversation == output.conversation)
            .count() as u64
            + 1;
        let id = OutputId::numbered(n);
        outputs.push(SavedOutput {
            id: id.clone(),
            conversation: output.conversation,
            argv: output.argv,
            exit_code: output.exit_code,
            text: output.text,
            removed: false,
        });
        Ok(id)
    }

    /// Size bound only: the fake keeps no dates nor workspaces, so `before` is ignored and every
    /// saved output counts; the oldest (first saved) go first, and the newest stays even when it
    /// alone passes `max_bytes`, as the contract says.
    async fn prune_outputs(
        &self,
        _workspace: &WorkspaceSlug,
        _before: Timestamp,
        max_bytes: u64,
    ) -> Result<u64, StoreError> {
        let mut kept = 0u64;
        let mut removed = 0;
        let mut outputs = lock(&self.outputs);
        for (i, o) in outputs.iter_mut().rev().filter(|o| !o.removed).enumerate() {
            kept += o.text.len() as u64;
            if i > 0 && kept > max_bytes {
                o.text.clear();
                o.removed = true;
                removed += 1;
            }
        }
        Ok(removed)
    }

    async fn output(
        &self,
        conversation: &ConversationId,
        id: &OutputId,
    ) -> Result<Option<SavedOutput>, StoreError> {
        Ok(lock(&self.outputs)
            .iter()
            .find(|o| &o.conversation == conversation && &o.id == id)
            .cloned())
    }
}

#[async_trait]
impl CoreGrantStore for FakeCommands {
    async fn core_grant(&self, workspace: &WorkspaceSlug) -> Result<CoreGrant, StoreError> {
        Ok(lock(&self.grants)
            .get(workspace)
            .cloned()
            .unwrap_or_default())
    }

    async fn set_core_grant(
        &self,
        workspace: &WorkspaceSlug,
        grant: &CoreGrant,
    ) -> Result<(), StoreError> {
        lock(&self.grants).insert(workspace.clone(), grant.clone());
        Ok(())
    }
}
