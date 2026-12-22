//! OpenAI's Codex CLI (`codex`) as a Papote provider: the person chats on their own Codex
//! sign-in (a ChatGPT plan or an API key), with no key given to Papote.
//!
//! Like Claude Code, the CLI runs the whole loop, so it is an **outside agent**
//! ([`papote_core::outside::OutsideAgent`]): each segment of a turn is one `codex exec --json`
//! process started through `papote-process` ([`segment`]), the prompt on its stdin, its JSONL
//! events read into Papote's events ([`parse`], [`steps`]), and Papote's tools served to it
//! over a loopback MCP endpoint ([`mcp`]) so every call passes the engine's gates. The CLI
//! runs read-only, never asks, with its own tools off and the person's other MCP servers
//! replaced by Papote's ([`command`]): Papote's approval levels decide. [`detect`] says whether
//! a usable `codex` is installed and signed in.
//!
//! What the CLI lacks, and Papote therefore does not offer on it: messages taken while a
//! segment runs, its own compaction, and token counts per model call (the run's counts come
//! once, at its end). Images are not sent yet.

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

/// The provider id, as in `codex/<model>`.
pub const PROVIDER: &str = "codex";

/// Its display name.
pub const LABEL: &str = "Codex CLI";

/// The model of new conversations: the CLI's own choice (no `--model`).
pub const DEFAULT_MODEL: &str = "default";

/// The start of the session id Papote saves before a conversation's first segment. The CLI
/// names its threads itself and says the name in its `thread.started` line, which replaces
/// this one; a segment never resumes an id that starts so (its first segment ended before
/// the thread started).
pub const PENDING: &str = "pending-";

/// How the provider runs `codex`. The start and idle timeouts and the memory cap are the
/// workspace's settings, read at each segment ([`SegmentRequest::limits`]).
#[derive(Debug, Clone)]
pub struct Config {
    /// The `codex` found at launch; `None`: every turn fails, saying to install it.
    pub program: Option<PathBuf>,
    /// The app's data folder: each segment's instructions go under `codex/runs/` in it, and
    /// the scratch folder under `codex/home/`.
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

/// Where the segments' instructions files are.
pub(crate) fn runs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("codex").join("runs")
}

pub(crate) struct Shared {
    pub config: Config,
    /// The segments running now, by conversation.
    pub running: Arc<running::Running>,
    /// The conversations with a `codex` process, at most the workspace's limit.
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
                let said = format!("Papote's tool endpoint for Codex CLI could not start: {e}");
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

/// The Codex CLI provider.
pub struct CodexProvider {
    shared: Arc<Shared>,
}

impl CodexProvider {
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

/// The models offered, with OpenAI's list prices in US dollars per million tokens as of 2026
/// (not checked against the live price page; a ChatGPT plan is not billed per token, but
/// Papote's caps count as if it were). Most expensive first: it prices any model not listed
/// (the CLI's own default, a newer one), so a cap never undercounts.
const MODELS: &[(&str, &str, ModelPrice)] = &[
    ("gpt-5.3-codex", "GPT-5.3-Codex", price(1.75, 14.0, 0.175)),
    ("gpt-5.2-codex", "GPT-5.2-Codex", price(1.75, 14.0, 0.175)),
    ("gpt-5.2", "GPT-5.2", price(1.75, 14.0, 0.175)),
    (
        "gpt-5.1-codex-max",
        "GPT-5.1-Codex-Max",
        price(1.25, 10.0, 0.125),
    ),
    (
        "gpt-5.1-codex-mini",
        "GPT-5.1-Codex-Mini",
        price(0.25, 2.0, 0.025),
    ),
];

const fn price(input: f64, output: f64, cache_read: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read,
        // OpenAI bills no cache write apart.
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

/// The models offered: the CLI's default, then the full ids. Each takes an effort (the CLI's
/// `model_reasoning_effort`, [`command::effort_value`]); none takes images yet.
pub fn models() -> Vec<ModelOption> {
    std::iter::once((DEFAULT_MODEL, "Default"))
        .chain(MODELS.iter().map(|(id, label, _)| (*id, *label)))
        .map(|(id, label)| ModelOption::new(id, label).with_takes_effort(true))
        .collect()
}

#[async_trait]
impl Provider for CodexProvider {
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
            "Codex CLI runs whole turns, not single model calls",
        ))
    }
}

#[async_trait]
impl OutsideAgent for CodexProvider {
    /// A stand-in, replaced by the thread id the CLI's `thread.started` line gives
    /// ([`PENDING`]).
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
    /// own folder (`~/.codex`), which Papote leaves alone.
    async fn forget_conversation(&self, conv: &ConversationId) {
        let killed = self.shared.running.end_conversation(conv);
        if killed > 0 {
            eprintln!("papote-server: codex: {killed} segment(s) of purged {conv} ended");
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
        let p = CodexProvider::new(Config::new(None, PathBuf::from("data")));
        let models = p.models();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "default",
                "gpt-5.3-codex",
                "gpt-5.2-codex",
                "gpt-5.2",
                "gpt-5.1-codex-max",
                "gpt-5.1-codex-mini",
            ]
        );
        assert!(models.iter().all(|m| m.takes_effort && !m.takes_images));
        assert_eq!(p.kind(), ProviderKind::OutsideAgent);
        assert!(p.outside().is_some());
        assert_eq!((p.name(), p.label()), ("codex", "Codex CLI"));
        let tier = |t| suggested_model(&models, t);
        assert_eq!(tier(Tier::Fast).as_deref(), Some("gpt-5.1-codex-mini"));
        assert_eq!(tier(Tier::Balanced).as_deref(), Some("gpt-5.3-codex"));
        assert_eq!(tier(Tier::Best).as_deref(), Some("gpt-5.1-codex-max"));
        assert_eq!(p.price("default"), p.price("gpt-5.3-codex"));
        assert!(p.price("gpt-5.1-codex-mini").output < p.price("gpt-5.2").output);
    }

    #[test]
    fn a_new_session_is_a_stand_in_until_the_cli_names_it() {
        let p = CodexProvider::new(Config::new(None, PathBuf::from("data")));
        let a = p.new_session_id();
        assert!(a.starts_with(PENDING) && a.len() > PENDING.len());
        assert_ne!(a, p.new_session_id());
    }

    #[tokio::test]
    async fn a_sweep_removes_the_files_a_crash_left_and_spares_a_running_segments() {
        let data = tempfile::tempdir().unwrap();
        let runs = runs_dir(data.path());
        std::fs::create_dir_all(&runs).unwrap();
        for name in ["r_live.instructions.md", "r_dead.instructions.md"] {
            std::fs::write(runs.join(name), "x").unwrap();
        }
        let ids = papote_core::fakes::CountingIds::default();
        let running = Arc::new(running::Running::default());
        let _tree = running.add_run(ConversationId::generate(&ids), "r_live");
        sweep(&runs, |name| running.owns_file(name)).await;
        assert!(runs.join("r_live.instructions.md").exists());
        assert!(!runs.join("r_dead.instructions.md").exists());
    }

    #[tokio::test]
    async fn without_codex_a_turn_fails_saying_to_install_it() {
        let data = tempfile::tempdir().unwrap();
        let p = CodexProvider::new(Config::new(None, data.path().to_owned()));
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
            panic!("no codex, no segment");
        };
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        assert!(e.message.contains("npm install -g @openai/codex"));
    }
}
