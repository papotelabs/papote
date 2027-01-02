//! The sidecar binary. Started by the Tauri app:
//!
//! 1. The app writes the per-launch token, then a newline, to the sidecar's standard input.
//! 2. The sidecar prints its start-up lines on standard output (`papote_core::boot`: the
//!    steps, the plugins read, what it waits on), binding 127.0.0.1 early (port 0 unless
//!    `--port`; `--listen <ip>:<port>` binds another address, see below), and ends them with
//!    one JSON line: `{"event":"ready","port":<n>,"api":<n>}`, or `{"event":"failed",...}`
//!    before exiting when it cannot start.
//! 3. The app hands the port and token to the shell, which opens
//!    `ws://127.0.0.1:<port>` with subprotocols `papote.v1` and `token.<token>`.
//!
//! Remote mode: with `--listen` on an address beyond loopback the server is a remote backend.
//! It then needs TLS (`--tls-cert` and `--tls-key`, or `--behind-tls-proxy`) and
//! `--public-origin https://<host>[:<port>]`, the only `Host` and `Origin` it accepts; it can
//! serve the built shell (`--shell-dir`), trust a proxy's `X-Forwarded-For` (`--trusted-proxy`)
//! and give browsers a session (`/papote/session`) in exchange for the access key. Failed
//! sign-ins are rate limited. Without these flags it listens on 127.0.0.1 only.
//!
//! Plugins are read from `--plugins-dir` folders (in a debug build, the repository's `plugins/`
//! by default); each runs in a workspace only once it is added there, started on demand.
//!
//! It stops gracefully ([`papote_server::shutdown`]) on SIGTERM, Ctrl-C, Ctrl-Break or a closed
//! console, and when stdin closes under `--exit-on-stdin-close` (how the app stops it); a second
//! signal during the stop exits at once.
//!
//! Logs go to standard error and never hold the token or the API key.

use anyhow::Context;
use papote_core::boot::{BootStep, FailureKind};
use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, EngineConfig};
use papote_core::plugin::activity_log::ActivityLog;
use papote_core::process_owners::ProcessOwners;
use papote_core::time::Clock;
use papote_plugin_host::InstalledStore;
use papote_plugin_host::installed::Incoming;
use papote_server::auth::Token;
use papote_server::boot_out::{BootOut, StartFailure};
use papote_server::config::{self, USAGE};
use papote_server::data_lock;
use papote_server::experimental::Experimental;
use papote_server::installed_methods::InstalledPlugins;
use papote_server::os_signals::Signals;
use papote_server::output_retention::spawn_output_retention;
use papote_server::plugin_loading::load_plugins;
use papote_server::shutdown::{self, StopReason, Trigger};
use papote_server::system::{SystemClock, UlidIds};
use papote_store_sqlite::SqliteStore;
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, BufReader};

mod start_services;
use start_services::{plugin_sources, providers, sandbox, secret_store, sweep_claude_tmp};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Before any child starts: they inherit it, and a child failing to start then exits with
    // a code rather than raising a modal box on the person's screen.
    papote_process::quiet_error_boxes();
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let boot = BootOut::stdout();
    boot.begin();
    let result = run(raw, &boot).await;
    if let Err(e) = &result {
        // A no-op once the ready line is out.
        boot.failed(&failure_of(e));
    }
    result
}

/// The failure an error carries as its context, else one of kind `other` with its text.
fn failure_of(error: &anyhow::Error) -> StartFailure {
    if let Some(known) = error.downcast_ref::<StartFailure>() {
        return known.clone();
    }
    StartFailure::new(
        FailureKind::Other,
        format!("the server stopped while starting ({error:#})."),
    )
}

async fn run(raw: Vec<String>, boot: &BootOut) -> anyhow::Result<()> {
    boot.step(BootStep::Server);
    let args = config::parse(raw, std::env::var("PAPOTE_MODEL").ok()).map_err(|e| {
        anyhow::anyhow!("{e}\n{USAGE}").context(StartFailure::new(
            FailureKind::Other,
            format!("the server was started with wrong arguments ({e})."),
        ))
    })?;

    // Remote mode is experimental: refused before anything is bound or opened. The flag is read
    // here only, so turning it off later does not stop a server already running.
    let flags_file = papote_server::experimental::path_in(&args.data_dir);
    // A look only: nothing is moved or written before the data folder's lock is held. A file
    // that cannot be read or parsed counts as the defaults (remote mode off, unless the argument
    // turns it on); it is set aside and said further down, by the load under the lock.
    let flags =
        tokio::task::spawn_blocking(move || papote_server::experimental::peek_file(&flags_file))
            .await?;
    papote_server::experimental::check_remote_backend(&args.network, args.remote_backend, flags)
        .map_err(|e| {
            anyhow::anyhow!("{e}").context(StartFailure::new(
                FailureKind::Other,
                format!("the server cannot start in remote mode ({e})."),
            ))
        })?;

    let mut stdin = BufReader::new(tokio::io::stdin());
    let mut line = String::new();
    stdin
        .read_line(&mut line)
        .await
        .context("reading the token from stdin")?;
    let token = Token::parse(&line).context("the first line of stdin must be the token")?;
    // A remote backend's key is what keeps a guess out (the limiter never slows one): refused
    // when it is plainly not random. The local sidecar's token is made by the app.
    if args.network.public_origin.is_some() && token.is_plainly_not_random() {
        return Err(
            anyhow::anyhow!(papote_server::auth::WEAK_KEY_ADVICE).context(StartFailure::new(
                FailureKind::Other,
                format!(
                    "the server cannot start in remote mode ({}).",
                    papote_server::auth::WEAK_KEY_ADVICE
                ),
            )),
        );
    }

    tokio::fs::create_dir_all(&args.data_dir)
        .await
        .with_context(|| {
            StartFailure::new(
                FailureKind::DataFolder,
                format!(
                    "the data folder {} cannot be created.",
                    args.data_dir.display()
                ),
            )
        })?;
    // One server per data folder, held until the process ends (wiki: Hosted server updates):
    // a second one would write the same database, and a failed migration's restore would
    // replace the file under it.
    let lock_dir = args.data_dir.clone();
    let _data_lock =
        tokio::task::spawn_blocking(move || data_lock::acquire_within(&lock_dir, data_lock::WAIT))
            .await?
            .map_err(|e| {
                let failure = StartFailure::new(FailureKind::Database, e.to_string());
                anyhow::Error::new(failure)
            })?;
    // Bound first, so a port in use fails the start before the slower steps.
    let network = &args.network;
    let listener = papote_server::bind_addr(network.listen)
        .await
        .map_err(|e| anyhow::Error::new(StartFailure::of_listen(network.listen, &e)))?;
    let bound = listener.local_addr()?;
    let port = bound.port();
    // The certificate, the key and the shell's folder are read now: a wrong path stops the
    // start here, saying which flag.
    let front =
        papote_server::build_front(network, token, args.origins.clone(), port).map_err(|e| {
            anyhow::Error::new(StartFailure::new(
                FailureKind::Other,
                format!("the server cannot serve as asked ({e})."),
            ))
        })?;
    let mode = network.describe();
    let shell = if network.shell_dir.is_some() {
        ", serving the shell"
    } else {
        ""
    };
    boot.log(format_args!("listening on {bound} ({mode}{shell})"));
    eprintln!("papote-server: bound {bound} ({mode}{shell})");

    // The core proxy for the programs wasm plugins run and for native plugins, on loopback; it
    // lives as long as the server. Its activity is logged here and goes to the core's Activity
    // once the app below exists (no plugin runs before that).
    boot.waiting("the plugin proxy");
    let activity_log: Arc<OnceLock<Arc<ActivityLog>>> = Arc::default();
    let proxy_log = activity_log.clone();
    let proxy = papote_proxy::Proxy::start(Arc::new(move |activity| {
        eprintln!("papote-server: {activity}");
        if let Some(log) = proxy_log.get() {
            log.record(activity);
        }
    }))
    .await
    .context("starting the plugin proxy")?;
    let sandbox = sandbox(&args.data_dir, proxy.handle())?;
    let db = args.data_dir.join("papote.db");
    let db_shown = db.display().to_string();
    boot.waiting(format_args!("the database {db_shown}"));
    let store = tokio::task::spawn_blocking(move || SqliteStore::open(&db))
        .await?
        .map_err(|e| {
            let failure = StartFailure::of_open(&e, &db_shown);
            // Written for the person, its text holds the cause: alone, it prints as one line.
            match e.for_the_person() {
                true => anyhow::Error::new(failure),
                false => anyhow::Error::new(e).context(failure),
            }
        })?;
    boot.log("database open");
    // The messages written before the search index existed are read into it beside the start,
    // never in it: `conversation.search` finds titles at once and messages as they are read.
    // A failure is tried again a few times before it waits for the next start.
    tokio::spawn(papote_server::search_index::fill(store.clone()));
    // Before the providers: an Anthropic, OpenAI, Mistral or Mammouth key may be saved in it.
    boot.waiting("the secret store");
    let secrets = secret_store(&args.data_dir, boot).await?;

    // The sidecar detects and chooses (Settings › Providers & models); a Detect does again.
    boot.waiting("the providers");
    // Who owns each process the server starts: one registry, shared by every spawn's owner.
    let owners = ProcessOwners::new(Arc::new(SystemClock));
    let providers = providers(
        &args,
        Arc::new(store.clone()),
        boot,
        owners.clone(),
        secrets.clone(),
    )
    .await?;
    let sweep_store = store.clone();

    boot.step(BootStep::Plugins);
    let installed = Arc::new(InstalledStore::new(&sandbox.app_data));
    // Read first: its saved local folders are plugin folders too, and a damaged file is set
    // aside and said once, here.
    let mut sources = plugin_sources(&args, &sandbox.app_data, boot).await?;
    sources.command_line = papote_server::plugin_loading::plugin_dirs(&args.plugin_dirs);
    let saved = sources.store.clone();
    let saved = tokio::task::spawn_blocking(move || saved.read()).await?;
    let saved = papote_server::local_sources::saved_folders(&saved.file);
    let granted = papote_server::plugin_loading::granted_places(&store).await;
    let catalog = load_plugins(
        &args.plugin_dirs,
        &saved,
        installed.clone(),
        granted,
        boot.clone(),
    )
    .await?;
    // Their rows say when they were read: now, for all of them.
    let read_at = SystemClock.now();
    for dir in sources.command_line.iter().chain(&saved) {
        sources.folder_reads.read(dir, read_at);
    }
    let mut stores = papote_server::Stores::sqlite(Arc::new(store));
    stores.secrets = secrets;
    stores.owners = owners;
    let incoming = Arc::new(Incoming::new(&sandbox.app_data));
    let sweep = incoming.clone();
    for w in tokio::task::spawn_blocking(move || sweep.sweep()).await? {
        eprintln!("papote-server: plugin candidates left by the last run: {w}");
    }
    stores.installed = Some(InstalledPlugins {
        store: installed,
        local: Default::default(),
        incoming,
    });
    stores.sources = Some(sources);
    // Papote-wide, beside the database: a damaged file gives every flag its default. It is
    // moved aside here, under the data folder's lock (held since before the bind), and said.
    let data_dir = args.data_dir.clone();
    let (experimental, warning) =
        tokio::task::spawn_blocking(move || Experimental::load(&data_dir)).await?;
    if let Some(warning) = warning {
        eprintln!("papote-server: {warning}; every experimental feature has its default");
    }
    stores.experimental = Arc::new(experimental);
    let data_dir = args.data_dir.clone();
    let (general, warning) =
        tokio::task::spawn_blocking(move || papote_server::general::General::load(&data_dir))
            .await?;
    if let Some(warning) = warning {
        eprintln!("papote-server: {warning}; the general settings are at their defaults");
    }
    stores.general = Arc::new(general);
    stores.dev_loop = args.dev_loop;
    // Attached files wait here until a turn places them in their working folder.
    stores.file_staging = Arc::new(papote_server::file_staging::DiskFileStaging::new(
        args.data_dir.join("staged-files"),
    ));
    let app = papote_server::app(
        stores,
        Arc::new(providers),
        Arc::new(SystemClock),
        Arc::new(UlidIds::default()),
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.to_owned(),
            max_tokens: 8192,
        },
        catalog,
        Some(sandbox),
    );
    // Set once, here: a second set cannot happen.
    let _ = activity_log.set(app.activity.clone());
    // Phone pairing: how this server listens, for `phone.*` (gated by the remote backend flag).
    app.phone
        .configure(papote_server::phone::PhoneSetup::for_front(
            &front,
            args.data_dir.clone(),
            args.network.shell_dir.clone(),
        ));

    // No workspace is made here: a first start has none, and the shell shows First Run until
    // the person (or papote.create_workspace) makes one.
    boot.step(BootStep::Workspace);
    // Activity resumes from the database (numbering, the topic's window) before any plugin
    // runs, and is written in batches from here on.
    boot.waiting("the Activity log");
    app.activity_writer
        .start()
        .await
        .context("loading the Activity log")?;
    // Saved command outputs are pruned by each workspace's retention now and every hour, as
    // the Activity log is.
    drop(spawn_output_retention(app.engine.clone())); // runs for the process's life
    // The host knows nothing added until told: what the store holds, for every workspace.
    boot.waiting("the plugins added to each workspace");
    app.plugins.load().await?;
    app.settings.load().await?;
    // A deletion the last stop left pending is completed before anything else reads it.
    boot.waiting("deletions left pending by the last stop");
    let purged = app.engine.finish_deletions().await?;
    if purged > 0 {
        boot.log(format_args!("{purged} deleted conversation(s) purged"));
    }
    sweep_claude_tmp(&args.data_dir, &sweep_store, boot).await?;
    // Images and files uploaded for a message never sent: their draft lived in the shell's
    // memory. Then the staged files no record names any more.
    let (dropped, swept) = app.engine.purge_unsent_attachments().await?;
    if dropped > 0 {
        boot.log(format_args!(
            "{dropped} unsent attachment(s) older than a day removed"
        ));
    }
    if swept > 0 {
        boot.log(format_args!(
            "{swept} staged file(s) no longer needed deleted"
        ));
    }
    boot.waiting("turns interrupted by the last stop");
    let interrupted = app.engine.recover().await?;
    if interrupted > 0 {
        let said = format!("{interrupted} turn(s) were interrupted by the last stop");
        boot.log(&said);
        eprintln!("papote-server: {said}");
    }

    // Listened to before serving, so a signal from the first connection on stops it gracefully.
    let trigger = Trigger::default();
    stop_on_signals(trigger.clone());
    let mut server = papote_server::serve_front(listener, app.clone(), Arc::new(front))?;
    boot.ready(port)?;
    // In the background: a slow or unreachable source never holds up the start.
    app.start_source_checks().await;
    // The automations' scheduler begins now that the server has started and the workspaces'
    // plugins are read: runs a closed Papote left open are failed, then what came due runs.
    drop(app.start_automations()); // runs for the process's life
    // Also in the background: programs missing or unfit are looked for again, and the recorded
    // ones' versions read again (wiki: Plugin sandbox › Grants and recorded paths).
    {
        let plugins = app.plugins.clone();
        drop(tokio::spawn(async move {
            let report = plugins.recheck_programs_at_start().await;
            for failure in &report.failures {
                eprintln!("papote-server: recheck of plugin programs failed: {failure}");
            }
        }));
    }
    eprintln!("papote-server: listening on {bound}");

    if args.exit_on_stdin_close {
        let trigger = trigger.clone();
        tokio::spawn(async move {
            let reason = match drain(&mut stdin).await {
                Ok(()) => StopReason::clean("stdin closed"),
                // The parent's end is broken: as gone as a closed one, but said as a failure.
                Err(e) => StopReason {
                    why: format!("reading stdin failed: {e}"),
                    code: 1,
                },
            };
            trigger.fire(reason);
        });
    }
    let reason = tokio::select! {
        reason = trigger.fired() => reason,
        // The accept loop never ends on its own; a panic in it does. The stop runs all the
        // same, so turns are marked interrupted and plugins stopped; the handle, finished and
        // read, gives way to a finished stand-in for the stop to abort and await.
        ended = &mut server => {
            server = tokio::spawn(async {});
            accept_ended(ended)
        }
    };
    let outcome = shutdown::stop(&app, server, &reason, shutdown::LIMIT).await;
    // Exits here: stdin's blocking read would hold a runtime's drop. Once no spawn is under way
    // (a background one, as rtk's check, would leave its child suspended outside every job).
    papote_process::exit(outcome.exit_code(&reason));
}

/// Why the server stops when its accept loop ended on its own: a failure (exit code 1).
fn accept_ended(ended: Result<(), tokio::task::JoinError>) -> StopReason {
    let why = match ended {
        Ok(()) => "the accept loop ended".to_owned(),
        Err(e) => format!("the accept loop failed: {e}"),
    };
    StopReason { why, code: 1 }
}

/// Fires `trigger` on the first stop signal; a second one, during the stop, exits at once.
/// Without the OS's handlers the server still stops on stdin or a kill, as before.
fn stop_on_signals(trigger: Trigger) {
    let mut signals = match Signals::listen() {
        Ok(signals) => signals,
        Err(e) => {
            eprintln!(
                "papote-server: signals cannot be listened to ({e}); no graceful stop on them"
            );
            return;
        }
    };
    tokio::spawn(async move {
        let first = signals.recv().await;
        trigger.fire(StopReason::clean(first));
        let second = signals.recv().await;
        eprintln!("papote-server: {second} during the stop: exiting at once");
        papote_process::exit(1);
    });
}

/// Reads `input` to its end: `Ok` at end of file, the error when a read fails. Lines are read
/// as bytes, so text that is not UTF-8 is read past rather than taken for a failure.
async fn drain(input: &mut (impl AsyncBufRead + Unpin)) -> std::io::Result<()> {
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line).await? > 0 {
        line.clear();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_accept_loop_that_ends_is_a_failed_stop() {
        let panicked = tokio::spawn(async { panic!("accept") }).await;
        let reason = accept_ended(panicked);
        assert_eq!(reason.code, 1);
        assert!(reason.why.contains("failed"), "{}", reason.why);
        assert_eq!(accept_ended(Ok(())).code, 1);
    }

    #[tokio::test]
    async fn draining_stdin_reads_past_bytes_that_are_not_utf8() {
        let mut input: &[u8] = b"one\n\xff\xfe\nlast";
        assert!(drain(&mut input).await.is_ok());
    }

    #[tokio::test]
    async fn a_failed_read_of_stdin_is_an_error_not_an_end() {
        struct Broken;
        impl tokio::io::AsyncRead for Broken {
            fn poll_read(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
                _: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::task::Poll::Ready(Err(std::io::Error::other("broken pipe")))
            }
        }
        assert!(drain(&mut BufReader::new(Broken)).await.is_err());
    }
}
