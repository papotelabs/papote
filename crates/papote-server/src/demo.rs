//! A stand-in provider for working on the shell without a key: it streams back what the
//! person wrote, word by word, calls `papote.ask` when the message contains "ask", and calls the
//! demo plugin's `demo.roll_dice` when it contains "dice" or "roll" (and the plugin is offered).
//! An image in the message is echoed as `[image]`.
//! Costs nothing. Started with `--provider demo`.

use async_trait::async_trait;
use papote_core::choice::{ModelOption, ProviderKind};
use papote_core::message::{Block, Role};
use papote_core::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderEvent, Usage,
};
use serde_json::json;
use std::collections::VecDeque;
use std::time::Duration;

/// The demo plugin's tool, as the model sees it.
const DICE_TOOL: &str = "demo__roll_dice";
/// `papote.show_file`, as the model sees it.
const SHOW_TOOL: &str = "papote__show_file";
/// The same, as the history keeps it.
const DICE_DOTTED: &str = "demo.roll_dice";

/// Whether the last assistant message called `tool` (dotted name).
fn last_call_was(request: &ModelRequest, tool: &str) -> bool {
    request
        .messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Assistant)
        .is_some_and(|m| m.tool_calls().any(|(_, name, _)| name == tool))
}

/// The demo provider's only model. It takes no effort, so a chosen effort is ignored.
pub const DEMO_MODEL: &str = "demo";

/// The demo provider.
#[derive(Debug, Default)]
pub struct DemoProvider;

struct Words(VecDeque<ProviderEvent>);

#[async_trait]
impl EventStream for Words {
    async fn next_event(&mut self) -> Option<Result<ProviderEvent, ProviderError>> {
        let event = self.0.pop_front()?;
        if matches!(event, ProviderEvent::TextDelta(_)) {
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        Some(Ok(event))
    }
}

fn last_text(request: &ModelRequest) -> (Role, String) {
    let Some(last) = request.messages.last() else {
        return (Role::User, String::new());
    };
    let text = last
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            Block::ToolResult { content, .. } => Some(content.as_str()),
            // The demo reads no image (`takes_images` false): it echoes that one was there.
            Block::Image { .. } => Some("[image]"),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    (last.role, text)
}

#[async_trait]
impl Provider for DemoProvider {
    fn name(&self) -> &str {
        "demo"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Demo
    }

    fn label(&self) -> &str {
        "Demo"
    }

    fn price(&self, _model: &str) -> ModelPrice {
        ModelPrice {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
        }
    }

    fn models(&self) -> Vec<ModelOption> {
        // It takes no effort and reads no image.
        vec![ModelOption::new(DEMO_MODEL, "Demo")]
    }

    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        let (role, text) = last_text(request);
        let mut events = VecDeque::new();
        let lower = text.to_lowercase();
        let wants_dice = lower.contains("dice") || lower.contains("roll");
        let has_dice = request.tools.iter().any(|t| t.name == DICE_TOOL);
        let has_show = request.tools.iter().any(|t| t.name == SHOW_TOOL);
        let shown = text
            .get(..5)
            .filter(|head| head.eq_ignore_ascii_case("show "))
            .map(|_| text[5..].trim())
            .filter(|path| !path.is_empty());
        if let (Role::User, true, Some(path)) = (role, has_show, shown) {
            events.push_back(ProviderEvent::ToolCall {
                id: format!("demo_{}", request.messages.len()),
                name: SHOW_TOOL.into(),
                input: json!({ "paths": [path], "caption": "The demo shows this file" }),
            });
        } else if role == Role::User && wants_dice && has_dice {
            events.push_back(ProviderEvent::ToolCall {
                id: format!("demo_{}", request.messages.len()),
                name: DICE_TOOL.into(),
                input: json!({ "count": 2, "sides": 6 }),
            });
        } else if role == Role::User && lower.contains("ask") {
            events.push_back(ProviderEvent::ToolCall {
                id: format!("demo_{}", request.messages.len()),
                name: "papote__ask".into(),
                input: json!({ "questions": [ {
                    "question": "Which colour should the demo use?", "header": "Colour",
                    "options": [
                        { "label": "Violet", "description": "Papote's own colour" },
                        { "label": "Teal", "description": "The plugin colour" } ] } ] }),
            });
        } else {
            let reply = match role {
                Role::Tool if last_call_was(request, DICE_DOTTED) => {
                    format!("The demo plugin answered: {text}")
                }
                Role::Tool => format!("You answered: {text}"),
                Role::User if wants_dice => {
                    "The demo plugin is not available, so I cannot roll dice.".to_owned()
                }
                _ => format!("You said: {text}"),
            };
            for word in reply.split_inclusive(' ') {
                events.push_back(ProviderEvent::TextDelta(word.to_owned()));
            }
        }
        events.push_back(ProviderEvent::Usage(Usage::default()));
        events.push_back(ProviderEvent::Finished("end_turn".into()));
        Ok(Box::new(Words(events)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::attachment::ImageMime;
    use papote_core::fakes::{CountingIds, FakeClock};
    use papote_core::ids::{AttachmentId, ConversationId, IdGen, MessageId, RunId};
    use papote_core::message::{Message, MessageStatus};
    use papote_core::provider::ToolSpec;
    use papote_core::time::Clock;

    fn request(text: &str, with_dice: bool) -> ModelRequest {
        request_of(vec![Block::Text { text: text.into() }], with_dice)
    }

    fn request_of(blocks: Vec<Block>, with_dice: bool) -> ModelRequest {
        let ids = CountingIds::default();
        let tools = with_dice.then(|| ToolSpec {
            name: DICE_TOOL.into(),
            description: String::new(),
            input_schema: json!({ "type": "object" }),
        });
        ModelRequest {
            model: "demo".into(),
            system: String::new(),
            messages: vec![Message {
                id: MessageId::generate(&ids as &dyn IdGen),
                conversation_id: ConversationId::generate(&ids as &dyn IdGen),
                turn_id: RunId::generate(&ids as &dyn IdGen),
                role: Role::User,
                status: MessageStatus::Complete,
                created_at: FakeClock::default().now(),
                blocks,
                prompt_sources: None,
            }],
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
        assert_eq!(
            said,
            "You said: [image]
look"
        );
        Ok(())
    }

    /// What `request` makes the demo say, and the tool it calls first, if any.
    async fn said(request: &ModelRequest) -> Result<(String, Option<String>), ProviderError> {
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
        assert!(
            matches!(first, Some(ProviderEvent::ToolCall { ref name, .. }) if name == DICE_TOOL)
        );
        let mut stream = DemoProvider
            .stream(&request("Roll the dice", false))
            .await?;
        let first = stream.next_event().await.transpose()?;
        assert!(matches!(first, Some(ProviderEvent::TextDelta(ref t)) if t == "The "));
        Ok(())
    }
}
