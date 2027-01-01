use super::*;
use papote_core::attachment::{AttachmentInfo, ImageMime};
use papote_core::ids::{ConversationId, MessageId, RunId, ToolCallId};
use papote_core::message::MessageStatus;
use papote_core::provider::ToolSpec;
use papote_core::time::Timestamp;

fn msg(n: u8, role: Role, blocks: Vec<Block>) -> Message {
    Message::new(
        MessageId::parse(&format!("m_{n:026}")).expect("id"),
        ConversationId::parse(&format!("c_{:026}", 0)).expect("id"),
        RunId::parse(&format!("r_{:026}", 0)).expect("id"),
        role,
        MessageStatus::Complete,
        Timestamp(0),
        blocks,
    )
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
        model: "qwen3:4b".into(),
        system: "Be brief.".into(),
        messages,
        tools: vec![ToolSpec {
            name: "files__read".into(),
            description: "Read.".into(),
            input_schema: json!({ "type": "object" }),
        }],
        max_tokens: 8192,
        effort: None,
        attachments: BTreeMap::new(),
    }
}

fn png(n: u8) -> AttachmentId {
    AttachmentId::parse(&format!("a_{n:026}")).expect("id")
}

fn info(n: u8) -> AttachmentInfo {
    AttachmentInfo {
        id: png(n),
        mime: ImageMime::Png,
        width: 1280,
        height: 720,
        size: 10,
    }
}

#[test]
fn the_whole_multi_turn_history_goes_with_no_truncation_and_the_output_cap() {
    let body = OllamaPresentation
        .present(&request(vec![
            msg(1, Role::User, vec![text("The code word is PAPAYA-7.")]),
            msg(2, Role::Assistant, vec![text("Noted.")]),
            msg(3, Role::User, vec![text("Read a.rs.")]),
            msg(
                4,
                Role::Assistant,
                vec![
                    Block::Thinking {
                        text: "hmm".into(),
                        signature: None,
                    },
                    text("Reading."),
                    call("call_1", "files.read", json!({ "path": "a.rs" })),
                    call("call_2", "files.read", json!(null)),
                ],
            ),
            msg(
                5,
                Role::Tool,
                vec![
                    result("call_1", "fn main() {}", false, Vec::new()),
                    result("call_2", "no path", true, Vec::new()),
                ],
            ),
            msg(6, Role::User, vec![text("What was the code word?")]),
        ]))
        .expect("presents");
    assert_eq!(body["model"], "qwen3:4b");
    assert_eq!(body["stream"], true);
    assert_eq!(
        body["truncate"], false,
        "a prompt too long is refused, not cut"
    );
    assert_eq!(body["options"], json!({ "num_predict": 8192 }));
    assert!(body.get("think").is_none(), "the model's own default");
    assert_eq!(
        body["tools"][0],
        json!({ "type": "function", "function": {
            "name": "files__read", "description": "Read.", "parameters": { "type": "object" },
        } })
    );
    let msgs = body["messages"].as_array().expect("messages");
    assert_eq!(
        msgs.as_slice(),
        [
            json!({ "role": "system", "content": "Be brief." }),
            json!({ "role": "user", "content": "The code word is PAPAYA-7." }),
            json!({ "role": "assistant", "content": "Noted." }),
            json!({ "role": "user", "content": "Read a.rs." }),
            json!({ "role": "assistant", "content": "Reading.", "tool_calls": [
                { "id": "call_1", "function": { "name": "files__read", "arguments": { "path": "a.rs" } } },
                { "id": "call_2", "function": { "name": "files__read", "arguments": {} } },
            ] }),
            json!({ "role": "tool", "tool_call_id": "call_1", "tool_name": "files__read",
                    "content": "fn main() {}" }),
            json!({ "role": "tool", "tool_call_id": "call_2", "tool_name": "files__read",
                    "content": "Error: no path" }),
            json!({ "role": "user", "content": "What was the code word?" }),
        ],
        "every turn, reasoning dropped, names in wire form, arguments as objects"
    );
}

#[test]
fn no_system_prompt_no_tools_and_odd_arguments() {
    let mut req = request(vec![
        msg(1, Role::User, vec![text("Hi")]),
        msg(
            2,
            Role::Assistant,
            vec![call("c", "papote.ask", json!([1]))],
        ),
        msg(3, Role::Tool, vec![result("c", "ok", false, Vec::new())]),
    ]);
    req.system.clear();
    req.tools.clear();
    let body = OllamaPresentation.present(&req).expect("presents");
    assert!(body.get("tools").is_none());
    let msgs = body["messages"].as_array().expect("messages");
    assert_eq!(msgs[0], json!({ "role": "user", "content": "Hi" }));
    assert_eq!(
        msgs[1]["tool_calls"][0]["function"]["arguments"],
        json!({ "input": [1] })
    );
    assert_eq!(msgs[1]["content"], "", "a call alone has empty text");
}

#[test]
fn a_person_s_image_goes_as_base64_or_is_named_when_it_has_no_bytes() {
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
    let body = OllamaPresentation.present(&req).expect("presents");
    assert_eq!(
        body["messages"][1],
        json!({ "role": "user",
                "content": "[image 1280×720 PNG: not sent, this model cannot read images]\n\nWhat is this?" })
    );
    req.attachments.insert(png(7), b"png!".to_vec());
    let body = OllamaPresentation.present(&req).expect("presents");
    assert_eq!(
        body["messages"][1],
        json!({ "role": "user", "content": "What is this?", "images": ["cG5nIQ=="] })
    );
}

#[test]
fn a_result_s_images_follow_the_results_in_a_user_message() {
    let shot = ToolImage::new(&info(8), Some("C:/shots/page.png".into()));
    let gone = ToolImage::new(&info(9), None);
    let mut req = request(vec![
        msg(
            1,
            Role::Assistant,
            vec![call("call_1", "browser.shot", json!({}))],
        ),
        msg(
            2,
            Role::Tool,
            vec![
                result("call_1", "Shot.", false, vec![shot, gone]),
                text("Go on."),
            ],
        ),
    ]);
    req.attachments.insert(png(8), b"png!".to_vec());
    let body = OllamaPresentation.present(&req).expect("presents");
    let msgs = body["messages"].as_array().expect("messages");
    assert_eq!(msgs[2]["role"], "tool");
    let content = msgs[2]["content"].as_str().expect("text");
    assert!(content.starts_with("Shot.\n"), "{content}");
    assert!(
        content.contains("not sent"),
        "the image with no bytes is named: {content}"
    );
    assert_eq!(
        msgs[3],
        json!({ "role": "user",
                "content": "The images of the result of tool call call_1:\n\nGo on.",
                "images": ["cG5nIQ=="] })
    );
}
