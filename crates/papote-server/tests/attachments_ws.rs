//! Images in messages over the socket: `attachment.add`, `attachment.remove`,
//! `attachment.get` and `conversation.send` with `attachments`, with their error codes.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::*;
use papote_core::attachment::fixtures::{jpeg, png};
use serde_json::{Value, json};

async fn add(c: &mut Client, conversation: &str, bytes: &[u8]) -> Value {
    c.call(
        "attachment.add",
        json!({ "conversation": conversation, "mime": "image/png", "data": STANDARD.encode(bytes) }),
    )
    .await
}

fn id_of(added: &Value) -> String {
    added["result"]["attachment"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{added}"))
        .to_owned()
}

#[tokio::test]
async fn an_image_is_added_read_back_and_sent_without_text() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;

    // The declared type is not trusted: the bytes say JPEG.
    let added = add(&mut c, &id, &jpeg(640, 480)).await;
    assert_eq!(
        added["result"]["attachment"],
        json!({ "id": id_of(&added), "mime": "image/jpeg", "width": 640, "height": 480,
                "size": jpeg(640, 480).len() }),
        "{added}"
    );
    let a = id_of(&added);
    let got = c
        .call(
            "attachment.get",
            json!({ "conversation": id, "attachment": a }),
        )
        .await;
    assert_eq!(
        got["result"],
        json!({ "mime": "image/jpeg", "data": STANDARD.encode(jpeg(640, 480)) })
    );

    c.resub(&format!("conversation/{id}")).await;
    provider.push_text("A picture.");
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "", "attachments": [a] }),
        )
        .await;
    assert!(sent["result"]["turn"].is_string(), "{sent}");
    let p = c.patch_at("messages").await;
    let message = &p["ops"][0]["value"];
    assert_eq!(
        message["blocks"],
        json!([{ "type": "image", "attachment": a, "mime": "image/jpeg", "width": 640,
                 "height": 480, "size": jpeg(640, 480).len() }]),
        "{p}"
    );

    // Sent: it stays, and cannot be sent again.
    let removed = c
        .call("attachment.remove", json!({ "attachment": a }))
        .await;
    assert_eq!(removed["error"]["code"], -32002, "{removed}");
}

#[tokio::test]
async fn refused_images_and_unknown_records_have_their_codes() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    let other = c.create().await;

    for bad in [
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
        png(10, 10)[..20].to_vec(),
        png(8001, 1),
    ] {
        let refused = add(&mut c, &id, &bad).await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
    }
    let mut big = png(1, 1);
    big.resize(5 * 1024 * 1024 + 1, 0);
    let too_big = add(&mut c, &id, &big).await;
    assert_eq!(too_big["error"]["code"], -32602, "{too_big}");
    let broken = c
        .call(
            "attachment.add",
            json!({ "conversation": id, "mime": "image/png", "data": "%%%" }),
        )
        .await;
    assert_eq!(broken["error"]["code"], -32602, "{broken}");

    let unknown_conv = format!("c_{:026}", 999);
    let nowhere = add(&mut c, &unknown_conv, &png(1, 1)).await;
    assert_eq!(nowhere["error"]["code"], -32001, "{nowhere}");
    assert_eq!(nowhere["error"]["data"]["reason"], "unknown-conversation");

    // Another conversation's image: not readable here, not sendable here.
    let foreign = id_of(&add(&mut c, &other, &png(2, 2)).await);
    let got = c
        .call(
            "attachment.get",
            json!({ "conversation": id, "attachment": foreign }),
        )
        .await;
    assert_eq!(got["error"]["code"], -32001, "{got}");
    assert_eq!(got["error"]["data"]["reason"], "unknown-attachment");
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "hi", "attachments": [foreign] }),
        )
        .await;
    assert_eq!(sent["error"]["code"], -32602, "{sent}");
    let empty = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": " ", "attachments": [] }),
        )
        .await;
    assert_eq!(empty["error"]["code"], -32602, "{empty}");

    // Removed while unsent; then unknown.
    let mine = id_of(&add(&mut c, &id, &png(2, 2)).await);
    let removed = c
        .call("attachment.remove", json!({ "attachment": mine }))
        .await;
    assert_eq!(removed["result"], json!({}), "{removed}");
    let again = c
        .call("attachment.remove", json!({ "attachment": mine }))
        .await;
    assert_eq!(again["error"]["code"], -32001, "{again}");
    assert_eq!(again["error"]["data"]["reason"], "unknown-attachment");

    // An ended conversation takes no image.
    c.call(
        "conversation.setState",
        json!({ "conversation": id, "state": "ended" }),
    )
    .await;
    let ended = add(&mut c, &id, &png(1, 1)).await;
    assert_eq!(ended["error"]["code"], -32002, "{ended}");
    assert_eq!(ended["error"]["data"]["reason"], "ended", "{ended}");
    // Nor a message: the same reason, which the shell reads rather than the words.
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Still there?" }),
        )
        .await;
    assert_eq!(sent["error"]["code"], -32002, "{sent}");
    assert_eq!(
        sent["error"]["data"],
        json!({ "reason": "ended" }),
        "{sent}"
    );

    let extra = c
        .call(
            "attachment.add",
            json!({ "conversation": other, "mime": "image/png", "data": "", "size": 1 }),
        )
        .await;
    assert_eq!(extra["error"]["code"], -32602, "{extra}");
}
