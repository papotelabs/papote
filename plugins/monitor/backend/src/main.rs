//! Monitor's native backend: papote-server starts it from plugin.json's `backend` argv, with
//! `PAPOTE_WORKSPACE` and `PAPOTE_PLUGIN` set, and speaks JSON-RPC 2.0 to it, one message per
//! line on stdin and stdout (`crates/papote-plugin-host/src/client.rs`). The SDK's dispatcher
//! answers each line; a thread samples the server's tree meanwhile, another measures
//! Papote's storage every 10 minutes, and a third looks the public IP up (api.ipify.org, its
//! only network request; none while `publicIp` is off). After each sample the sampler evaluates
//! the alerts and writes their notices and the status items' changes (`alerting.rs`). Before a
//! sample, at most every 10 s, the sampler asks the core `processes.owners` (who owns each
//! process, `owners.rs`); the core's answer comes on stdin and is handed over (`core_ask.rs`).
//!
//! Read-only: it never stops or signals a process and never deletes a file. Stdout carries
//! the protocol only; the log is stderr.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod alerting;
mod alerts;
mod asked;
mod config;
mod conversations;
mod core_ask;
mod disk;
mod disk_report;
mod history;
mod kind;
mod lan;
mod lookup;
mod measurer;
mod owners;
mod places;
mod plugin;
mod public_ip;
mod report;
mod sampler;
mod series;
mod tree;
mod walk;
mod walking;
mod words;

use plugin::{Monitor, Shared};
use sampler::Sampler;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn main() {
    // The background activities (the disk walk's, `walking.rs`) are lines of stdout, written
    // under its lock as `send` writes its own.
    papote_plugin_sdk::background::send_on_stdout();
    let shared = Arc::new(Shared::default());
    shared.lock().workspace = std::env::var("PAPOTE_WORKSPACE").ok();
    let sampling = Arc::clone(&shared);
    let spawned = std::thread::Builder::new()
        .name("sampler".into())
        .spawn(move || match Sampler::new() {
            Ok(sampler) => sample_forever(sampler, &sampling),
            Err(why) => eprintln!("monitor: cannot watch papote-server: {why}"),
        });
    if let Err(why) = spawned {
        eprintln!("monitor: cannot start the sampler: {why}");
    }
    let measuring = Arc::clone(&shared);
    let spawned = std::thread::Builder::new()
        .name("disk".into())
        .spawn(move || measurer::measure_forever(&measuring, unix_now));
    if let Err(why) = spawned {
        eprintln!("monitor: cannot start the disk thread: {why}");
    }
    let looking = Arc::clone(&shared);
    let spawned = std::thread::Builder::new()
        .name("public-ip".into())
        .spawn(move || lookup::look_up_forever(&looking, unix_now, lookup::fetch));
    if let Err(why) = spawned {
        eprintln!("monitor: cannot start the public IP thread: {why}");
    }
    serve(&shared);
}

/// Answers each line of stdin until it closes (the server stopped Monitor or ended).
fn serve(shared: &Arc<Shared>) {
    let mut server = papote_plugin_sdk::Server::new(Monitor {
        shared: Arc::clone(shared),
    });
    for line in std::io::stdin().lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(why) => {
                eprintln!("monitor: cannot read stdin: {why}");
                break;
            }
        };
        if line.trim().is_empty() || shared.core.deliver(&line) {
            continue;
        }
        note_version(shared, &line);
        let answer = server.handle(&line);
        let queued = server.outbox().take();
        if let Err(why) = send(answer.into_iter().chain(queued)) {
            eprintln!("monitor: cannot write stdout: {why}");
            break;
        }
    }
}

/// Writes whole lines under stdout's lock, so a line from another thread never splits one.
fn send(lines: impl Iterator<Item = String>) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    for line in lines {
        out.write_all(line.as_bytes())?;
        out.write_all(b"\n")?;
    }
    out.flush()
}

/// Keeps Papote's version from `initialize`'s `clientInfo`, for the tab's header.
fn note_version(shared: &Shared, line: &str) {
    if !line.contains("\"initialize\"") {
        return;
    }
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return;
    };
    if msg["method"] == "initialize"
        && let Some(v) = msg["params"]["clientInfo"]["version"].as_str()
    {
        shared.lock().context.version = Some(v.to_string());
    }
}

/// Samples, records, evaluates the alerts and writes what they say, then waits `sampleSeconds` while a view watches, else 10 s; a change of
/// settings or a view's first call wakes it to work the wait out again.
fn sample_forever(mut sampler: Sampler, shared: &Shared) {
    {
        let mut st = shared.lock();
        st.context.cpus = sampler.cpus();
        st.context.memory = sampler.memory();
    }
    let mut last_error: Option<String> = None;
    loop {
        let started = Instant::now();
        let (all, ask) = {
            let st = shared.lock();
            (st.others_due(started), st.owners_due(started))
        };
        if ask {
            let answer = shared
                .core
                .ask(owners::METHOD, json!({}), owners::WAIT, |line| {
                    send(std::iter::once(line))
                });
            let error = shared.lock().keep_owners(answer, started);
            if error.is_some() && error != last_error {
                eprintln!(
                    "monitor: who owns the processes is not known this time ({}); the last answer stays",
                    error.as_deref().unwrap_or_default()
                );
            }
            last_error = error;
        }
        let owners = shared.lock().owners.clone();
        let (snap, others) = sampler.sample(unix_now(), all, &owners);
        let mut st = shared.lock();
        st.keep_others(others, all, started);
        let config = st.config.clone();
        st.history
            .record(&snap, |k| config.counts(k), config.retention());
        st.snapshot = snap;
        let lines = alerting::after_sample(&mut st);
        drop(st);
        if let Err(why) = send(lines.into_iter()) {
            eprintln!("monitor: cannot write stdout: {why}");
        }
        let mut st = shared.lock();
        loop {
            let watched = st.watched(Instant::now());
            let interval = st.config.interval(watched);
            st.context.interval = interval;
            let due = started + Duration::from_secs(interval);
            let Some(left) = due
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
            else {
                break;
            };
            st = match shared.wake.wait_timeout(st, left) {
                Ok((st, _)) => st,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
