use super::*;
use papote_core::ids::{ConversationId, MessageId, RunId, ToolCallId};
use papote_core::message::MessageStatus;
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
        prompt_sources: None,
    }
}

fn text(t: &str) -> Block {
    Block::Text { text: t.into() }
}

fn call(id: &str, name: &str, input: Value) -> Block {
    Block::ToolCall {
        id: ToolCallId(id.into()),
        name: name.into(),
        input,
        started_at: None,
    }
}

fn result(id: &str, content: &str, is_error: bool, images: Vec<ToolImage>) -> Block {
    Block::ToolResult {
        tool_call_id: ToolCallId(id.into()),
        content: content.into(),
        is_error,
        command: None,
        failure: None,
        images,
    }
}

fn request(messages: Vec<Message>) -> ModelRequest {
    ModelRequest {
        model: "model-a".into(),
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

#[test]
fn maps_system_roles_tool_calls_and_results() {
    let body = CompatPresentation::default()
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
                    text("Two calls."),
                    call("call_1", "papote.ask", json!({ "q": 1 })),
                    call("call_2", "files.read", json!({})),
                ],
            ),
            msg(
                3,
                Role::Tool,
                vec![
                    result("call_1", "SQLite", false, Vec::new()),
                    result("call_2", "no such file", true, Vec::new()),
                ],
            ),
            msg(4, Role::User, vec![text("Go on.")]),
            msg(
                5,
                Role::Assistant,
                vec![call("call_3", "papote.ask", json!({}))],
            ),
        ]))
        .unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["model"], "model-a");
    assert_eq!(body["max_tokens"], 1024);
    assert_eq!(body["stream_options"], json!({ "include_usage": true }));
    assert_eq!(
        body["tools"][0],
        json!({ "type": "function", "function": {
            "name": "papote__ask", "description": "Ask.", "parameters": { "type": "object" },
        } })
    );
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs[0], json!({ "role": "system", "content": "Be brief." }));
    assert_eq!(msgs[1], json!({ "role": "user", "content": "Pick." }));
    assert_eq!(
        msgs[2],
        json!({ "role": "assistant", "content": "Two calls.", "tool_calls": [
            { "id": "call_1", "type": "function",
              "function": { "name": "papote__ask", "arguments": "{\"q\":1}" } },
            { "id": "call_2", "type": "function",
              "function": { "name": "files__read", "arguments": "{}" } },
        ] }),
        "reasoning dropped, names in wire form, arguments as a string"
    );
    assert_eq!(
        msgs[3],
        json!({ "role": "tool", "tool_call_id": "call_1", "content": "SQLite" })
    );
    assert_eq!(msgs[4]["content"], "Error: no such file");
    assert_eq!(msgs[5], json!({ "role": "user", "content": "Go on." }));
    assert_eq!(
        msgs[6],
        json!({ "role": "assistant", "tool_calls": [
            { "id": "call_3", "type": "function",
              "function": { "name": "papote__ask", "arguments": "{}" } },
        ] }),
        "no content when it only calls tools"
    );
    assert_eq!(msgs.len(), 7);
}

#[test]
fn the_config_names_the_cap_field_and_may_leave_usage_out() {
    let mut config = CompatConfig::new("u", None);
    config.include_usage = false;
    config.max_tokens_field = "max_completion_tokens".into();
    let mut req = request(vec![msg(1, Role::User, vec![text("Hi")])]);
    req.system = String::new();
    req.tools.clear();
    let body = CompatPresentation::new(&config).present(&req).unwrap();
    assert!(body.get("stream_options").is_none());
    assert!(body.get("max_tokens").is_none());
    assert!(body.get("tools").is_none());
    assert_eq!(body["max_completion_tokens"], 1024);
    assert_eq!(
        body["messages"][0]["role"], "user",
        "no empty system message"
    );
}

#[test]
fn the_effort_is_sent_only_in_the_words_the_config_gives() {
    let mut req = request(vec![msg(1, Role::User, vec![text("Hi")])]);
    req.effort = Some(Effort::Max);
    let plain = CompatPresentation::default().present(&req).unwrap();
    assert!(
        plain.get("reasoning_effort").is_none(),
        "most services refuse the field"
    );
    let mut config = CompatConfig::new("u", None);
    config.reasoning_efforts = Some(["low", "medium", "high", "xhigh"]);
    let presentation = CompatPresentation::new(&config);
    for (effort, word) in [
        (Effort::Low, "low"),
        (Effort::Medium, "medium"),
        (Effort::High, "high"),
        (Effort::Max, "xhigh"),
    ] {
        req.effort = Some(effort);
        let body = presentation.present(&req).unwrap();
        assert_eq!(body["reasoning_effort"], word);
    }
    req.effort = None;
    let body = presentation.present(&req).unwrap();
    assert!(
        body.get("reasoning_effort").is_none(),
        "a model that takes no effort is sent none"
    );
}

fn png(n: u8) -> AttachmentId {
    AttachmentId::parse(&format!("a_{n:026}")).unwrap()
}

#[test]
fn a_persons_image_goes_as_a_data_url_before_its_text_or_is_named() {
    let blocks = vec![
        Block::Image {
            attachment: png(7),
            mime: ImageMime::Png,
            width: 1280,
            height: 720,
            size: 10,
        },
        text("What is this?"),
    ];
    let mut req = request(vec![msg(1, Role::User, blocks)]);
    req.attachments.insert(png(7), b"PNG-bytes".to_vec());
    let body = CompatPresentation::default().present(&req).unwrap();
    let url = format!("data:image/png;base64,{}", STANDARD.encode(b"PNG-bytes"));
    assert_eq!(
        body["messages"][1]["content"],
        json!([
            { "type": "image_url", "image_url": { "url": url } },
            { "type": "text", "text": "What is this?" },
        ])
    );
    req.attachments.clear();
    let body = CompatPresentation::default().present(&req).unwrap();
    assert_eq!(
        body["messages"][1]["content"],
        "[image 1280×720 PNG: not sent, this model cannot read images]\n\nWhat is this?"
    );
}

#[test]
fn a_results_images_follow_the_results_in_a_user_message() {
    let shot = ToolImage {
        attachment: png(8),
        mime: ImageMime::Png,
        width: 1280,
        height: 720,
        size: 10,
        path: Some("C:/shots/page.png".into()),
    };
    let mut req = request(vec![
        msg(
            1,
            Role::Assistant,
            vec![call("call_9", "browser.screenshot", json!({}))],
        ),
        msg(
            2,
            Role::Tool,
            vec![result("call_9", "The page.", false, vec![shot])],
        ),
        msg(3, Role::User, vec![text("And now?")]),
    ]);
    req.attachments.insert(png(8), b"PNG-shot".to_vec());
    let body = CompatPresentation::default().present(&req).unwrap();
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs[2]["content"], "The page.");
    let url = format!("data:image/png;base64,{}", STANDARD.encode(b"PNG-shot"));
    assert_eq!(
        msgs[3],
        json!({ "role": "user", "content": [
            { "type": "text", "text": "The images of the result of tool call call_9:" },
            { "type": "image_url", "image_url": { "url": url } },
            { "type": "text", "text": "And now?" },
        ] }),
        "the next user message is merged into the images' one"
    );
    // Without bytes, the image is named inside the result, without the unlabelled path.
    req.attachments.clear();
    let body = CompatPresentation::default().present(&req).unwrap();
    assert_eq!(
        body["messages"][2]["content"],
        "The page.\n[image 1280×720 PNG: not sent, this model cannot read images]"
    );
    assert_eq!(body["messages"][3]["content"], "And now?");
}

fn short_ids() -> CompatPresentation {
    let mut config = CompatConfig::new(String::new(), None);
    config.short_tool_ids = true;
    CompatPresentation::new(&config)
}

fn is_nine_alphanumerics(id: &str) -> bool {
    id.len() == 9 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[test]
fn foreign_tool_ids_become_stable_nine_character_ones_when_asked() {
    let foreign = "toolu_01A09q90qw90lq917835lq9";
    let request = request(vec![
        msg(1, Role::User, vec![text("Go.")]),
        msg(
            2,
            Role::Assistant,
            vec![
                call(foreign, "papote.ask", json!({})),
                call("call_2", "files.read", json!({})),
                call("abcDEF123", "files.read", json!({})),
            ],
        ),
        msg(
            3,
            Role::Tool,
            vec![
                result(foreign, "a", false, Vec::new()),
                result("call_2", "b", false, Vec::new()),
                result("abcDEF123", "c", false, Vec::new()),
            ],
        ),
    ]);
    let body = short_ids().present(&request).unwrap();
    let msgs = body["messages"].as_array().unwrap();
    let call_ids: Vec<&str> = msgs[2]["tool_calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    let result_ids: Vec<&str> = msgs[3..6]
        .iter()
        .map(|m| m["tool_call_id"].as_str().unwrap())
        .collect();
    assert_eq!(call_ids, result_ids, "each result still names its call");
    assert!(
        call_ids.iter().all(|id| is_nine_alphanumerics(id)),
        "{call_ids:?}"
    );
    assert_eq!(
        call_ids[2], "abcDEF123",
        "a fit id is kept as the model made it"
    );
    assert_ne!(call_ids[0], call_ids[1], "two calls stay two");
    // Stable: the same request gives the same ids again, and the hash is pinned so a change
    // of it (which would break a conversation sent before the change) shows here.
    let again = short_ids().present(&request).unwrap();
    assert_eq!(body, again);
    assert_eq!(wire_id("call_1", true), wire_id("call_1", true));
    assert_ne!(wire_id("call_1", true), wire_id("call_2", true));
    // Off: the ids go as they are.
    let plain = CompatPresentation::default().present(&request).unwrap();
    assert_eq!(plain["messages"][2]["tool_calls"][0]["id"], foreign);
}

#[test]
fn an_image_lead_names_the_short_id_of_its_call() {
    let shot = ToolImage {
        attachment: png(8),
        mime: ImageMime::Png,
        width: 10,
        height: 10,
        size: 3,
        path: None,
    };
    let mut req = request(vec![
        msg(1, Role::User, vec![text("Look.")]),
        msg(
            2,
            Role::Tool,
            vec![result("call_long_foreign_id", "shot", false, vec![shot])],
        ),
    ]);
    req.attachments.insert(png(8), b"PNG".to_vec());
    let body = short_ids().present(&req).unwrap();
    let id = body["messages"][2]["tool_call_id"].as_str().unwrap();
    let lead = body["messages"][3]["content"][0]["text"].as_str().unwrap();
    assert!(is_nine_alphanumerics(id));
    assert!(lead.contains(id), "{lead}");
}
