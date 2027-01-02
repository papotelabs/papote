//! One plugin component: linked once, instantiated in a store of its own, called one message
//! at a time (a component is single-threaded and cannot be entered twice).
//!
//! A call that traps (the epoch deadline, a bug) leaves the instance unusable: the component
//! model forbids entering an instance again after a trap. The runner then drops the store and
//! instantiates again from the linked `PluginPre`, so the next call works; **the plugin's
//! in-memory state is lost**, which is accepted (wiki: Plugin sandbox › Timeouts, memory and
//! state).
//!
//! Every instance gets the same WASI context, built once at start ([`crate::preopen`]): its
//! pre-opens are the folders opened and checked then, never opened again by their paths, so
//! a folder the component (or anyone) swapped for a link meanwhile is not followed.

use std::time::Duration;

use wasmtime::{Store, UpdateDeadline};
use wasmtime_wasi::WasiCtx;

use std::sync::Arc;

use crate::broker::Broker;
use crate::compiled::TICK;
use crate::state::{Lines, State};
use crate::timers::Timers;

/// The generated bindings of the `plugin` world (`wit/plugin.wit`).
pub mod bindings {
    wasmtime::component::bindgen!({
        path: "wit",
        world: "plugin",
        imports: {
            // A handle the component holds cannot fail to be found unless the runner lost it:
            // a trap then, not an answer the WIT has no room for.
            "papote:plugin/process": async | trappable,
            "papote:plugin/secrets/read": async,
            "papote:plugin/settings/get": async,
            "papote:plugin/slots/call": async,
            "papote:plugin/slots/contributions": async,
            "papote:plugin/claude/status": async,
            "papote:plugin/provider/status": async,
            "papote:plugin/provider/detect": async,
            "papote:plugin/anthropic/status": async,
            "papote:plugin/browser/request": async,
            "papote:plugin/terminal/request": async,
            "papote:plugin/run/request": async,
            "papote:plugin/conversation/request": async,
            "papote:plugin/confirm/request": async,
            "papote:plugin/automation/request": async,
            "papote:plugin/accounts/request": async,
            // The system trash blocks (COM on Windows): run off the async threads.
            "papote:plugin/trash": async,
        },
        with: { "papote:plugin/process/child": crate::child::Child },
        exports: { default: async },
    });
}

use bindings::PluginPre;

/// The deadline while instantiating: start-up runs little plugin code (a JavaScript plugin's
/// top level ran at build time), but a component may have a start function.
const INSTANTIATE_LIMIT: Duration = Duration::from_secs(20);

/// Slack beyond a call's limit for a host wait, which the epoch deadline does not interrupt.
const HOST_WAIT_SLACK: Duration = Duration::from_secs(1);

/// What a call ended with.
#[derive(Debug)]
pub enum Outcome {
    /// The component answered (nothing for a notification).
    Answer(Option<String>),
    /// The call was ended and the component instantiated again before this returned.
    Failed {
        /// `data.reason` of the `-32005` error: `timeout` past the limit, `unavailable` for a
        /// trap.
        reason: &'static str,
        /// For the log.
        detail: String,
    },
}

/// A running plugin.
pub struct Plugin {
    pre: PluginPre<State>,
    /// The memory cap of each instance, in bytes.
    memory: usize,
    lines: Lines,
    broker: Arc<Broker>,
    /// The instance's timers ([`crate::timers`]), cleared when it is started again.
    timers: Timers,
    store: Store<State>,
    bindings: bindings::Plugin,
}

impl Plugin {
    /// Instantiates the component in a fresh store around `wasi`, the context built and
    /// checked at start, which every later instance reuses.
    pub async fn start(
        pre: PluginPre<State>,
        wasi: WasiCtx,
        memory: usize,
        lines: Lines,
        broker: Arc<Broker>,
    ) -> anyhow::Result<Self> {
        let timers = Timers::default();
        let state = State::new(wasi, memory, lines.clone(), broker.clone(), timers.clone());
        let (store, bindings) = instantiate(&pre, state).await?;
        Ok(Self {
            pre,
            memory,
            lines,
            broker,
            timers,
            store,
            bindings,
        })
    }

    /// The timers the component set, whose ticks the runner's loop delivers.
    pub fn timers(&self) -> &Timers {
        &self.timers
    }

    /// Passes one JSON-RPC message to `rpc.handle`. `limit` bounds the call's wall-clock
    /// time, host waits included: the epoch deadline ends guest code that runs past it, and a
    /// host wait past it (with a little slack) ends the call. The time the core is asked about
    /// an access is not counted by either ([`crate::held`]).
    pub async fn handle(&mut self, message: &str, limit: Duration) -> anyhow::Result<Outcome> {
        self.store.data_mut().start_budget(limit);
        let budget = self.store.data().budget;
        self.store.set_epoch_deadline(ticks(limit));
        let broker = self.broker.clone();
        let ended = {
            let call = self
                .bindings
                .papote_plugin_rpc()
                .call_handle(&mut self.store, message);
            tokio::pin!(call);
            loop {
                // A report of progress gives a view's call more than its budget.
                let left = budget
                    .remaining(&broker.held, HOST_WAIT_SLACK)
                    .max(broker.progress.left(HOST_WAIT_SLACK));
                if left.is_zero() {
                    break None;
                }
                // Past `left` the budget is read again: a question to the person moved its end.
                if let Ok(ended) = tokio::time::timeout(left, call.as_mut()).await {
                    break Some(ended);
                }
            }
        };
        let failed = match ended {
            Some(Ok(answer)) => return Ok(Outcome::Answer(answer)),
            Some(Err(e)) => {
                let interrupted = e
                    .downcast_ref::<wasmtime::Trap>()
                    .is_some_and(|t| *t == wasmtime::Trap::Interrupt);
                Outcome::Failed {
                    reason: if interrupted {
                        "timeout"
                    } else {
                        "unavailable"
                    },
                    detail: format!("{e:#}"),
                }
            }
            None => Outcome::Failed {
                reason: "timeout",
                detail: "a host wait outlasted the limit".into(),
            },
        };
        // The failed store gives its WASI context, the same pre-opened handles, to the next. The
        // placeholder holds no pre-open and is never instantiated: an error here ends the runner.
        let placeholder = Store::new(
            self.pre.engine(),
            State::new(
                WasiCtx::builder().build(),
                0,
                self.lines.clone(),
                self.broker.clone(),
                Timers::default(),
            ),
        );
        let failed_store = std::mem::replace(&mut self.store, placeholder);
        let state = State::new(
            failed_store.into_data().into_wasi(),
            self.memory,
            self.lines.clone(),
            self.broker.clone(),
            self.timers.clone(),
        );
        // The timers were the lost instance's: the new one knows nothing of them.
        let cleared = self.timers.clear_all();
        if cleared > 0 {
            eprintln!("runner: {cleared} timer(s) cleared with the instance");
        }
        let (store, bindings) = instantiate(&self.pre, state).await?;
        self.store = store;
        self.bindings = bindings;
        Ok(failed)
    }
}

/// `limit` in epoch ticks, at least one.
fn ticks(limit: Duration) -> u64 {
    u64::try_from(limit.as_millis() / TICK.as_millis())
        .unwrap_or(u64::MAX)
        .max(1)
}

async fn instantiate(
    pre: &PluginPre<State>,
    state: State,
) -> anyhow::Result<(Store<State>, bindings::Plugin)> {
    let mut store = Store::new(pre.engine(), state);
    store.limiter(|s| &mut s.limits);
    // At the deadline, the guest goes on for what is left of the call's allowance, which the
    // time held for the person extends; once none is left it traps as `epoch_deadline_trap`
    // would, so a timeout still reads as `Trap::Interrupt`.
    store.epoch_deadline_callback(|ctx| {
        let left = ctx.data().time_left();
        if left.is_zero() {
            Err(wasmtime::Trap::Interrupt.into())
        } else {
            Ok(UpdateDeadline::Continue(ticks(left)))
        }
    });
    store.data_mut().start_budget(INSTANTIATE_LIMIT);
    store.set_epoch_deadline(ticks(INSTANTIATE_LIMIT));
    let bindings = pre.instantiate_async(&mut store).await?;
    Ok((store, bindings))
}
