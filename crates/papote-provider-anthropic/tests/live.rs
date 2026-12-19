//! One call to the real API, for a manual check. Ignored by default; costs a fraction of a cent:
//!
//! ```text
//! ANTHROPIC_API_KEY=… cargo test -p papote-provider-anthropic --test integration live:: -- --ignored --nocapture
//! ```

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, Provider, ProviderEvent};
use papote_core::time::Timestamp;

#[tokio::test]
#[ignore = "calls the real Anthropic API; needs ANTHROPIC_API_KEY"]
async fn streams_a_short_answer() {
    let key = std::env::var("ANTHROPIC_API_KEY").ok();
    assert!(key.is_some(), "set ANTHROPIC_API_KEY");
    let model = std::env::var("PAPOTE_MODEL").unwrap_or_else(|_| "claude-sonnet-5-5".into());
    let provider = papote_provider_anthropic::provider(
        papote_provider_anthropic::KeySource::env_only(key),
        papote_provider_anthropic::DEFAULT_BASE_URL,
    )
    .unwrap();
    let listed = provider.refresh_models().await.unwrap();
    println!("{listed} models: {:?}", provider.models());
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
    let mut stream = provider.stream(&request).await.unwrap();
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
