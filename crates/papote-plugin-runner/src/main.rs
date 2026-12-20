//! `papote-plugin-runner`: runs one plugin backend built as a WebAssembly component, with only
//! what its grant allows, and relays JSON-RPC between stdio and the component (wiki: Plugin
//! sandbox › The runner).
//!
//! The channel:
//! - **First line on stdin:** the [`StartConfig`] the core computed from the recorded grant, as
//!   JSON. It is read before anything else and is the runner's only source of what the plugin
//!   may reach.
//! - **Then one JSON-RPC message per line**, passed to the component's
//!   `papote:plugin/rpc.handle`; its answer, and each notification it sends through
//!   `papote:plugin/host.notify`, are one line each on stdout. Messages are handled one at a
//!   time, in order ([`serve`]).
//! - **Ticks of the plugin's timers** (`papote:plugin/timers`, [`timers`]): when one is due the
//!   component is handed the notification `papote/timer` between the core's messages, so it
//!   can push notifications on its own clock.
//! - **stderr** is the runner's log and the component's own stdout and stderr, so a stray print
//!   cannot corrupt the channel.
//! - **The runner's own lines** (wiki: Plugin sandbox › The runner, it is the broker): an
//!   `activity` notification for each network request, socket, program run, secret and
//!   file open or refusal ([`core::Core::report`]; file uses folded per window,
//!   [`file_report`]), and the runner's requests (a secret's value, `grant.ask` for an access
//!   the grant does not list, …), answered by the core while the component waits
//!   ([`core::Core::route`]). All are written by a thread of their own ([`lines`]). The
//!   component reaches the network, programs and secrets only through the checks of
//!   [`network`], [`sockets`], [`programs`] and [`broker`].
//!
//! A call that runs past its limit (the tool-call limit for `tools/call`, for anything else the
//! limit the core gave in its `params._meta`, else the handler limit) or traps is answered with `-32005` (`data.reason` `timeout` or `unavailable`)
//! and the component is instantiated again, its in-memory state lost. A call that waited its
//! turn for longer than the core waits for its answer is answered `-32005` (`timeout`) without
//! being run, the component kept ([`incoming`]). An answer off the
//! protocol (another id, not JSON, a request, none to a request) is answered `-32005`
//! (`protocol`) instead, the component kept ([`answer::check`]). The runner ends when stdin
//! closes.
//!
//! **Compile-only mode,** `--compile <component> <cache folder>`: fills the compiled-code cache
//! and exits ([`compile_only`]); the host runs it ahead of a plugin's first start.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod answer;
mod broker;
mod child;
mod compiled;
mod config;
mod core;
mod file_report;
mod files;
mod held;
mod incoming;
mod limits;
mod lines;
mod lookups;
mod nested_links;
mod network;
mod network_accounts;
mod plugin;
mod preopen;
mod process_host;
mod programs;
mod progress_window;
mod run_folder;
mod serve;
mod sockets;
mod state;
mod timers;
mod trash;
mod workspace_folders;

use std::time::Duration;

use anyhow::Context;
use papote_core::plugin::sandbox::StartConfig;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::broker::Broker;
use crate::compiled::TICK;
use crate::core::Core;
use crate::plugin::Plugin;
use crate::state::Lines;

/// Runs, then exits with the outcome. The runtime is shut down in the background: the task
/// reading stdin sits in a blocking read, which a plain shutdown would wait for, so a runner
/// that failed to start would never end. `main` then returns rather than calling
/// `std::process::exit`, which on Windows skips the C runtime's exit handlers, the coverage
/// profile's writer among them (rust-lang/rust#77553); the threads left are ended with the
/// process all the same.
fn main() -> std::process::ExitCode {
    let outcome = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|runtime| {
            let outcome = runtime.block_on(run());
            runtime.shutdown_background();
            outcome
        });
    match outcome {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e:?}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run() -> anyhow::Result<()> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == COMPILE) {
        return compile_only(&args[1..]).await;
    }
    let mut input = BufReader::new(tokio::io::stdin()).lines();
    let first = input
        .next_line()
        .await?
        .context("stdin closed before the start configuration")?;
    let config: StartConfig =
        serde_json::from_str(&first).context("reading the start configuration")?;
    let lines = Lines::stdout();
    // Dropped last, when `run` returns, ended or failed: the queued lines go out first.
    let _drain = lines::DrainOnDrop(lines.clone(), STOP_LIMIT);
    let core = Core::new(lines.clone());
    let broker = Broker::new(&config, core.clone());
    broker::flush_files_every(&broker, file_report::WINDOW);
    let sockets = sockets::check(broker.clone());
    let prepared = tokio::task::spawn_blocking(move || config::prepare(config)).await??;
    // Built once, from the folders opened and checked by `prepare`; every instance reuses it.
    let (prepared, mut wasi) = tokio::task::spawn_blocking(move || {
        preopen::context(&prepared.config, &prepared.opened, sockets).map(|wasi| (prepared, wasi))
    })
    .await??;
    preopen::verify(&mut wasi, &prepared.opened).await?;
    // The runner's own helpers (trash, a run's folders) reach only these folders.
    broker.pin(&prepared.opened);
    let config = prepared.config;
    // Leftovers of this plugin's runners that crashed, swept while the plugin starts.
    programs::sweep_stale(config.own_data.clone());
    // The undo copies of a previous run, whose tokens are gone (`papote:trash`).
    let leftovers = broker.clone();
    tokio::task::spawn_blocking(move || leftovers.undo.clear_leftovers()).await?;

    let engine = compiled::engine()?;
    let ticker = engine.clone();
    // The epoch clock: a deadline of n ticks ends guest code after about n × TICK. A plain
    // thread, so a guest spinning on a runtime thread cannot hold it up.
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(TICK);
            ticker.increment_epoch();
        }
    });

    let (component_path, cache_dir) = (config.component.clone(), config.compiled_cache.clone());
    let loader = engine.clone();
    let component =
        tokio::task::spawn_blocking(move || compiled::load(&loader, &component_path, &cache_dir))
            .await??;
    let pre = compiled::link(&engine, &component)?;
    let limits = config.limits;
    eprintln!(
        "runner: {} in {} started, {} pre-opens",
        config.plugin,
        config.workspace,
        config.preopens.len()
    );
    let memory = usize::try_from(limits.memory_bytes).unwrap_or(usize::MAX);
    let live = broker.clone();
    let mut plugin = Plugin::start(pre, wasi, memory, lines.clone(), broker).await?;
    // From here on stdin is read by the router: the runner's own requests are answered, and
    // the core's grant updates applied, while the component is inside a call.
    let granted = live.clone();
    let messages = core.route(input, move |grant| granted.set_live(grant));
    #[cfg(unix)]
    stop_on_sigterm(live.clone(), lines.clone())?;
    let served = serve::serve(&mut plugin, messages, &lines, &live, limits).await;
    // stdin closed, or the runner failed: its programs end with it, then the folded file uses
    // of the last window go out.
    child::stop_all(&live, STOP_LIMIT).await;
    live.flush_files();
    served
}

/// How long the runner waits for its programs to be killed and their folders removed before it
/// exits anyway.
const STOP_LIMIT: Duration = Duration::from_secs(3);

/// On `SIGTERM` (the host stopping the runner, [`papote_process::Supervised::stop`]): kills the
/// programs, which lead process groups of their own the host's signal does not reach, reports
/// the last file uses, and exits.
#[cfg(unix)]
fn stop_on_sigterm(broker: std::sync::Arc<Broker>, lines: Lines) -> anyhow::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::spawn(async move {
        if terminate.recv().await.is_some() {
            child::stop_all(&broker, STOP_LIMIT).await;
            broker.flush_files();
            // `exit` runs no destructor: the lines queued are written first.
            let _ = tokio::task::spawn_blocking(move || lines.drain(STOP_LIMIT)).await;
            std::process::exit(0);
        }
    });
    Ok(())
}

/// The flag of the compile-only mode.
const COMPILE: &str = "--compile";

/// `papote-plugin-runner --compile <component> <cache folder>`: compiles the component into the
/// compiled-code cache, as a start would, and exits; nothing of the plugin runs. The host runs
/// it when a wasm plugin is added and at its own start, so that a plugin's first start loads
/// the compiled code instead of compiling under the start timeout. Exit 0 when the cache holds
/// the component compiled, its SHA-256 (lowercase hex, of the bytes compiled) the last line on
/// stdout: the host logs that digest, not one of the file read at another time. Otherwise the
/// error is on stderr.
async fn compile_only(args: &[std::ffi::OsString]) -> anyhow::Result<()> {
    let [component, cache_dir] = args else {
        anyhow::bail!("usage: papote-plugin-runner {COMPILE} <component.wasm> <cache folder>");
    };
    let (component, cache_dir) = (
        std::path::PathBuf::from(component),
        std::path::PathBuf::from(cache_dir),
    );
    let digest = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&cache_dir)
            .with_context(|| format!("creating {}", cache_dir.display()))?;
        let engine = compiled::engine()?;
        compiled::compile_to_cache(&engine, &component, &cache_dir)
    })
    .await??;
    println!("{digest}");
    Ok(())
}
