//! Claude Code as a Papote provider (wiki: Claude Code provider): the person chats on their
//! Claude subscription, with no API key.
//!
//! Claude Code runs the whole loop, so it is an **outside agent**
//! ([`papote_core::outside::OutsideAgent`]): each segment of a turn is one `claude -p` process
//! started through `papote-process` ([`segment`]), the prompt on its stdin (a stream-json line
//! when the message has images: [`input`]), its stream-json read into Papote's events
//! ([`parse`]), and Papote's tools served to it over a loopback MCP endpoint ([`mcp`]) so every
//! call passes the engine's gates. Every Claude Code built-in tool is off, but its tool search
//! when the segment has tools: a resumed session keeps the start of its request, and so its
//! prompt cache, by loading the tools added since through it ([`kept`]). [`detect`] says
//! whether a usable `claude` is installed. Each conversation gets its own temporary folder
//! for Claude Code ([`tmp`]), removed when the conversation is purged, with any segment of it
//! still running ([`running`]). The files a segment writes are swept once, before the first
//! segment ([`files`]), in case a crash left some.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod cache_price;
mod command;
mod compact;
mod compact_run;
pub mod detect;
mod feed;
mod files;
mod input;
mod kept;
mod kept_note;
mod mcp;
mod mcp_beat;
mod mcp_late;
mod mcp_list;
mod memory;
mod output;
mod own_cost;
mod parse;
mod running;
mod segment;
mod slots;
pub mod tmp;
pub mod usage;

use async_trait::async_trait;
use papote_core::choice::{Effort, ModelOption, ProviderKind};
use papote_core::ids::ConversationId;
use papote_core::outside::{
    CompactRequest, NativeCompaction, OutsideAgent, SegmentRequest, SegmentStream,
};
use papote_core::process_owners::ProcessOwners;
use papote_core::provider::{
    EventStream, ModelPrice, ModelRequest, PriceTable, Provider, ProviderError, ProviderErrorKind,
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::OnceCell;

/// The provider id, as in `claude-code/<model>`.
pub const PROVIDER: &str = "claude-code";

/// Its display name.
pub const LABEL: &str = "Claude Code";

/// The model of new conversations: the plan's default (no `--model`).
pub const DEFAULT_MODEL: &str = "default";

/// The effort a segment runs at when its conversation sets none. Claude Code's own default
/// depends on the plan and the model and is reported nowhere (not in `--help`, the stream's
/// `init` line nor the debug log, 2.1.319), so Papote always passes `--effort` for a model it lists:
/// this one when none is set (a model not listed takes no effort and gets no flag). Every model's [`ModelOption::default_effort`] is this, so the shell shows what
/// is sent.
pub const DEFAULT_EFFORT: Effort = Effort::High;

/// The prefix Claude Code gives the tools of Papote's MCP server (`mcp__papote__files__read`).
pub(crate) const TOOL_PREFIX: &str = "mcp__papote__";

/// The one Claude Code built-in tool a segment with tools leaves on (`--tools ToolSearch`):
/// the model loads with it the definitions of the tools listed as deferred ([`mcp_list`]).
/// `claude` runs it itself, on names Papote listed: no call of it reaches Papote.
pub(crate) const TOOL_SEARCH: &str = "ToolSearch";

/// How the provider runs `claude`. The four limits (`claudeStartSeconds`, `claudeIdleMinutes`,
/// `claudeMaxProcesses` and `claudeMaxMemoryMb`) are workspace settings, read at each segment
/// ([`papote_core::outside::SegmentRequest::limits`]).
#[derive(Debug, Clone)]
pub struct Config {
    /// The `claude` found at launch; `None`: every turn fails, saying to install it.
    pub program: Option<PathBuf>,
    /// The app's data folder: the MCP configs, the scratch folder and each conversation's
    /// temporary folder go under `claude-code/` in it.
    pub data_dir: PathBuf,
    /// Prices by the model that ran (`claude-opus-5-5`): what each step is estimated at
    /// until the result gives Claude Code's own cost ([`own_cost`]). A model not listed gets
    /// the fallback, the dearest, so a cap never undercounts.
    pub prices: PriceTable,
    /// Where each segment's and each compaction's `claude` is registered as its
    /// conversation's, for the Monitor plugin; a detached one by default.
    pub owners: Arc<ProcessOwners>,
}

impl Config {
    /// A configuration for `program`, its processes registered nowhere anyone reads.
    pub fn new(program: Option<PathBuf>, data_dir: PathBuf, prices: PriceTable) -> Self {
        Self {
            program,
            data_dir,
            prices,
            owners: ProcessOwners::detached(),
        }
    }

    /// The same, its processes registered in `owners` (the server's).
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>) -> Self {
        self.owners = owners;
        self
    }
}

pub(crate) struct Shared {
    pub config: Config,
    pub slots: Arc<slots::Slots>,
    /// The segments running now, by conversation.
    pub running: Arc<running::Running>,
    endpoint: OnceCell<Arc<mcp::Endpoint>>,
    /// Set once the segment files a crash left were swept.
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
                let said = format!("Papote's tool endpoint for Claude Code could not start: {e}");
                ProviderError::new(ProviderErrorKind::Unavailable, said)
            })
    }

    /// Sweeps the segment files a crash left ([`files::sweep`]), once, before the first segment
    /// writes its own: segments starting together wait for it.
    pub async fn sweep_once(&self) {
        self.swept
            .get_or_init(|| async {
                let live = |name: &str| self.running.owns_file(name);
                let swept = files::sweep(&files::mcp_dir(&self.config.data_dir), live).await;
                if swept.removed > 0 {
                    eprintln!(
                        "papote-server: claude-code: {} file(s) of segments that never ended removed",
                        swept.removed
                    );
                }
                for (path, e) in swept.failed {
                    eprintln!(
                        "papote-server: claude-code: {} was not removed ({e})",
                        path.display()
                    );
                }
            })
            .await;
    }
}

/// The Claude Code provider.
pub struct ClaudeCodeProvider {
    shared: Arc<Shared>,
}

impl ClaudeCodeProvider {
    /// A provider running `config.program`.
    pub fn new(config: Config) -> Self {
        let running = Arc::new(running::Running::new(config.owners.clone()));
        Self {
            shared: Arc::new(Shared {
                config,
                slots: Arc::default(),
                running,
                endpoint: OnceCell::new(),
                swept: OnceCell::new(),
            }),
        }
    }
}

/// The models offered: the plan's default, the aliases `claude` resolves to the latest of each
/// (`fable`, `opus`, `sonnet` and `haiku`; `claude --help` names the first three), then the full names of the current
/// models, which stay put when an alias moves on. Each takes an effort (`--effort`; `haiku`
/// was checked to accept it on 2.1.319), [`DEFAULT_EFFORT`] when none is set.
pub fn models() -> Vec<ModelOption> {
    [
        (DEFAULT_MODEL, "Default"),
        ("fable", "Fable"),
        ("opus", "Opus"),
        ("sonnet", "Sonnet"),
        ("haiku", "Haiku"),
        ("claude-fable-5-2", "Fable 5.2"),
        ("claude-opus-5-5", "Opus 5.5"),
        ("claude-sonnet-5-5", "Sonnet 5.5"),
    ]
    .into_iter()
    .map(|(id, label)| {
        ModelOption::new(id, label)
            .with_takes_effort(true)
            // The CLI takes a base64 image in a `stream-json` user line (tried 2026-11-19).
            .with_takes_images(true)
            .with_default_effort(Some(DEFAULT_EFFORT))
    })
    .collect()
}

#[async_trait]
impl Provider for ClaudeCodeProvider {
    fn name(&self) -> &str {
        PROVIDER
    }

    fn label(&self) -> &str {
        LABEL
    }

    fn price(&self, model: &str) -> ModelPrice {
        // Claude Code writes 1-hour cache entries, 2 × the input price.
        cache_price::one_hour_price(self.shared.config.prices.price(model))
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
            "Claude Code runs whole turns, not single model calls",
        ))
    }
}

#[async_trait]
impl OutsideAgent for ClaudeCodeProvider {
    fn new_session_id(&self) -> String {
        uuid_v4()
    }

    /// `--no-session-persistence` ([`command::segment_spec`]).
    fn keeps_no_session(&self) -> bool {
        true
    }

    async fn start(
        &self,
        request: SegmentRequest,
    ) -> Result<Box<dyn SegmentStream>, ProviderError> {
        Ok(Box::new(segment::start(&self.shared, request).await?))
    }

    /// Claude Code's own `/compact` on the session ([`compact`]).
    async fn compact_session(
        &self,
        request: CompactRequest,
    ) -> Result<Option<NativeCompaction>, ProviderError> {
        compact::compact(&self.shared, request).await
    }

    /// Kills any segment of the conversation still running, then removes its temporary folder
    /// (Claude Code's copies of its images). A failure is logged; the server's sweep at the
    /// next start tries again ([`tmp::sweep`]).
    async fn forget_conversation(&self, conv: &ConversationId) {
        let killed = self.shared.running.end_conversation(conv);
        if killed > 0 {
            eprintln!("papote-server: claude-code: {killed} segment(s) of purged {conv} ended");
        }
        if let Err(e) = tmp::remove(&self.shared.config.data_dir, conv).await {
            eprintln!(
                "papote-server: claude-code: {conv}'s temporary folder was not removed ({e}); \
                 the next start tries again"
            );
        }
    }
}

/// `n` random bytes from the OS, as hex; `None` when the OS has none to give.
pub(crate) fn random_hex(n: usize) -> Option<String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).ok()?;
    Some(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// A random UUID (version 4), the form `--session-id` requires. It names a session, it
/// guards nothing: without the OS's randomness the clock's nanoseconds fill it.
fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        b = nanos.to_le_bytes();
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_are_version_4_uuids_and_differ() {
        let a = uuid_v4();
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
        assert!(matches!(&a[19..20], "8" | "9" | "a" | "b"));
        assert_ne!(a, uuid_v4());
        assert_eq!(random_hex(32).map(|h| h.len()), Some(64));
    }

    fn prices() -> PriceTable {
        PriceTable {
            models: Vec::new(),
            fallback: ModelPrice {
                input: 1.0,
                output: 1.0,
                cache_read: 1.0,
                cache_write: 1.0,
            },
        }
    }

    #[tokio::test]
    async fn forgetting_a_conversation_ends_its_running_segment_and_its_folder() {
        let data = tempfile::tempdir().unwrap();
        let owners = ProcessOwners::new(Arc::new(papote_core::fakes::FakeClock::default()));
        let config = Config::new(None, data.path().to_owned(), prices());
        let p = ClaudeCodeProvider::new(config.with_owners(owners.clone()));
        let conv = ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
        let folder = tmp::folder(data.path(), &conv);
        std::fs::create_dir_all(&folder).unwrap();
        let spec = if cfg!(windows) {
            papote_process::Spec::new("cmd").args(["/D", "/C", "ping -n 60 127.0.0.1 > NUL"])
        } else {
            papote_process::Spec::new("sh").args(["-c", "sleep 60"])
        };
        let tree = p.shared.running.add(conv.clone());
        let child = papote_process::spawn(&spec).unwrap();
        let pid = child.id();
        tree.hold(child);
        let rows = owners.snapshot();
        assert_eq!(rows.iter().map(|r| Some(r.pid)).collect::<Vec<_>>(), [pid]);
        assert_eq!(rows[0].owner.conversation(), Some(&conv));

        p.forget_conversation(&conv).await;
        assert!(!tree.holds(), "the segment's claude was killed");
        assert!(owners.snapshot().is_empty(), "its row went with it");
        assert!(!folder.exists());
        drop(tree);
        assert_eq!(p.shared.running.count(), 0);
    }

    #[test]
    fn it_offers_the_default_four_aliases_and_three_full_names_as_an_outside_agent() {
        let p = ClaudeCodeProvider::new(Config::new(None, PathBuf::from("data"), prices()));
        let ids: Vec<String> = p.models().into_iter().map(|m| m.id).collect();
        assert_eq!(
            ids,
            [
                "default",
                "fable",
                "opus",
                "sonnet",
                "haiku",
                "claude-fable-5-2",
                "claude-opus-5-5",
                "claude-sonnet-5-5",
            ]
        );
        assert_eq!(p.kind(), ProviderKind::OutsideAgent);
        assert!(p.outside().is_some());
        assert_eq!(p.label(), "Claude Code");
    }
}
