//! The services the sidecar opens at start, each said on the boot screen and the log: the
//! providers, the plugin sources, the secret store, the wasm sandbox, and the sweep of Claude
//! Code's leftover folders. Called by `main`'s `run`, in its order.

use anyhow::Context;
use papote_core::ids::ConversationId;
use papote_core::process_owners::ProcessOwners;
use papote_core::secret_store::SecretStore;
use papote_core::store::Store;
use papote_plugin_host::{Sandbox, SourcesStore, runner_beside};
use papote_server::boot_out::BootOut;
use papote_server::config;
use papote_server::provider_admin::{self, AdminConfig, ProviderAdmin};
use papote_server::provider_detect::EnvDetector;
use papote_server::provider_factory::RealFactory;
use papote_server::sources_methods::PluginSources;
use papote_server::system::SystemClock;
use papote_store_sqlite::SqliteStore;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The first detection and the provider set made of it, said on the boot screen and the log:
/// `--provider` or `PAPOTE_PROVIDER` forces the default, else the saved default if available,
/// else an Anthropic key (saved in `secrets`, or `ANTHROPIC_API_KEY`), a usable `claude`, a signed-in
/// `gemini`, an OpenAI key, a Mistral key, a Mammouth key, the demo. `secrets` holds the plugins'
/// keys (Anthropic, OpenAI, Mistral, Mammouth), read when their variable is not set.
pub(crate) async fn providers(
    args: &config::Args,
    store: Arc<SqliteStore>,
    boot: &BootOut,
    owners: Arc<ProcessOwners>,
    secrets: Arc<dyn SecretStore>,
) -> anyhow::Result<ProviderAdmin> {
    let force = provider_admin::force_of(
        args.provider,
        args.provider_reason.clone(),
        std::env::var("PAPOTE_PROVIDER").ok().as_deref(),
    )?;
    let data_dir = std::path::absolute(&args.data_dir)
        .with_context(|| format!("resolving {}", args.data_dir.display()))?;
    let (admin, said) = ProviderAdmin::start(
        AdminConfig {
            force,
            debug_demo: cfg!(debug_assertions),
        },
        Arc::new(
            EnvDetector::new(args.claude_path.clone(), Some(secrets.clone()))
                .with_anthropic_base_url(args.anthropic_base_url.clone()),
        ),
        Arc::new(
            RealFactory::new(
                args.model.clone(),
                args.anthropic_base_url.clone(),
                data_dir,
            )
            .with_owners(owners)
            .with_secrets(secrets),
        ),
        store,
        Arc::new(SystemClock),
    )
    .await?;
    boot.log(&said);
    eprintln!("papote-server: {said}");
    Ok(admin)
}

/// The saved plugin sources, read once here so an unreadable `sources.json` is set aside and
/// said at start, and the Papote catalogue: the build's, or a debug build's `--catalogue-url`
/// and `--catalogue-root`. A root file named but unreadable fails the start: it was asked for.
pub(crate) async fn plugin_sources(
    args: &config::Args,
    app_data: &Path,
    boot: &BootOut,
) -> anyhow::Result<PluginSources> {
    let root = match &args.catalogue_root {
        Some(path) => Some(
            tokio::fs::read(path)
                .await
                .with_context(|| format!("reading --catalogue-root {}", path.display()))?,
        ),
        None => None,
    };
    let catalogue = papote_server::catalogue::catalogue(args.catalogue_url.clone(), root);
    let store = Arc::new(SourcesStore::new(app_data));
    let loading = store.clone();
    let read = tokio::task::spawn_blocking(move || loading.load()).await?;
    for w in &read.warnings {
        eprintln!("papote-server: plugin sources: {w}");
        boot.log(format_args!("plugin sources: {w}"));
    }
    let said = match catalogue.not_configured() {
        Some(why) => format!("Papote catalogue: not configured ({why})"),
        None => "Papote catalogue: configured".to_owned(),
    };
    boot.log(&said);
    eprintln!("papote-server: {said}");
    papote_server::builtin_source::register_at_start(&store, boot).await;
    Ok(PluginSources::new(store, catalogue))
}

/// Opens the secret store, `<data>/secrets.json`, its key in the OS vault or wrapped by a master
/// password (wiki: Secrets), and says its state on the boot screen and the log: never a key, a
/// password or a value.
pub(crate) async fn secret_store(
    data_dir: &Path,
    boot: &BootOut,
) -> anyhow::Result<Arc<dyn SecretStore>> {
    use papote_core::secret_store::KeyMode;
    use papote_secret_store::{FILE_NAME, FileSecretStore, envelope::KdfParams, vault::OsVault};
    let path = std::path::absolute(data_dir.join(FILE_NAME))
        .with_context(|| format!("resolving {}", data_dir.display()))?;
    let store = FileSecretStore::open(path, Arc::new(OsVault), KdfParams::default()).await;
    let status = store.status().await;
    let mode = match status.mode {
        KeyMode::Vault => "its key in the OS vault",
        KeyMode::Password => "its key under a master password",
    };
    let said = match (status.created, status.locked, status.problem) {
        (_, _, Some(problem)) => format!("secret store: cannot open ({problem:?})"),
        (false, true, None) => {
            "secret store: none yet, no OS vault: a master password is needed".into()
        }
        (false, false, None) => "secret store: none yet".into(),
        (true, true, None) => format!("secret store: locked, {mode}"),
        (true, false, None) => format!("secret store: open, {mode}"),
    };
    boot.log(&said);
    eprintln!("papote-server: {said}");
    Ok(Arc::new(store))
}

/// How wasm plugins are started: `papote-plugin-runner` beside this executable (a missing one
/// fails each wasm plugin's start with its path, not the server), the data folder made absolute
/// (the runner's folders must be), the person's home when the environment names one, and the
/// core proxy for the programs wasm plugins run.
pub(crate) fn sandbox(
    data_dir: &Path,
    proxy: papote_proxy::ProxyHandle,
) -> anyhow::Result<Sandbox> {
    let exe = std::env::current_exe().context("finding papote-server's executable")?;
    let runner = runner_beside(&exe).context("papote-server's executable has no folder")?;
    if !runner.is_file() {
        eprintln!(
            "papote-server: {} is missing: wasm plugins will not start",
            runner.display()
        );
    }
    let app_data = std::path::absolute(data_dir)
        .with_context(|| format!("resolving {}", data_dir.display()))?;
    let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = std::env::var_os(home_var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    Ok(Sandbox {
        runner,
        app_data,
        home,
        proxy: Some(proxy),
        // Bound to the secret store and the provider admin by `papote_server::app`.
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    })
}

/// Removes Claude Code's temporary folders of conversations that no longer exist: purged
/// while Claude Code was not configured, or whose removal failed (a file still held). Call
/// after the pending deletions are finished and before any turn runs. What it cannot remove is
/// logged and tried again at the next start.
pub(crate) async fn sweep_claude_tmp(
    data_dir: &Path,
    store: &SqliteStore,
    boot: &BootOut,
) -> anyhow::Result<()> {
    let mut live: HashSet<ConversationId> = store
        .all_conversations()
        .await?
        .into_iter()
        .map(|c| c.id)
        .collect();
    live.extend(
        store
            .deleted_conversations()
            .await?
            .into_iter()
            .map(|d| d.conversation.id),
    );
    let swept = papote_provider_claude_code::tmp::sweep(data_dir, &live).await;
    if swept.removed > 0 {
        boot.log(format_args!(
            "{} Claude Code temporary folder(s) of deleted conversations removed",
            swept.removed
        ));
    }
    for (dir, e) in swept.failed {
        eprintln!(
            "papote-server: {} was not removed ({e}); the next start tries again",
            dir.display()
        );
    }
    Ok(())
}
