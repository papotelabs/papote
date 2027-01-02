use super::*;
use papote_core::choice::Effort;
use papote_core::ids::{ConversationId, MessageId, RunId, ToolCallId};
use papote_core::message::MessageStatus;
use papote_core::provider::ToolSpec;
use papote_core::time::Timestamp;

fn present(request: &ModelRequest) -> Value {
    AnthropicPresentation::default().present(request).unwrap()
}

/// The body without its prompt-cache marks, which `the_prompt_is_cached_...` checks alone.
fn unmarked(mut body: Value) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(map) => {
                map.remove("cache_control");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut body);
    body
}

fn msg(n: u8, role: Role, blocks: Vec<Block>) -> Message {
    Message::new(
        MessageId::parse(&format!("m_{n:026}")).unwrap(),
        ConversationId::parse(&format!("c_{:026}", 0)).unwrap(),
        RunId::parse(&format!("r_{:026}", 0)).unwrap(),
        role,
        MessageStatus::Complete,
        Timestamp(0),
        blocks,
    )
}

fn text(n: u8, role: Role, t: &str) -> Message {
    msg(n, role, vec![Block::Text { text: t.into() }])
}

fn tool_loop() -> ModelRequest {
    let call = ToolCallId("toolu_1".into());
    let other = ToolCallId("toolu_2".into());
    let result = |id: &ToolCallId, content: &str| Block::ToolResult {
        tool_call_id: id.clone(),
        content: content.into(),
        is_error: false,
        command: None,
        failure: None,
        images: Vec::new(),
    };
    ModelRequest {
        model: "claude-sonnet-5-5".into(),
        system: "Be brief.".into(),
        messages: vec![
            text(1, Role::User, "Pick."),
            msg(
                2,
                Role::Assistant,
                vec![
                    Block::Thinking {
                        text: "hmm".into(),
                        signature: Some("sig".into()),
                    },
                    Block::Thinking {
                        text: "unsigned".into(),
                        signature: None,
                    },
                    // Two calls in one answer: their results go back together.
                    Block::ToolCall {
                        id: call.clone(),
                        name: "papote.ask".into(),
                        input: json!({ "q": 1 }),
                        started_at: None,
                    },
                    Block::ToolCall {
                        id: other.clone(),
                        name: "files.read".into(),
                        input: json!({ "path": "a" }),
                        started_at: None,
                    },
                ],
            ),
            msg(3, Role::Tool, vec![result(&call, "Database: SQLite")]),
            msg(4, Role::Tool, vec![result(&other, "a's text")]),
            text(5, Role::User, "Go on."),
        ],
        tools: vec![ToolSpec::new(
            "papote__ask",
            "Ask.",
            json!({ "type": "object" }),
        )],
        max_tokens: 1024,
        effort: None,
        attachments: BTreeMap::new(),
    }
}

#[test]
fn maps_roles_tools_and_parallel_results() {
    let request = tool_loop();
    let body = unmarked(present(&request));
    assert!(
        body.get("output_config").is_none(),
        "no effort: the model's default"
    );
    assert_eq!(body["stream"], true);
    assert_eq!(
        body["system"],
        json!([{ "type": "text", "text": "Be brief." }])
    );
    assert_eq!(body["tools"][0]["name"], "papote__ask");
    assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(
        msgs.len(),
        3,
        "the tool results and the next text share a user turn"
    );
    let answer = msgs[1]["content"].as_array().unwrap();
    assert_eq!(answer.len(), 3, "unsigned reasoning dropped");
    assert_eq!(answer[1]["name"], "papote__ask");
    assert_eq!(answer[2]["name"], "files__read");
    let results = &msgs[2]["content"];
    assert_eq!(results[0]["tool_use_id"], "toolu_1");
    assert_eq!(results[1]["tool_use_id"], "toolu_2");
    assert_eq!(results[1]["type"], "tool_result");
    assert_eq!(results[2]["text"], "Go on.");

    let with_effort = ModelRequest {
        effort: Some(Effort::Max),
        ..request
    };
    let body = present(&with_effort);
    assert_eq!(body["output_config"], json!({ "effort": "max" }));
}

#[test]
fn a_tool_marked_deferred_is_sent_whole_as_any_other() {
    // Only Claude Code's provider defers a definition: here the mark changes nothing.
    let upfront = present(&tool_loop());
    let mut marked = tool_loop();
    marked.tools = marked
        .tools
        .into_iter()
        .map(|t| t.with_deferred(true))
        .collect();
    assert_eq!(present(&marked), upfront);
}

#[test]
fn a_model_that_thinks_adaptively_is_asked_to_and_shows_its_reasoning() {
    let body = present(&tool_loop());
    assert_eq!(
        body["thinking"],
        json!({ "type": "adaptive", "display": "summarized" })
    );
    let old = ModelRequest {
        model: "claude-3-haiku-20240307".into(),
        ..tool_loop()
    };
    assert!(
        present(&old).get("thinking").is_none(),
        "a model not known to think adaptively is not asked to"
    );
}

#[test]
fn the_prompt_is_cached_at_the_system_and_the_last_two_user_turns() {
    let body = present(&tool_loop());
    let mark = json!({ "type": "ephemeral" });
    assert_eq!(body["system"][0]["cache_control"], mark);
    let msgs = body["messages"].as_array().unwrap();
    // The last block of the last turn, and of the user turn before it.
    assert_eq!(msgs[2]["content"][2]["cache_control"], mark);
    assert_eq!(msgs[0]["content"][0]["cache_control"], mark);
    let marks = body.to_string().matches("cache_control").count();
    assert_eq!(marks, 3, "at most four breakpoints are allowed: {body}");

    // No system, a single turn: one mark.
    let bare = ModelRequest {
        system: String::new(),
        messages: vec![text(1, Role::User, "Hi")],
        ..tool_loop()
    };
    let body = present(&bare);
    assert!(body.get("system").is_none(), "an empty system is not sent");
    assert_eq!(body["messages"][0]["content"][0]["cache_control"], mark);
    assert_eq!(body.to_string().matches("cache_control").count(), 1);
}

fn image_request(with_bytes: bool) -> ModelRequest {
    let id = AttachmentId::parse(&format!("a_{:026}", 7)).unwrap();
    let attachments = with_bytes
        .then(|| (id.clone(), b"\x89PNG-bytes".to_vec()))
        .into_iter()
        .collect();
    ModelRequest {
        model: "claude-sonnet-5-5".into(),
        system: String::new(),
        messages: vec![msg(
            1,
            Role::User,
            vec![
                Block::Image {
                    attachment: id,
                    mime: papote_core::attachment::ImageMime::Png,
                    width: 1280,
                    height: 720,
                    size: 10,
                },
                Block::Text {
                    text: "What is this?".into(),
                },
            ],
        )],
        tools: Vec::new(),
        max_tokens: 1024,
        effort: None,
        attachments,
    }
}

#[test]
fn a_file_goes_as_the_text_of_its_path_never_its_bytes() {
    let id = AttachmentId::parse(&format!("a_{:026}", 8)).unwrap();
    let path = format!(".papote/attachments/c_{:026}/report.pdf", 1);
    let request = ModelRequest {
        messages: vec![msg(
            1,
            Role::User,
            vec![
                Block::File {
                    attachment: id,
                    name: "report.pdf".into(),
                    path: path.clone(),
                    size: 120 * 1024,
                },
                Block::Text {
                    text: "Summarise it.".into(),
                },
            ],
        )],
        ..image_request(false)
    };
    let body = unmarked(present(&request));
    let content = &body["messages"][0]["content"];
    assert_eq!(
        content[0],
        json!({ "type": "text", "text": format!(
            "[file attached: report.pdf (120 KB), saved at {path} in the working folder]"
        ) })
    );
    assert_eq!(content[1]["text"], "Summarise it.");
}

#[test]
fn an_image_goes_as_a_base64_block_before_its_text() {
    let body = unmarked(present(&image_request(true)));
    let content = &body["messages"][0]["content"];
    assert_eq!(
        content[0],
        json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/png",
                "data": STANDARD.encode(b"\x89PNG-bytes"),
            },
        })
    );
    assert_eq!(
        content[1],
        json!({ "type": "text", "text": "What is this?" })
    );
}

#[test]
fn an_image_without_bytes_is_named_for_a_model_that_reads_none() {
    let body = present(&image_request(false));
    let content = &body["messages"][0]["content"];
    assert_eq!(
        content[0],
        json!({
            "type": "text",
            "text": "[image 1280×720 PNG: not sent, this model cannot read images]",
        })
    );
    assert!(!body.to_string().contains("\"image\""));
}

/// A result of the screenshot tool, with one image, after its call.
fn shot_request(with_bytes: bool) -> ModelRequest {
    let id = AttachmentId::parse(&format!("a_{:026}", 8)).unwrap();
    let call = ToolCallId("toolu_9".into());
    let attachments = with_bytes
        .then(|| (id.clone(), b"PNG-shot".to_vec()))
        .into_iter()
        .collect();
    ModelRequest {
        model: "claude-sonnet-5-5".into(),
        system: String::new(),
        messages: vec![
            msg(
                1,
                Role::Assistant,
                vec![Block::ToolCall {
                    id: call.clone(),
                    name: "browser.screenshot".into(),
                    input: json!({}),
                    started_at: None,
                }],
            ),
            msg(
                2,
                Role::Tool,
                vec![Block::ToolResult {
                    tool_call_id: call,
                    content: "The page.".into(),
                    is_error: false,
                    command: None,
                    failure: None,
                    images: vec![ToolImage {
                        attachment: id,
                        mime: ImageMime::Png,
                        width: 1280,
                        height: 720,
                        size: 10,
                        path: Some("C:/shots/page.png".into()),
                    }],
                }],
            ),
        ],
        tools: Vec::new(),
        max_tokens: 1024,
        effort: None,
        attachments,
    }
}

#[test]
fn a_tools_image_goes_as_an_image_block_inside_its_result() {
    let body = unmarked(present(&shot_request(true)));
    assert_eq!(
        body["messages"][1]["content"][0],
        json!({
            "type": "tool_result", "tool_use_id": "toolu_9", "is_error": false,
            "content": [
                { "type": "text", "text": "The page." },
                { "type": "image", "source": {
                    "type": "base64", "media_type": "image/png",
                    "data": STANDARD.encode(b"PNG-shot"),
                } },
            ],
        })
    );
}

#[test]
fn a_tools_image_without_bytes_is_named_without_its_unlabelled_saved_file() {
    // The path is a plugin's words, named only between its markers by the engine, which
    // knows the plugin; this fallback does not, so it leaves the path out.
    let body = present(&shot_request(false));
    assert_eq!(
        body["messages"][1]["content"][0]["content"][1],
        json!({
            "type": "text",
            "text": "[image 1280×720 PNG: not sent, this model cannot read images]",
        })
    );
}
