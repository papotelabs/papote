//! One call to the real OpenAI API and one model list, for a manual check. Ignored by default;
//! costs a fraction of a cent:
//!
//! ```text
//! OPENAI_API_KEY=… cargo test -p papote-provider-openai-compat --test live -- --ignored --nocapture
//! ```

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, Provider, ProviderEvent};
use papote_core::time::Timestamp;
use papote_provider_openai_compat::openai;

#[tokio::test]
#[ignore = "calls the real OpenAI API; needs OPENAI_API_KEY"]
async fn lists_models_and_streams_a_short_answer() {
    let key = std::env::var(openai::KEY_VARIABLE).ok();
    assert!(key.is_some(), "set OPENAI_API_KEY");
    let model = std::env::var("PAPOTE_MODEL").unwrap_or_else(|_| openai::DEFAULT_MODEL.into());
    let provider = openai::provider(key, openai::DEFAULT_BASE_URL).unwrap();
    let offered = provider.refresh_models().await.unwrap();
    let ids: Vec<String> = provider.models().into_iter().map(|m| m.id).collect();
    println!("{offered} models: {ids:?}");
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
        }],
        tools: papote_core::tools::core_tools(),
        max_tokens: 1024,
        effort: Some(papote_core::choice::Effort::Low),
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
            ProviderEvent::Finished(r) => println!("finished: {r}"),
            _ => {}
        }
    }
    assert!(!text.is_empty());
}
