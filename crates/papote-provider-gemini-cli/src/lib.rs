//! Google's Gemini CLI (`gemini`) as a Papote provider: the person chats on their own Gemini
//! sign-in (a Google account, `GEMINI_API_KEY` or Vertex AI).
//!
//! Like Claude Code, the CLI runs the whole loop, so it is an **outside agent**
//! ([`papote_core::outside::OutsideAgent`]): each segment of a turn is one `gemini` process
//! started through `papote-process` ([`segment`]), the prompt on its stdin, its
//! `--output-format stream-json` read into Papote's events ([`parse`], [`steps`]), and
//! Papote's tools served to it over a loopback MCP endpoint ([`mcp`]) so every call passes the
//! engine's gates. Every built-in tool of the CLI is off and it runs in its `default` approval
//! mode, Papote's server trusted: the CLI neither asks nor runs anything on its own
//! ([`command`]). [`detect`] says whether a usable `gemini` is installed.
//!
//! What the CLI lacks, and Papote therefore does not offer on it: images with the prompt, an
//! effort, messages taken while a segment runs, its own compaction, and token counts per model
//! call (the run's counts come once, at its end).

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod command;
pub mod detect;
mod mcp;
mod output;
pub mod parse;
mod running;
mod segment;
mod slots;
mod steps;

use async_trait::async_trait;
use papote_core::choice::{ModelOption, ProviderKind};
use papote_core::ids::ConversationId;
use papote_core::outside::{OutsideAgent, SegmentRequest, SegmentStream};
use papote_core::process_owners::ProcessOwners;
use papote_core::provider::{
    EventStream, ModelPrice, ModelRequest, PriceTable, Provider, ProviderError, ProviderErrorKind,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::OnceCell;

/// The provider id, as in `gemini-cli/<model>`.
pub const PROVIDER: &str = "gemini-cli";

/// Its display name.
pub const LABEL: &str = "Gemini CLI";

/// The model of new conversations: the CLI's own choice (no `--model`).
pub const DEFAULT_MODEL: &str = "default";

/// The start of the session id Papote saves before a conversation's first segment. The CLI
/// names its sessions itself and says the name in its `init` line, which replaces this one; a
/// segment never resumes an id that starts so (its first segment ended before `init`).
pub const PENDING: &str = "pending-";

/// How the provider runs `gemini`. The start and idle timeouts are the workspace's settings,
/// read at each segment ([`papote_core::outside::SegmentRequest::limits`]).
#[derive(Debug, Clone)]
pub struct Config {
    /// The `gemini` found at launch; `None`: every turn fails, saying to install it.
    pub program: Option<PathBuf>,
    /// The app's data folder: each segment's settings and instructions go under
    /// `gemini-cli/runs/` in it, and the scratch folder under `gemini-cli/home/`.
    pub data_dir: PathBuf,
    /// Where each segment's process is registered as its conversation's, for the Monitor
    /// plugin; a detached one by default.
    pub owners: Arc<ProcessOwners>,
}

impl Config {
    /// A configuration for `program`, its processes registered nowhere anyone reads.
    pub fn new(program: Option<PathBuf>, data_dir: PathBuf) -> Self {
        Self {
            program,
            data_dir,
            owners: ProcessOwners::detached(),
        }
    }

    /// The same, its processes registered in `owners` (the server's).
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>) -> Self {
        self.owners = owners;
        self
    }
}

/// Where the segments' settings and instructions files are.
pub(crate) fn runs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("gemini-cli").join("runs")
}

pub(crate) struct Shared {
    pub config: Config,
    /// The segments running now, by conversation.
    pub running: Arc<running::Running>,
    /// The conversations with a `gemini` process, at most the workspace's limit.
    pub slots: Arc<slots::Slots>,
    endpoint: OnceCell<Arc<mcp::Endpoint>>,
    swept: OnceCell<()>,
}

impl Shared {
    /// The MCP endpoint, started on the first segment.
    pub async fn endpoint(&self) -> Result<Arc<mcp::Endpoint>, ProviderError> {
        self.endpoint
            .get_or_try_init(<mcp::Endpoint as mcp::Start>::start)
            .await
            .cloned()
            .map_err(|e| {
                let said = format!("Papote's tool endpoint for Gemini CLI could not start: {e}");
                ProviderError::new(ProviderErrorKind::Unavailable, said)
            })
    }

    /// Removes the segment files a crash left, once, before the first segment writes its own;
    /// the files of a segment running now are left alone.
    pub async fn sweep_once(&self) {
        let runs = runs_dir(&self.config.data_dir);
        self.swept
            .get_or_init(|| async {
                sweep(&runs, |name| self.running.owns_file(name)).await;
            })
            .await;
    }
}

/// Removes the files in `runs` that no segment running now owns (`live` says so of a file's
/// name); a folder never made is nothing to sweep.
async fn sweep(runs: &Path, live: impl Fn(&str) -> bool) {
    let Ok(mut entries) = tokio::fs::read_dir(runs).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let owned = entry.file_name().to_str().is_some_and(&live);
        if !owned && entry.file_type().await.is_ok_and(|t| t.is_file()) {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
    }
}

/// The Gemini CLI provider.
pub struct GeminiCliProvider {
    shared: Arc<Shared>,
}

impl GeminiCliProvider {
    /// A provider running `config.program`.
    pub fn new(config: Config) -> Self {
        let running = Arc::new(running::Running::new(config.owners.clone()));
        Self {
            shared: Arc::new(Shared {
                config,
                running,
                slots: Arc::default(),
                endpoint: OnceCell::new(),
                swept: OnceCell::new(),
            }),
        }
    }
}

/// The models offered, with their prices in US dollars per million tokens: Google's list
/// prices as of 2026 (not checked against the live price page). A Pro model is priced at its
/// rate for prompts over 200k tokens, so a cap never undercounts. Most expensive first: it
/// prices any model not listed (the CLI's own default, a newer one).
const MODELS: &[(&str, &str, ModelPrice)] = &[
    (
        "gemini-3-pro-preview",
        "Gemini 3 Pro (preview)",
        price(4.0, 18.0, 0.40),
    ),
    ("gemini-2.5-pro", "Gemini 2.5 Pro", price(2.5, 15.0, 0.25)),
    (
        "gemini-3-flash-preview",
        "Gemini 3 Flash (preview)",
        price(0.5, 3.0, 0.05),
    ),
    (
        "gemini-2.5-flash",
        "Gemini 2.5 Flash",
        price(0.3, 2.5, 0.03),
    ),
    (
        "gemini-2.5-flash-lite",
        "Gemini 2.5 Flash-Lite",
        price(0.1, 0.4, 0.01),
    ),
];

const fn price(input: f64, output: f64, cache_read: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read,
        // The CLI writes no cache of its own that is billed apart.
        cache_write: input,
    }
}

/// Prices of the models offered; any other (the default's, which the CLI chooses) at the
/// dearest.
pub fn prices() -> PriceTable {
    PriceTable {
        models: MODELS
            .iter()
            .map(|(id, _, p)| ((*id).to_owned(), *p))
            .collect(),
        fallback: MODELS[0].2,
    }
}

/// The models offered: the CLI's default, then the full ids. None takes an effort (the CLI
/// has no such flag) nor images (its prompt is the text of stdin).
pub fn models() -> Vec<ModelOption> {
    std::iter::once((DEFAULT_MODEL, "Default"))
        .chain(MODELS.iter().map(|(id, label, _)| (*id, *label)))
        // The CLI takes no effort (so names none) and no image.
        .map(|(id, label)| ModelOption::new(id, label))
        .collect()
}

#[async_trait]
impl Provider for GeminiCliProvider {
    fn name(&self) -> &str {
        PROVIDER
    }

    fn label(&self) -> &str {
        LABEL
    }

    fn price(&self, model: &str) -> ModelPrice {
        prices().price(model)
    }

    fn models(&self) -> Vec<ModelOption> {
        models()
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::OutsideAgent
    }

    fn outside(&self) -> Option<&dyn OutsideAgent> {
        Some(self)
    }

    async fn stream(&self, _: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        Err(ProviderError::new(
            ProviderErrorKind::Other,
            "Gemini CLI runs whole turns, not single model calls",
        ))
    }
}

#[async_trait]
impl OutsideAgent for GeminiCliProvider {
    /// A stand-in, replaced by the id the CLI's `init` line gives ([`PENDING`]).
    fn new_session_id(&self) -> String {
        format!("{PENDING}{}", random_hex(8).unwrap_or_default())
    }

    async fn start(
        &self,
        request: SegmentRequest,
    ) -> Result<Box<dyn SegmentStream>, ProviderError> {
        Ok(Box::new(segment::start(&self.shared, request).await?))
    }

    /// Kills any segment of the conversation still running. The CLI keeps its sessions in its
    /// own folder (`~/.gemini`), which Papote leaves alone.
    async fn forget_conversation(&self, conv: &ConversationId) {
        let killed = self.shared.running.end_conversation(conv);
        if killed > 0 {
            eprintln!("papote-server: gemini-cli: {killed} segment(s) of purged {conv} ended");
        }
    }
}

/// `n` random bytes from the OS, as hex; `None` when the OS has none to give.
pub(crate) fn random_hex(n: usize) -> Option<String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).ok()?;
    Some(buf.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::agent_file::Tier;
    use papote_core::tiers::suggested_model;

    #[test]
    fn it_offers_the_default_and_full_ids_as_an_outside_agent_with_real_tiers() {
        let p = GeminiCliProvider::new(Config::new(None, PathBuf::from("data")));
        let models = p.models();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "default",
                "gemini-3-pro-preview",
                "gemini-2.5-pro",
                "gemini-3-flash-preview",
                "gemini-2.5-flash",
                "gemini-2.5-flash-lite",
            ]
        );
        assert!(models.iter().all(|m| !m.takes_effort && !m.takes_images));
        assert_eq!(p.kind(), ProviderKind::OutsideAgent);
        assert!(p.outside().is_some());
        assert_eq!((p.name(), p.label()), ("gemini-cli", "Gemini CLI"));
        let tier = |t| suggested_model(&models, t);
        assert_eq!(tier(Tier::Fast).as_deref(), Some("gemini-2.5-flash-lite"));
        assert_eq!(
            tier(Tier::Balanced).as_deref(),
            Some("gemini-3-flash-preview")
        );
        assert_eq!(tier(Tier::Best).as_deref(), Some("gemini-3-pro-preview"));
        assert_eq!(p.price("default"), p.price("gemini-3-pro-preview"));
        assert!(p.price("gemini-2.5-flash").output < p.price("gemini-2.5-pro").output);
    }

    #[test]
    fn a_new_session_is_a_stand_in_until_the_cli_names_it() {
        let p = GeminiCliProvider::new(Config::new(None, PathBuf::from("data")));
        let a = p.new_session_id();
        assert!(a.starts_with(PENDING) && a.len() > PENDING.len());
        assert_ne!(a, p.new_session_id());
    }

    #[tokio::test]
    async fn a_sweep_removes_the_files_a_crash_left_and_spares_a_running_segments() {
        let data = tempfile::tempdir().unwrap();
        let runs = runs_dir(data.path());
        std::fs::create_dir_all(&runs).unwrap();
        for name in [
            "r_live.settings.json",
            "r_live.system.md",
            "r_dead.system.md",
        ] {
            std::fs::write(runs.join(name), "x").unwrap();
        }
        let ids = papote_core::fakes::CountingIds::default();
        let running = Arc::new(running::Running::default());
        let _tree = running.add_run(ConversationId::generate(&ids), "r_live");
        sweep(&runs, |name| running.owns_file(name)).await;
        assert!(runs.join("r_live.settings.json").exists());
        assert!(runs.join("r_live.system.md").exists());
        assert!(!runs.join("r_dead.system.md").exists());
    }

    #[tokio::test]
    async fn without_gemini_a_turn_fails_saying_to_install_it() {
        let data = tempfile::tempdir().unwrap();
        let p = GeminiCliProvider::new(Config::new(None, data.path().to_owned()));
        let ids = papote_core::fakes::CountingIds::default();
        let request = SegmentRequest {
            run: papote_core::ids::RunId::generate(&ids),
            conversation: ConversationId::generate(&ids),
            model: DEFAULT_MODEL.into(),
            effort: None,
            system: String::new(),
            prompt: "hi".into(),
            images: Vec::new(),
            session: papote_core::outside::SessionStart::New(p.new_session_id()),
            working_folder: None,
            tools: Vec::new(),
            budget_micros: None,
            limits: Default::default(),
        };
        let Err(e) = p.start(request).await else {
            panic!("no gemini, no segment");
        };
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        assert!(e.message.contains("npm install -g @google/gemini-cli"));
    }
}
