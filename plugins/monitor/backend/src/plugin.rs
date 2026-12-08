//! Monitor's tools and handlers over the state the sampler thread fills.
//!
//! - Tool `processes` (`monitor.processes` outside the plugin): `{ kind?, range?, top? }`.
//! - Handler `processes`: the same, with command lines, for the views.
//! - Handler `history`: `{ range?, pid?, startedAt? }`; without `pid` the total and each kind.
//! - Handler `clearHistory`: `{}` (**Clear the history**).
//! - Tool and handler `disk` (`monitor.disk`): `{ largest?, category? }`, Papote's storage
//!   ([`crate::disk_report`]).
//! - Handler `alerts`: `{}`; the alert settings, the alerts that hold with their culprits and
//!   the last day's starts and clears ([`crate::alerting::report`]).
//! - Handler `status`: `{ workspace, id }`, the status item `id`'s value (`usage`, `memory`,
//!   `alert`; [`crate::words::status`]). The sampler pushes each change with `status.changed`.
//! - Handler `addresses`: `{}`; `{ lan, publicIp }`, the computer's LAN address
//!   ([`crate::lan`]) and public IP ([`crate::public_ip`]). No tool: an agent has no need of it.
//!
//! Every tool call's working folder (`_meta["papote/workingFolder"]`) is kept: it shows the
//! disk thread this workspace's folder, which a native backend is not given.
//!
//! A view's call (`processes`, `history`) marks the tab as watched for [`WATCHED_FOR`]: the core
//! does not tell a plugin when its views open or close, so this is how the sampler learns it
//! may slow down to every 10 s.

use crate::alerting::{self, Outgoing};
use crate::alerts::Alerts;
use crate::config::Config;
use crate::core_ask::CoreAsk;
use crate::disk::Category;
use crate::disk_report::{self, DiskQuery, DiskState};
use crate::history::{History, Other, Snapshot};
use crate::kind::Kind;
use crate::owners::{self, Owners};
use crate::places::workspace_root;
use crate::public_ip::Lookup;
use crate::report::{self, Context, Query};
use crate::series::Range;
use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a view's call keeps the sampler at `sampleSeconds`. Views poll more often than
/// this while open.
pub const WATCHED_FOR: Duration = Duration::from_secs(30);

/// How often all mode reads the other processes: a little under the 10 s at which the views ask
/// for them (`OTHERS_MS` in `views/shared/poller.ts`), so each ask finds a fresh list.
pub const OTHERS_EVERY: Duration = Duration::from_secs(9);

/// Largest `top`.
const MAX_TOP: u64 = 500;

/// `disk`'s default and largest `largest`.
const LARGEST_DEFAULT: u64 = 10;
const MAX_LARGEST: u64 = 100;

/// What the sampler thread and the handlers share.
#[derive(Debug, Default)]
pub struct State {
    pub config: Config,
    pub history: History,
    pub snapshot: Snapshot,
    pub context: Context,
    /// Until when a view counts as open.
    pub watched_until: Option<Instant>,
    /// Until when the sampler also reads the computer's other processes ("All processes").
    pub all_until: Option<Instant>,
    /// The other processes of the last sample made in all mode; empty otherwise. Never stored in
    /// the history nor counted anywhere.
    pub others: Vec<Other>,
    /// When `others` was read.
    pub others_at: Option<Instant>,
    /// Disk sizes, from the disk thread.
    pub disk: DiskState,
    /// The public IP's lookups, from the lookup thread.
    pub public_ip: Lookup,
    /// Whether Papote's settings came (with `initialize`): the lookup thread waits for them, so
    /// that `publicIp` off is known before any request.
    pub settings_known: bool,
    /// The alerts' state, from the sampler and the disk thread.
    pub alerts: Alerts,
    /// Notices waiting and the status values last written.
    pub outgoing: Outgoing,
    /// This workspace's slug (`PAPOTE_WORKSPACE`), for the status item's link.
    pub workspace: Option<String>,
    /// Who owns each process, the core's last `processes.owners` answer ([`crate::owners`]).
    pub owners: Owners,
    /// When the sampler last asked the core for the owners, answered or not.
    pub owners_at: Option<Instant>,
}

impl State {
    /// Whether a view asked for data lately.
    pub fn watched(&self, now: Instant) -> bool {
        self.watched_until.is_some_and(|t| t > now)
    }

    /// Whether a view asked for the other processes lately (within [`WATCHED_FOR`]).
    pub fn all_mode(&self, now: Instant) -> bool {
        self.all_until.is_some_and(|t| t > now)
    }

    /// Whether this sample reads the other processes: in all mode, at most every
    /// [`OTHERS_EVERY`], as the views ask for them, not at every sample (hundreds of processes).
    pub fn others_due(&self, now: Instant) -> bool {
        self.all_mode(now)
            && self
                .others_at
                .is_none_or(|t| now.saturating_duration_since(t) >= OTHERS_EVERY)
    }

    /// Whether the sampler asks the core for the owners again: at most every
    /// [`owners::EVERY`], the last answer used in between.
    pub fn owners_due(&self, now: Instant) -> bool {
        self.owners_at
            .is_none_or(|t| now.saturating_duration_since(t) >= owners::EVERY)
    }

    /// Keeps the core's answer to `processes.owners` asked at `now`; an error (`-32001` while the
    /// core stops, no answer in time) keeps the last owners.
    pub fn keep_owners(&mut self, answer: Result<Value, String>, now: Instant) -> Option<String> {
        self.owners_at = Some(now);
        let read = answer.and_then(|v| {
            Owners::parse(&v).ok_or_else(|| "an answer of another shape".to_string())
        });
        match read {
            Ok(owners) => {
                self.owners = owners;
                None
            }
            Err(why) => Some(why),
        }
    }

    /// Keeps what a sample read of the other processes (`read`: it read them at `now`); out of all
    /// mode, forgets them.
    pub fn keep_others(&mut self, others: Vec<Other>, read: bool, now: Instant) {
        if read {
            self.others = others;
            self.others_at = Some(now);
        } else if !self.all_mode(now) {
            self.others.clear();
            self.others_at = None;
        }
    }
}

/// The state, the bell that wakes the sampler when its pace may change, the one that has the
/// disk thread measure again, and the one that has the lookup thread read the settings again.
#[derive(Debug, Default)]
pub struct Shared {
    pub state: Mutex<State>,
    pub wake: Condvar,
    pub measure: Condvar,
    pub lookup: Condvar,
    /// Monitor's requests to the core waiting for their answer.
    pub core: CoreAsk,
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// The plugin as the SDK's dispatcher serves it.
pub struct Monitor {
    pub shared: Arc<Shared>,
}

impl Monitor {
    /// A view asked for data: keep the sampler fast, and wake it if it was slow.
    fn watched(&self) {
        let now = Instant::now();
        let mut st = self.shared.lock();
        let was = st.watched(now);
        st.watched_until = Some(now + WATCHED_FOR);
        drop(st);
        if !was {
            self.shared.wake.notify_all();
        }
    }

    /// Marks the tab as watched unless the view passed `watch: false` (the Dashboard panel,
    /// which must not keep the sampler fast); a `watch` that is not a boolean is an error.
    fn watching(&self, params: &Value) -> Result<(), RpcError> {
        let watch = Args::new(params)
            .opt_bool("watch")
            .map_err(RpcError::invalid_params)?;
        if watch.unwrap_or(true) {
            self.watched();
        }
        Ok(())
    }

    fn processes(&self, params: &Value, commands: bool) -> Result<Value, String> {
        let args = Args::new(params);
        // `watch` is the view handler's alone (see `watching`); the tool has no such argument.
        args.only(if commands {
            &["kind", "range", "top", "watch", "all"]
        } else {
            &["kind", "range", "top"]
        })?;
        let kind = match args.opt_string("kind")? {
            Some(k) => Some(Kind::parse(k).ok_or_else(|| {
                format!("kind: {k:?} is none of server, agent, lsp, plugin, terminal, other")
            })?),
            None => None,
        };
        let range = range(&args)?;
        let top = args.opt_int("top", 1..=MAX_TOP)?.map(|t| t as usize);
        // `all` is the view handler's alone: the tool never lists other processes.
        let all = commands && args.opt_bool("all")?.unwrap_or(false);
        let mut st = self.shared.lock();
        let q = Query {
            kind,
            range,
            top,
            commands,
        };
        let mut answer = report::processes(&st.snapshot, &st.history, &st.config, &st.context, &q);
        if commands {
            // The views open a conversation of this workspace beside the tab, another's by its
            // entry address.
            answer["workspace"] = json!(st.workspace);
        }
        if all {
            let now = Instant::now();
            let was = st.all_mode(now);
            st.all_until = Some(now + WATCHED_FOR);
            let (rows, total) = report::others(&st.others);
            answer["others"] = rows;
            answer["othersTotal"] = total;
            drop(st);
            if !was {
                self.shared.wake.notify_all();
            }
        }
        Ok(answer)
    }

    fn disk(&self, params: &Value) -> Result<Value, String> {
        let args = Args::new(params);
        args.only(&["largest", "category"])?;
        let largest = args.opt_int("largest", 0..=MAX_LARGEST)?;
        let category = match args.opt_string("category")? {
            Some(c) => Some(Category::parse(c).ok_or_else(|| {
                format!(
                    "category: {c:?} is none of store, plugin-data, plugins, claude-tmp, logs, other, worktrees, mockups"
                )
            })?),
            None => None,
        };
        let q = DiskQuery {
            largest: largest.unwrap_or(LARGEST_DEFAULT) as usize,
            category,
        };
        Ok(disk_report::report(&self.shared.lock().disk, &q))
    }

    /// Keeps the workspace a tool call's working folder is in; a new one has the disk thread
    /// measure again (at most once a minute: [`crate::measurer::MIN_GAP`]). A folder in no
    /// workspace with worktrees or mockups adds nothing to measure.
    fn saw(&self, meta: &Value) {
        let Some(folder) = meta["papote/workingFolder"]
            .as_str()
            .filter(|f| !f.is_empty())
        else {
            return;
        };
        let Some(root) = workspace_root(Path::new(folder)) else {
            return;
        };
        if self.shared.lock().disk.saw(root) {
            self.shared.measure.notify_all();
        }
    }

    /// `addresses`: the LAN address, read now, and the public IP as last looked up.
    fn addresses(&self, params: &Value) -> Result<Value, RpcError> {
        Args::new(params)
            .only(&[])
            .map_err(RpcError::invalid_params)?;
        let lan = crate::lan::read();
        let st = self.shared.lock();
        Ok(json!({
            "lan": crate::lan::report(lan.as_ref()),
            "publicIp": st.public_ip.report(st.config.public_ip),
        }))
    }

    fn history(&self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        let read = || -> Result<_, String> {
            args.only(&["range", "pid", "startedAt", "watch"])?;
            let pid = args.opt_int("pid", 0..=u64::from(u32::MAX))?;
            let pid = pid
                .map(|p| u32::try_from(p).map_err(|e| e.to_string()))
                .transpose()?;
            Ok((range(&args)?, pid, args.opt_int_at_least("startedAt", 0)?))
        };
        let (range, pid, started) = read().map_err(RpcError::invalid_params)?;
        let st = self.shared.lock();
        let now = st.snapshot.at;
        match pid {
            None => Ok(report::kinds_history(&st.history, range, now)),
            Some(pid) => report::process_history(&st.history, pid, started, range, now)
                .ok_or_else(|| RpcError::failed(format!("no history of process {pid}"))),
        }
    }
}

/// `range`: `10m`, `1h` or `24h`, `1h` when left out.
fn range(args: &Args<'_>) -> Result<Range, String> {
    match args.opt_string("range")? {
        None => Ok(Range::Hour),
        Some(r) => Range::parse(r).ok_or_else(|| format!("range: {r:?} is none of 10m, 1h, 24h")),
    }
}

impl Plugin for Monitor {
    const NAME: &'static str = "monitor";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn tools(&self) -> Value {
        json!([{
            "name": "disk",
            "description": "Papote's storage, measured every 10 minutes: the size of each part of its data folder (store: papote.db and its -wal, -shm and migration snapshots; plugin-data: plugins' data and caches; plugins: installed and compiled plugins; claude-tmp: Claude Code's temporary files; logs; other), with the change over 24 h, the free and total space of the data folder's drive, and the largest files and folders. Worktrees (.papote/work) and mockups (.papote/mockups) are in the workspaces, reported apart and not counted in the data folder's total; only workspaces seen through a tool call or a running agent, language server or terminal are measured. Sizes are files' lengths in bytes; links and junctions are not followed. Read-only: nothing here deletes anything; freeing space is the owner's (remove a worktree from Git, a plugin from the workspace).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "largest": { "type": "integer", "minimum": 0, "maximum": MAX_LARGEST, "description": "How many of the largest files and folders to list. Default 10." },
                    "category": { "type": "string", "enum": ["store", "plugin-data", "plugins", "claude-tmp", "logs", "other", "worktrees", "mockups"], "description": "Only this category, in the parts and the largest items. All when left out." }
                },
                "additionalProperties": false
            }
        }, {
            "name": "processes",
            "description": "Papote's own processes: papote-server and every process it started (agent sessions, language servers, plugin processes, terminal sessions), as a tree in draw order. Each has its kind, CPU (percent of the whole computer) and resident memory now, its peak over the range, and its owner as Papote recorded it: `owner` is null when unknown, else has a `kind` (conversation: `id`, `title`, `workspace`; compaction: `conversation`, `title`, `workspace`; plugin: `id`, `workspace`; terminal: `session`, `conversation`, `workspace`; browser) and `inherited` (true when the process got it from the process that started it). With every kind or kind agent, `byConversation` sums memory per conversation, most first: `id`, `title`, `workspace`, `processes`, `memoryNow` and `memoryPeak` over the range (bytes), so you can name the conversation that holds the memory. Totals are of the counted kinds. Read-only: Monitor only reads; nothing here can stop a process. The remedy is its owner's (restart a language server from its plugin, stop the turn of the conversation that owns an agent session).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["server", "agent", "lsp", "plugin", "terminal", "other"], "description": "Only this kind, with its parents for context. All kinds when left out." },
                    "range": { "type": "string", "enum": ["10m", "1h", "24h"], "description": "The span the peaks are taken over. Default 1h." },
                    "top": { "type": "integer", "minimum": 1, "maximum": MAX_TOP, "description": "Only the most memory-hungry processes, with their parents. Default all." }
                },
                "additionalProperties": false
            }
        }])
    }

    fn call_tool(&mut self, call: ToolCall<'_>, _out: &mut Outbox) -> Result<ToolResult, String> {
        self.saw(call.meta);
        match call.name {
            "processes" => Ok(ToolResult::json(&self.processes(call.arguments, false)?)),
            "disk" => Ok(ToolResult::json(&self.disk(call.arguments)?)),
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        _out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "processes" => {
                self.watching(params)?;
                self.processes(params, true)
                    .map_err(RpcError::invalid_params)
            }
            "history" => {
                self.watching(params)?;
                self.history(params)
            }
            "disk" => self.disk(params).map_err(RpcError::invalid_params),
            "addresses" => self.addresses(params),
            "alerts" => {
                Args::new(params)
                    .only(&[])
                    .map_err(RpcError::invalid_params)?;
                Ok(alerting::report(&self.shared.lock()))
            }
            "status" => {
                let id = params["id"].as_str().unwrap_or_default();
                if !crate::words::ITEMS.contains(&id) {
                    return Err(RpcError::invalid_params(format!(
                        "id: {id:?} is none of usage, memory, alert"
                    )));
                }
                Ok(alerting::status(&self.shared.lock(), id))
            }
            "clearHistory" => {
                Args::new(params)
                    .only(&[])
                    .map_err(RpcError::invalid_params)?;
                self.shared.lock().history.clear();
                Ok(json!({}))
            }
            _ => Err(RpcError::no_method(method)),
        }
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        let mut st = self.shared.lock();
        st.config = Config::from_settings(values);
        st.settings_known = true;
        alerting::after_settings(&mut st);
        drop(st);
        self.shared.wake.notify_all();
        self.shared.lookup.notify_all();
    }
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
