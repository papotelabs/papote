//! One call to a real OpenAI-compatible service, for a manual check. Ignored by default, and
//! it returns early without a key; costs a fraction of a cent:
//!
//! ```text
//! COMPAT_BASE_URL=https://api.example.com/v1 COMPAT_API_KEY=… COMPAT_MODEL=… \
//!   cargo test -p papote-provider-openai-compat --test live -- --ignored --nocapture
//! ```

// A live check panics on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, PriceTable, Provider, ProviderEvent};
use papote_core::time::Timestamp;
use papote_provider_openai_compat::{CompatConfig, CompatNetwork, provider};

#[tokio::test]
#[ignore = "calls a real service; needs COMPAT_BASE_URL, COMPAT_API_KEY and COMPAT_MODEL"]
async fn lists_models_and_streams_a_short_answer() {
    let (Ok(base_url), Ok(key), Ok(model)) = (
        std::env::var("COMPAT_BASE_URL"),
        std::env::var("COMPAT_API_KEY"),
        std::env::var("COMPAT_MODEL"),
    ) else {
        eprintln!("skipped: set COMPAT_BASE_URL, COMPAT_API_KEY and COMPAT_MODEL");
        return;
    };
    let network = CompatNetwork::new(CompatConfig::new(base_url, Some(key))).unwrap();
    let models = network.list_models().await.unwrap();
    println!("{} models", models.len());
    let price = papote_core::provider::ModelPrice {
        input: 0.0,
        output: 0.0,
        cache_read: 0.0,
        cache_write: 0.0,
    };
    let prices = PriceTable {
        models: Vec::new(),
        fallback: price,
    };
    let p = provider("compat", "Compat", prices, Vec::new(), network);
    let request = ModelRequest {
        model,
        system: "Answer in five words or fewer.".into(),
        messages: vec![Message {
            id: MessageId::parse(&format!("m_{:026}", 1)).unwrap(),
            conversation_id: ConversationId::parse(&format!("c_{:026}", 1)).unwrap(),
            turn_id: RunId::parse(&format!("r_{:026}", 1)).unwrap(),
            role: Role::User,
            status: MessageStatus::Complete,
            created_at: Timestamp(0),
            blocks: vec![Block::Text {
                text: "Say hello.".into(),
            }],
            prompt_sources: None,
        }],
        tools: papote_core::tools::core_tools(),
        max_tokens: 256,
        effort: None,
        attachments: Default::default(),
    };
    let mut stream = p.stream(&request).await.unwrap();
    let mut text = String::new();
    while let Some(event) = stream.next_event().await {
        match event.unwrap() {
            ProviderEvent::TextDelta(t) => {
                print!("{t}");
                text.push_str(&t);
            }
            ProviderEvent::Usage(u) => println!("\n{u:?}"),
            _ => {}
        }
    }
    assert!(!text.is_empty());
}
