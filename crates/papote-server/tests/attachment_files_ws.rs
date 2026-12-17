//! Files of any type in messages over the socket: `attachment.addFile`, then
//! `attachment.addFilePart` until complete, `conversation.send` naming it, the file placed in
//! the working folder under `.papote/attachments/<conversation>/` and gone from the staging
//! folder; `attachment.remove` of an unsent one, the sweep at start, and the error codes.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::*;
use papote_plugin_host::Catalog;
use papote_server::file_staging::DiskFileStaging;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// A server staging files in `data`, with a workspace `files` working in `work`.
async fn start_in(data: &Path, work: &Path) -> Server {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.file_staging = Arc::new(DiskFileStaging::new(staged_dir(data)));
    let server = start_stores_bare(stores, Catalog::default()).await;
    let folder = work.display().to_string();
    let ws = server
        .app
        .engine
        .create_workspace("Files", Some(folder))
        .await
        .unwrap();
    assert_eq!(ws.slug.as_str(), "files");
    server
}

fn staged_dir(data: &Path) -> PathBuf {
    data.join("staged-files")
}

async fn create_in(c: &mut Client, workspace: &str) -> String {
    let created = c
        .call("conversation.create", json!({ "workspace": workspace }))
        .await;
    created["result"]["conversation"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{created}"))
        .to_owned()
}

async fn add_file(c: &mut Client, conversation: &str, name: &str, size: u64) -> Value {
    c.call(
        "attachment.addFile",
        json!({ "conversation": conversation, "name": name, "size": size }),
    )
    .await
}

async fn add_part(c: &mut Client, attachment: &str, offset: u64, bytes: &[u8]) -> Value {
    c.call(
        "attachment.addFilePart",
        json!({ "attachment": attachment, "offset": offset, "data": STANDARD.encode(bytes) }),
    )
    .await
}

fn id_of(added: &Value) -> String {
    added["result"]["attachment"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{added}"))
        .to_owned()
}

/// Waits until `path` exists, or fails after ten seconds.
async fn appears(path: &Path) {
    for _ in 0..200 {
        if path.is_file() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{} never appeared", path.display());
}

#[tokio::test]
async fn a_file_is_uploaded_in_parts_sent_and_placed_in_the_working_folder() {
    let (data, work) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let server = start_in(data.path(), work.path()).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = create_in(&mut c, "files").await;

    // A path in the name is dropped: only its last part is kept.
    let added = add_file(&mut c, &id, "../../evil/report.txt", 11).await;
    let a = id_of(&added);
    let path = format!(".papote/attachments/{id}/report.txt");
    assert_eq!(
        added["result"]["attachment"],
        json!({ "id": a, "name": "report.txt", "size": 11, "path": path }),
        "{added}"
    );
    // The same name again gets a number.
    let twin = add_file(&mut c, &id, "report.txt", 1).await;
    assert_eq!(
        twin["result"]["attachment"]["name"], "report-2.txt",
        "{twin}"
    );

    let first = add_part(&mut c, &a, 0, b"hello ").await;
    assert_eq!(first["result"], json!({ "received": 6, "complete": false }));
    let early = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Read it", "attachments": [a] }),
        )
        .await;
    assert_eq!(early["error"]["code"], -32602, "{early}");
    let wrong = add_part(&mut c, &a, 0, b"world").await;
    assert_eq!(wrong["error"]["code"], -32602, "{wrong}");
    let last = add_part(&mut c, &a, 6, b"world").await;
    assert_eq!(last["result"], json!({ "received": 11, "complete": true }));
    assert!(staged_dir(data.path()).join(&a).is_file());

    c.resub(&format!("conversation/{id}")).await;
    server.provider.push_text("Read.");
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Read it", "attachments": [a] }),
        )
        .await;
    assert!(sent["result"]["turn"].is_string(), "{sent}");
    let p = c.patch_at("messages").await;
    assert_eq!(
        p["ops"][0]["value"]["blocks"],
        json!([
            { "type": "file", "attachment": a, "name": "report.txt", "path": path, "size": 11 },
            { "type": "text", "text": "Read it" },
        ]),
        "{p}"
    );
    let placed = work.path().join(&path);
    appears(&placed).await;
    assert_eq!(std::fs::read(&placed).unwrap(), b"hello world");
    assert!(!staged_dir(data.path()).join(&a).exists());

    // Sent: it stays with its message.
    let removed = c
        .call("attachment.remove", json!({ "attachment": a }))
        .await;
    assert_eq!(removed["error"]["code"], -32002, "{removed}");
}

#[tokio::test]
async fn refused_files_and_their_codes() {
    let (data, work) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let server = start_in(data.path(), work.path()).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = create_in(&mut c, "files").await;

    let big = add_file(&mut c, &id, "big.iso", 50 * 1024 * 1024 + 1).await;
    assert_eq!(big["error"]["code"], -32602, "{big}");
    let said = big["error"]["message"].as_str().unwrap();
    assert!(
        said.contains("over the limit of 52428800 (50 MB)"),
        "{said}"
    );
    let negative = add_file(&mut c, &id, "x.bin", 0).await;
    assert!(
        negative["result"]["attachment"]["id"].is_string(),
        "{negative}"
    );

    let f = id_of(&add_file(&mut c, &id, "a.bin", 50 * 1024 * 1024).await);
    let over = add_part(&mut c, &f, 0, &vec![0; 4 * 1024 * 1024 + 1]).await;
    assert_eq!(over["error"]["code"], -32602, "{over}");
    let broken = c
        .call(
            "attachment.addFilePart",
            json!({ "attachment": f, "offset": 0, "data": "%%%" }),
        )
        .await;
    assert_eq!(broken["error"]["code"], -32602, "{broken}");
    let unknown = add_part(&mut c, &format!("a_{:026}", 999), 0, b"x").await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
    assert_eq!(unknown["error"]["data"]["reason"], "unknown-attachment");

    // Removed while unsent, with its staged bytes; then unknown.
    let removed = c
        .call("attachment.remove", json!({ "attachment": f }))
        .await;
    assert_eq!(removed["result"], json!({}), "{removed}");
    assert!(!staged_dir(data.path()).join(&f).exists());
    let again = c
        .call("attachment.remove", json!({ "attachment": f }))
        .await;
    assert_eq!(again["error"]["code"], -32001, "{again}");

    // The workspace `default` has no folder: no file there.
    let nowhere = c.create().await;
    let no_folder = add_file(&mut c, &nowhere, "a.txt", 1).await;
    assert_eq!(no_folder["error"]["code"], -32602, "{no_folder}");
    let unknown_conv = add_file(&mut c, &format!("c_{:026}", 999), "a.txt", 1).await;
    assert_eq!(unknown_conv["error"]["code"], -32001, "{unknown_conv}");

    // An ended conversation takes no file.
    c.call(
        "conversation.setState",
        json!({ "conversation": id, "state": "ended" }),
    )
    .await;
    let ended = add_file(&mut c, &id, "a.txt", 1).await;
    assert_eq!(ended["error"]["code"], -32002, "{ended}");
    assert_eq!(ended["error"]["data"]["reason"], "ended", "{ended}");

    let extra = c
        .call(
            "attachment.addFile",
            json!({ "conversation": id, "name": "a", "size": 1, "mime": "x" }),
        )
        .await;
    assert_eq!(extra["error"]["code"], -32602, "{extra}");
}

#[tokio::test]
async fn a_server_without_a_staging_folder_refuses_files() {
    let work = tempfile::tempdir().unwrap();
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    let folder = work.path().display().to_string();
    server
        .app
        .engine
        .create_workspace("Files", Some(folder))
        .await
        .unwrap();
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = create_in(&mut c, "files").await;
    let refused = add_file(&mut c, &id, "a.txt", 1).await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
}

#[tokio::test]
async fn the_sweep_deletes_staged_files_no_record_names() {
    let (data, work) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let server = start_in(data.path(), work.path()).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = create_in(&mut c, "files").await;
    let kept = id_of(&add_file(&mut c, &id, "kept.txt", 3).await);
    let orphan = staged_dir(data.path()).join(format!("a_{:026}", 777));
    std::fs::write(&orphan, b"left by a crash").unwrap();
    let other = staged_dir(data.path()).join("not-an-attachment");
    std::fs::write(&other, b"x").unwrap();

    let (dropped, swept) = server.app.engine.purge_unsent_attachments().await.unwrap();
    assert_eq!((dropped, swept), (0, 1));
    assert!(!orphan.exists());
    assert!(other.exists(), "a file of no attachment is not touched");
    assert!(staged_dir(data.path()).join(&kept).is_file());
}
