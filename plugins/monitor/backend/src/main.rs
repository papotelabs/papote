//! Monitor's native backend: papote-server starts it from plugin.json's `backend` argv, with
//! `PAPOTE_WORKSPACE` and `PAPOTE_PLUGIN` set, and speaks JSON-RPC 2.0 to it, one message per
//! line on stdin and stdout (`crates/papote-plugin-host/src/client.rs`). The SDK's dispatcher
//! answers each line; a thread samples the server's tree meanwhile, another measures
//! Papote's storage every 10 minutes, and a third looks the public IP up (api.ipify.org, its
//! only network request; none while `publicIp` is off). After each sample the sampler evaluates
//! the alerts and writes their notices and the status items' changes (`alerting.rs`).
//!
//! Read-only: it never stops or signals a process and never deletes a file. Stdout carries
//! the protocol only; the log is stderr.

mod alerting;
mod alerts;
mod config;
mod disk;
mod disk_report;
mod history;
mod kind;
mod lan;
mod lookup;
mod measurer;
mod places;
mod plugin;
mod public_ip;
mod report;
mod sampler;
mod series;
mod tree;
mod walk;
mod words;

use plugin::{Monitor, Shared};
use sampler::Sampler;
use serde_json::Value;
use std::io::{BufRead, Write};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn main() {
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
        if line.trim().is_empty() {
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
    loop {
        let started = Instant::now();
        let all = shared.lock().all_mode(Instant::now());
        let (snap, others) = sampler.sample(unix_now(), all);
        let mut st = shared.lock();
        st.others = others;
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
