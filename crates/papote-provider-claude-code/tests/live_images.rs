//! Images through the real `claude` on the person's subscription, driven by Papote's engine:
//! a new session (`--session-id`), a resumed one (`--resume`), Stop during an image turn, and
//! an image `claude` cannot decode, and Claude Code's copy of an image kept in the
//! conversation's temporary folder, then purged with it; and an image a Papote tool returns,
//! sent as an MCP `image` item of the tool's result. Ignored by default (it costs real usage); run with
//! `cargo test -p papote-provider-claude-code --test integration live_images:: -- --ignored --test-threads 1`.

use papote_core::card::CardBody;
use papote_core::conversation::TurnStatus;
use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig, Ports};
use papote_core::fakes::{CountingIds, FakeClock, MemoryStore, RecordingSink};
use papote_core::ids::{ConversationId, RunId};
use papote_core::message::{Block, MessageStatus, Role};
use papote_core::plugin::fake::FakePlugins;
use papote_core::plugin::mcp::{ReturnedImage, ToolOutcome};
use papote_core::provider::{ModelPrice, PriceTable, ToolSpec};
use papote_core::providers::Providers;
use papote_core::store::Store;
use papote_provider_claude_code::detect::locate;
use papote_provider_claude_code::{ClaudeCodeProvider, Config, tmp};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A 64×64 PNG, all blue, written by a few lines of Node (a real image `claude` decodes).
const BLUE: [u8; 168] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x40, 0x08, 0x02, 0x00, 0x00, 0x00, 0x25, 0x0b, 0xe6,
    0x89, 0x00, 0x00, 0x00, 0x6f, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0xed, 0xcf, 0x01, 0x09, 0x00,
    0x00, 0x0c, 0x84, 0xc0, 0xef, 0x5f, 0x7a, 0x8b, 0x21, 0x82, 0x70, 0x01, 0x74, 0xdb, 0xc9, 0xf1,
    0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1,
    0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1,
    0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1,
    0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1,
    0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1, 0x05, 0x0d, 0xc8, 0xf1,
    0x05, 0x0d, 0xa8, 0x3d, 0xc7, 0xfc, 0xf0, 0xe2, 0x21, 0xbc, 0x9e, 0xaf, 0x00, 0x00, 0x00, 0x00,
    0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

struct Live {
    engine: Engine,
    store: Arc<MemoryStore>,
    plugins: Arc<FakePlugins>,
    conv: ConversationId,
    data: tempfile::TempDir,
}

fn live() -> Option<Live> {
    let Some(program) = locate(|k| std::env::var_os(k)) else {
        eprintln!("no claude here: nothing to check");
        return None;
    };
    let data = tempfile::tempdir().ok()?;
    let p = ModelPrice {
        input: 1.0,
        output: 5.0,
        cache_read: 0.1,
        cache_write: 1.25,
    };
    let prices = PriceTable {
        models: Vec::new(),
        fallback: p,
    };
    let provider = Arc::new(ClaudeCodeProvider::new(Config::new(
        Some(program),
        data.path().to_owned(),
        prices,
    )));
    let store = Arc::new(MemoryStore::default());
    let plugins = Arc::new(FakePlugins::default());
    let engine = Engine::new(
        Ports {
            store: store.clone(),
            providers: Providers::new(provider, "haiku").into(),
            plugins: plugins.clone(),
            clock: Arc::new(FakeClock::default()),
            ids: Arc::new(CountingIds::default()),
            sink: Arc::new(RecordingSink::default()),
        },
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
            max_tokens: 1024,
        },
    );
    Some(Live {
        engine,
        store,
        plugins,
        conv: ConversationId::parse(&format!("c_{:026}", 0)).ok()?,
        data,
    })
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

impl Live {
    async fn start(&mut self) -> Res<()> {
        self.conv = self
            .engine
            .create_conversation(None, &Default::default())
            .await?
            .id;
        Ok(())
    }

    async fn send_image(&self, image: &[u8], text: &str) -> Res<RunId> {
        let info = self
            .engine
            .add_attachment(&self.conv, image.to_vec())
            .await?;
        let sent = self.engine.send_with(&self.conv, text, &[info.id]).await?;
        Ok(sent
            .into_turn()
            .ok_or("the message was queued: a turn is running")?)
    }

    /// The text of the last answer; empty when there is none.
    async fn last_answer(&self) -> Res<String> {
        let messages = self.store.messages(&self.conv).await?;
        let last = messages.iter().rev().find(|m| m.role == Role::Assistant);
        Ok(last
            .into_iter()
            .flat_map(|m| &m.blocks)
            .filter_map(|b| match b {
                Block::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect())
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn an_image_is_read_on_a_new_session_and_on_a_resumed_one() {
    let Some(mut w) = live() else { return };
    w.start().await.unwrap();
    let run = w
        .send_image(&BLUE, "What colour is this image? One word.")
        .await
        .unwrap();
    w.engine.drive(&run).await.unwrap();
    let first = w.last_answer().await.unwrap();
    eprintln!("first answer: {first}");
    assert!(first.to_lowercase().contains("blue"), "{first}");
    let session = w
        .store
        .conversation(&w.conv)
        .await
        .unwrap()
        .unwrap()
        .outside_session
        .unwrap();

    let run = w
        .send_image(
            &BLUE,
            "Is this image the same colour as the one before? Answer yes or no, then the colour.",
        )
        .await
        .unwrap();
    w.engine.drive(&run).await.unwrap();
    let second = w.last_answer().await.unwrap();
    eprintln!("second answer: {second}");
    assert!(second.to_lowercase().contains("yes"), "{second}");
    let after = w.store.conversation(&w.conv).await.unwrap().unwrap();
    assert_eq!(
        after.outside_session.unwrap().session_id,
        session.session_id,
        "resumed, not replaced"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn stop_ends_an_image_turn_and_the_session_goes_on() {
    let Some(mut w) = live() else { return };
    w.start().await.unwrap();
    let run = w
        .send_image(
            &BLUE,
            "Write a 600-word story about the colour of this image.",
        )
        .await
        .unwrap();
    let stopper = async {
        let began = Instant::now();
        // Stop once the answer streams, so the process is surely running.
        while began.elapsed() < Duration::from_secs(90) {
            let messages = w.store.messages(&w.conv).await.unwrap();
            if messages
                .iter()
                .any(|m| m.role == Role::Assistant && m.status == MessageStatus::Streaming)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let at = Instant::now();
        w.engine.stop(&w.conv).await.unwrap();
        at
    };
    let (driven, stopped_at) = tokio::join!(w.engine.drive(&run), stopper);
    driven.unwrap();
    eprintln!("drive ended {:?} after Stop", stopped_at.elapsed());
    assert!(stopped_at.elapsed() < Duration::from_secs(5));
    let turn = w.store.turn(&run).await.unwrap().unwrap();
    assert_eq!(turn.status, TurnStatus::Stopped);

    // The killed process left a session that a text turn still resumes.
    let run = w
        .engine
        .send(&w.conv, "Say the single word ok.")
        .await
        .unwrap();
    w.engine.drive(&run).await.unwrap();
    let answer = w.last_answer().await.unwrap();
    eprintln!("after stop: {answer}");
    assert!(answer.to_lowercase().contains("ok"), "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn an_image_claude_cannot_decode_fails_the_turn() {
    let Some(mut w) = live() else { return };
    w.start().await.unwrap();
    // A PNG header Papote accepts, with no pixels behind it.
    let broken = papote_core::attachment::fixtures::png(64, 64);
    let run = w
        .send_image(&broken, "What colour is this image?")
        .await
        .unwrap();
    w.engine.drive(&run).await.unwrap();
    let cards = w.store.cards(&w.conv).await.unwrap();
    let failed = cards.iter().find_map(|c| match &c.body {
        CardBody::TurnFailed(data) => Some(data.message.clone()),
        _ => None,
    });
    eprintln!("turn-failed: {failed:?}");
    assert!(
        failed
            .as_deref()
            .is_some_and(|m| m.contains("could not read an image")),
        "{failed:?}"
    );
}

/// The files under `dir` named `name`, at any depth.
fn found(dir: &Path, name: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(found(&path, name));
        } else if entry.file_name() == name {
            out.push(path);
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn claude_codes_copy_of_an_image_lands_in_papotes_folder_and_goes_with_the_purge() {
    let Some(mut w) = live() else { return };
    w.start().await.unwrap();
    let run = w
        .send_image(&BLUE, "What colour is this image? One word.")
        .await
        .unwrap();
    w.engine.drive(&run).await.unwrap();
    let session = w
        .store
        .conversation(&w.conv)
        .await
        .unwrap()
        .unwrap()
        .outside_session
        .unwrap()
        .session_id;

    // <tmp>/claude/<hash>/<session>/images/1.png
    let folder = tmp::folder(w.data.path(), &w.conv);
    let copies = found(&folder, "1.png");
    eprintln!("copies: {copies:?}");
    assert_eq!(copies.len(), 1, "one copy, in {}", folder.display());
    let images = copies[0].parent().unwrap();
    assert!(images.ends_with("images"));
    assert!(images.parent().unwrap().ends_with(&session));
    assert!(copies[0].starts_with(folder.join("claude")));
    // None under the person's own temporary folder.
    let theirs = std::env::temp_dir().join("claude");
    let hashes = std::fs::read_dir(&theirs).into_iter().flatten().flatten();
    for hash in hashes {
        assert!(
            !hash.path().join(&session).exists(),
            "{}",
            hash.path().display()
        );
    }

    w.engine.delete(&w.conv).await.unwrap();
    assert!(folder.exists(), "Undo still finds it");
    assert_eq!(w.engine.finish_deletions().await.unwrap(), 1);
    assert!(!folder.exists(), "purged with the conversation");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn a_papote_tools_image_reaches_the_model() -> Res<()> {
    let Some(mut w) = live() else { return Ok(()) };
    // Plugin tools are offered only in a workspace.
    let slug = w.engine.create_workspace("Dev", None).await?.slug;
    w.conv = w
        .engine
        .create_conversation(Some(&slug), &Default::default())
        .await?
        .id;
    w.plugins.set_tools(vec![ToolSpec {
        name: "shots__take".into(),
        description: "Takes a picture of the colour swatch and returns it as an image.".into(),
        input_schema: serde_json::json!({ "type": "object" }),
    }]);
    w.plugins.push(Ok(ToolOutcome {
        content: "Here is the swatch.".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: vec![ReturnedImage {
            bytes: BLUE.to_vec(),
            path: None,
        }],
    }));
    let run = w
        .engine
        .send(
            &w.conv,
            "Call the shots take tool once. Its result holds a picture of a colour swatch; its              text does not name the colour. Reply with the colour's name in one word, or with              the word unseen if no picture reached you.",
        )
        .await?;
    w.engine.drive(&run).await?;
    let answer = w.last_answer().await?;
    eprintln!("answer: {answer}");
    let messages = w.store.messages(&w.conv).await?;
    assert!(
        messages.iter().any(|m| m.role == Role::Tool),
        "the tool ran through the engine"
    );
    assert!(answer.to_lowercase().contains("blue"), "{answer}");
    Ok(())
}
