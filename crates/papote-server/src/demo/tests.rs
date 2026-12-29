use super::*;
use papote_core::attachment::ImageMime;
use papote_core::fakes::{CountingIds, FakeClock};
use papote_core::ids::{AttachmentId, ConversationId, IdGen, MessageId, RunId};
use papote_core::message::MessageStatus;
use papote_core::provider::ToolSpec;
use papote_core::time::Clock;

pub(super) fn request(text: &str, with_dice: bool) -> ModelRequest {
    request_of(vec![Block::Text { text: text.into() }], with_dice)
}

/// A message of `role` holding `blocks`.
pub(super) fn message(role: Role, blocks: Vec<Block>) -> Message {
    let ids = CountingIds::default();
    Message {
        id: MessageId::generate(&ids as &dyn IdGen),
        conversation_id: ConversationId::generate(&ids as &dyn IdGen),
        turn_id: RunId::generate(&ids as &dyn IdGen),
        role,
        status: MessageStatus::Complete,
        created_at: FakeClock::default().now(),
        blocks,
        prompt_sources: None,
    }
}

fn request_of(blocks: Vec<Block>, with_dice: bool) -> ModelRequest {
    let tools = with_dice.then(|| ToolSpec {
        name: DICE_TOOL.into(),
        description: String::new(),
        input_schema: json!({ "type": "object" }),
    });
    ModelRequest {
        model: "demo".into(),
        system: String::new(),
        messages: vec![message(Role::User, blocks)],
        tools: tools.into_iter().collect(),
        max_tokens: 100,
        effort: None,
        attachments: Default::default(),
    }
}

#[tokio::test]
async fn an_image_is_echoed_as_a_mark() -> Result<(), ProviderError> {
    let ids = CountingIds::default();
    let image = Block::Image {
        attachment: AttachmentId::generate(&ids as &dyn IdGen),
        mime: ImageMime::Png,
        width: 64,
        height: 64,
        size: 100,
    };
    let blocks = vec![
        image,
        Block::Text {
            text: "look".into(),
        },
    ];
    let mut stream = DemoProvider.stream(&request_of(blocks, false)).await?;
    let mut said = String::new();
    while let Some(event) = stream.next_event().await.transpose()? {
        if let ProviderEvent::TextDelta(t) = event {
            said.push_str(&t);
        }
    }
    assert_eq!(said, "You said: [image]\nlook");
    Ok(())
}

/// What `request` makes the demo say, and the tool it calls first, if any.
pub(super) async fn said(
    request: &ModelRequest,
) -> Result<(String, Option<String>), ProviderError> {
    let mut stream = DemoProvider.stream(request).await?;
    let (mut text, mut called) = (String::new(), None);
    while let Some(event) = stream.next_event().await.transpose()? {
        match event {
            ProviderEvent::TextDelta(t) => text.push_str(&t),
            ProviderEvent::ToolCall { name, .. } => called = called.or(Some(name)),
            _ => {}
        }
    }
    Ok((text, called))
}

#[tokio::test]
async fn ask_asks_and_a_tool_result_is_echoed_by_who_called() -> Result<(), ProviderError> {
    let (_, called) = said(&request("please ask me", false)).await?;
    assert_eq!(called.as_deref(), Some("papote__ask"));

    // After its dice call, the result is the plugin's; after another call, the person's.
    for (tool, answer) in [
        (DICE_DOTTED, "The demo plugin answered: 4, 2"),
        ("papote.ask", "You answered: 4, 2"),
    ] {
        let mut r = request("Roll the dice", true);
        let mut call = r.messages[0].clone();
        call.role = Role::Assistant;
        call.blocks = vec![Block::ToolCall {
            id: papote_core::ids::ToolCallId("t1".into()),
            name: tool.into(),
            input: json!({}),
            started_at: None,
        }];
        let mut result = r.messages[0].clone();
        result.role = Role::Tool;
        result.blocks = vec![Block::Text {
            text: "4, 2".into(),
        }];
        r.messages.extend([call, result]);
        assert_eq!(said(&r).await?, (answer.to_owned(), None), "{tool}");
    }

    // Nothing said yet: an empty echo, never a failure.
    let mut empty = request("", false);
    empty.messages.clear();
    assert_eq!(said(&empty).await?, ("You said: ".to_owned(), None));
    Ok(())
}

#[test]
fn the_demo_is_free_and_has_one_model_without_effort() {
    let demo = DemoProvider;
    assert_eq!((demo.name(), demo.label()), ("demo", "Demo"));
    assert_eq!(demo.kind(), ProviderKind::Demo);
    let price = demo.price(DEMO_MODEL);
    let total = price.input + price.output + price.cache_read + price.cache_write;
    assert!(total.abs() < f64::EPSILON);
    let models = demo.models();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, DEMO_MODEL);
    assert!(!models[0].takes_effort && !models[0].takes_images);
}

#[tokio::test]
async fn show_calls_show_file_and_leaves_ask_and_dice_alone() -> Result<(), ProviderError> {
    let offered = |text: &str, with_dice: bool| {
        let mut r = request(text, with_dice);
        r.tools.push(ToolSpec {
            name: SHOW_TOOL.into(),
            description: String::new(),
            input_schema: json!({ "type": "object" }),
        });
        r
    };
    let mut stream = DemoProvider
        .stream(&offered("SHOW  notes/ask.md ", true))
        .await?;
    let first = stream.next_event().await.transpose()?;
    let Some(ProviderEvent::ToolCall { name, input, .. }) = first else {
        panic!("expected a tool call");
    };
    assert_eq!(name, SHOW_TOOL);
    assert_eq!(
        input,
        json!({ "paths": ["notes/ask.md"], "caption": "The demo shows this file" })
    );

    // Not offered, or no path: the echo, as before.
    assert_eq!(said(&request("show a.md", false)).await?.1, None);
    assert_eq!(said(&offered("show ", false)).await?.1, None);
    assert_eq!(said(&offered("shower", false)).await?.1, None);
    // The others keep their tool.
    let (_, called) = said(&offered("please ask me", false)).await?;
    assert_eq!(called.as_deref(), Some("papote__ask"));
    let (_, called) = said(&offered("roll the dice", true)).await?;
    assert_eq!(called.as_deref(), Some(DICE_TOOL));
    Ok(())
}

#[tokio::test]
async fn dice_call_the_plugin_when_it_is_offered() -> Result<(), ProviderError> {
    let mut stream = DemoProvider.stream(&request("Roll the dice", true)).await?;
    let first = stream.next_event().await.transpose()?;
    assert!(matches!(first, Some(ProviderEvent::ToolCall { ref name, .. }) if name == DICE_TOOL));
    let mut stream = DemoProvider
        .stream(&request("Roll the dice", false))
        .await?;
    let first = stream.next_event().await.transpose()?;
    assert!(matches!(first, Some(ProviderEvent::TextDelta(ref t)) if t == "The "));
    Ok(())
}
