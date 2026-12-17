use super::*;
use papote_core::attachment::ImageMime;
use papote_core::ids::{ConversationId, MessageId, RunId, ToolCallId};
use papote_core::message::{MessageStatus, ToolImage};
use papote_core::provider::ToolSpec;
use papote_core::time::Timestamp;

fn msg(n: u8, role: Role, blocks: Vec<Block>) -> Message {
    Message {
        id: MessageId::parse(&format!("m_{n:026}")).unwrap(),
        conversation_id: ConversationId::parse(&format!("c_{:026}", 0)).unwrap(),
        turn_id: RunId::parse(&format!("r_{:026}", 0)).unwrap(),
        role,
        status: MessageStatus::Complete,
        created_at: Timestamp(0),
        blocks,
    }
}

fn text(t: &str) -> Block {
    Block::Text { text: t.into() }
}

fn result(call: &ToolCallId, content: &str, is_error: bool, images: Vec<ToolImage>) -> Block {
    Block::ToolResult {
        tool_call_id: call.clone(),
        content: content.into(),
        is_error,
        command: None,
        failure: None,
        images,
    }
}

fn request(messages: Vec<Message>) -> ModelRequest {
    ModelRequest {
        model: "gpt-5.1".into(),
        system: "Be brief.".into(),
        messages,
        tools: vec![ToolSpec {
            name: "papote__ask".into(),
            description: "Ask.".into(),
            input_schema: json!({ "type": "object" }),
        }],
        max_tokens: 1024,
        effort: None,
        attachments: BTreeMap::new(),
    }
}

fn openai() -> CompatPresentation {
    CompatPresentation {
        dialect: Dialect::OPENAI,
    }
}

#[test]
fn maps_roles_tool_calls_and_results() {
    let a = ToolCallId("call_a".into());
    let b = ToolCallId("call_b".into());
    let body = openai()
        .present(&request(vec![
            msg(1, Role::User, vec![text("Pick.")]),
            msg(
                2,
                Role::Assistant,
                vec![
                    Block::Thinking {
                        text: "hmm".into(),
                        signature: Some("sig".into()),
                    },
                    text("Asking."),
                    Block::ToolCall {
                        id: a.clone(),
                        name: "papote.ask".into(),
                        input: json!({ "q": 1 }),
                        started_at: None,
                    },
                    Block::ToolCall {
                        id: b.clone(),
                        name: "files.read".into(),
                        input: json!({}),
                        started_at: None,
                    },
                ],
            ),
            msg(
                3,
                Role::Tool,
                vec![
                    result(&a, "SQLite", false, Vec::new()),
                    result(&b, "no such file", true, Vec::new()),
                ],
            ),
            msg(4, Role::User, vec![text("Go on.")]),
        ]))
        .unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["max_completion_tokens"], 1024);
    assert!(body.get("max_tokens").is_none());
    assert_eq!(body["stream_options"], json!({ "include_usage": true }));
    assert!(body.get("reasoning_effort").is_none(), "no effort asked");
    assert_eq!(
        body["tools"][0],
        json!({ "type": "function", "function": {
            "name": "papote__ask", "description": "Ask.", "parameters": { "type": "object" },
        } })
    );
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 6, "{msgs:#?}");
    assert_eq!(msgs[0], json!({ "role": "system", "content": "Be brief." }));
    assert_eq!(msgs[1], json!({ "role": "user", "content": "Pick." }));
    assert_eq!(msgs[2]["content"], "Asking.", "reasoning is not sent back");
    assert_eq!(
        msgs[2]["tool_calls"][0],
        json!({ "id": "call_a", "type": "function",
            "function": { "name": "papote__ask", "arguments": "{\"q\":1}" } })
    );
    assert_eq!(msgs[2]["tool_calls"][1]["function"]["name"], "files__read");
    assert_eq!(
        msgs[3],
        json!({ "role": "tool", "tool_call_id": "call_a", "content": "SQLite" })
    );
    assert_eq!(msgs[4]["content"], "Error: no such file");
    assert_eq!(msgs[5], json!({ "role": "user", "content": "Go on." }));
}

#[test]
fn an_assistant_turn_of_calls_alone_has_null_content_and_an_empty_one_is_dropped() {
    let a = ToolCallId("call_a".into());
    let body = openai()
        .present(&request(vec![
            msg(1, Role::User, vec![text("Hi")]),
            msg(
                2,
                Role::Assistant,
                vec![Block::Thinking {
                    text: "only thoughts".into(),
                    signature: None,
                }],
            ),
            msg(
                3,
                Role::Assistant,
                vec![Block::ToolCall {
                    id: a.clone(),
                    name: "papote.ask".into(),
                    input: json!({}),
                    started_at: None,
                }],
            ),
            msg(4, Role::Tool, vec![result(&a, "", false, Vec::new())]),
        ]))
        .unwrap();
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 4, "{msgs:#?}");
    assert_eq!(msgs[2]["content"], Value::Null);
    assert_eq!(msgs[3]["content"], "(no output)");
}

#[test]
fn the_effort_and_the_cap_follow_the_dialect() {
    let mut r = request(vec![msg(1, Role::User, vec![text("Hi")])]);
    r.effort = Some(Effort::Max);
    r.tools.clear();
    r.system.clear();
    let body = openai().present(&r).unwrap();
    assert_eq!(body["reasoning_effort"], "high");
    assert!(body.get("tools").is_none());
    assert_eq!(
        body["messages"].as_array().unwrap().len(),
        1,
        "no empty system"
    );
    r.effort = Some(Effort::Low);
    assert_eq!(openai().present(&r).unwrap()["reasoning_effort"], "low");
    let plain = CompatPresentation {
        dialect: Dialect::PLAIN,
    }
    .present(&r)
    .unwrap();
    assert_eq!(plain["max_tokens"], 1024);
    assert!(plain.get("max_completion_tokens").is_none());
    assert!(
        plain.get("reasoning_effort").is_none(),
        "this server takes none"
    );
}

fn shot(id: &AttachmentId) -> ToolImage {
    ToolImage {
        attachment: id.clone(),
        mime: ImageMime::Png,
        width: 1280,
        height: 720,
        size: 10,
        path: Some("C:/shots/page.png".into()),
    }
}

#[test]
fn images_go_as_data_urls_and_a_tools_images_follow_every_result() {
    let photo = AttachmentId::parse(&format!("a_{:026}", 7)).unwrap();
    let page = AttachmentId::parse(&format!("a_{:026}", 8)).unwrap();
    let (a, b) = (ToolCallId("call_a".into()), ToolCallId("call_b".into()));
    let call = |id: &ToolCallId| Block::ToolCall {
        id: id.clone(),
        name: "browser.screenshot".into(),
        input: json!({}),
        started_at: None,
    };
    let mut r = request(vec![
        msg(
            1,
            Role::User,
            vec![
                Block::Image {
                    attachment: photo.clone(),
                    mime: ImageMime::Jpeg,
                    width: 10,
                    height: 10,
                    size: 3,
                },
                text("What is this?"),
            ],
        ),
        msg(2, Role::Assistant, vec![call(&a), call(&b)]),
        msg(
            3,
            Role::Tool,
            vec![result(&a, "The page.", false, vec![shot(&page)])],
        ),
        msg(4, Role::Tool, vec![result(&b, "Again.", false, Vec::new())]),
    ]);
    r.attachments = BTreeMap::from([
        (photo, b"jpg".to_vec()),
        (page.clone(), b"PNG-shot".to_vec()),
    ]);
    let body = openai().present(&r).unwrap();
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(
        msgs[1]["content"],
        json!([
            { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{}", STANDARD.encode(b"jpg")) } },
            { "type": "text", "text": "What is this?" },
        ])
    );
    let roles: Vec<&str> = msgs.iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(
        roles,
        ["system", "user", "assistant", "tool", "tool", "user"],
        "the image waits until both results are given"
    );
    assert_eq!(
        msgs[5]["content"][1]["image_url"]["url"],
        format!("data:image/png;base64,{}", STANDARD.encode(b"PNG-shot"))
    );

    // A model that reads no image: each is named in text, without the saved file's path.
    r.attachments.clear();
    let body = openai().present(&r).unwrap();
    assert_eq!(
        body["messages"][1]["content"][0]["text"],
        "[image 10×10 JPEG: not sent, this model cannot read images]"
    );
    assert_eq!(
        body["messages"][5]["content"][1]["text"],
        "[image 1280×720 PNG: not sent, this model cannot read images]"
    );
    assert!(!body.to_string().contains("image_url"));
}
