//! `papote.show_file`: files of the working folder shown as a `file` card, kept as attachments
//! tied to the tool's result, read back by id, and every path that leaves the folder refused.

use super::confirm_notify::result_of;
use super::working_folder::set_folder;
use super::{World, world};
use crate::attachment::file::FileStaging;
use crate::attachment::fixtures::png;
use crate::attachment::{AttachmentStore, ImageLimits};
use crate::card::CardBody;
use crate::engine::EngineError;
use crate::fakes::{MemoryFileStaging, MemoryFolderFiles, block_on};
use crate::message::{Block, Role};
use serde_json::{Value, json};
use std::sync::Arc;

struct Shown {
    w: World,
    staging: Arc<MemoryFileStaging>,
    folder: Arc<MemoryFolderFiles>,
    /// Calls made so far: each has a tool call id of its own.
    calls: std::cell::Cell<u32>,
}

/// A workspace with a folder, files staged and read in memory.
fn shown() -> Shown {
    let mut w = world();
    set_folder(&w);
    let staging = Arc::new(MemoryFileStaging::default());
    let folder = Arc::new(MemoryFolderFiles::default());
    w.engine = w
        .restarted()
        .with_file_staging(staging.clone())
        .with_folder_files(folder.clone());
    Shown {
        w,
        staging,
        folder,
        calls: Default::default(),
    }
}

/// Calls `papote.show_file` with `input`; its result.
fn call(s: &Shown, input: Value) -> (String, bool) {
    s.calls.set(s.calls.get() + 1);
    let id = format!("toolu_{}", s.calls.get());
    s.w.provider.push_tool_call(&id, "papote__show_file", input);
    s.w.provider.push_text("Done.");
    s.w.send("Show me.");
    result_of(&s.w, &id)
}

fn refused(s: &Shown, input: Value, says: &str) {
    let (text, is_error) = call(s, input);
    assert!(is_error && text.contains(says), "{text}");
    assert!(s.w.cards().is_empty());
}

#[test]
fn an_image_and_a_file_are_shown_kept_and_tied_to_the_result() {
    let s = shown();
    let shot = png(20, 10);
    s.folder.put("shots/a.png", &shot);
    s.folder.put("out/report.pdf", b"%PDF-1.4 hello");
    let (text, is_error) = call(
        &s,
        json!({ "paths": ["shots/a.png", ".\\out\\report.pdf"], "caption": "The page" }),
    );
    assert!(!is_error, "{text}");
    assert!(text.starts_with("Shown to the person; the files were not sent to you."));
    assert!(text.contains("shots/a.png (image/png"), "{text}");
    assert!(
        text.contains(".\\out\\report.pdf (application/pdf"),
        "{text}"
    );

    // The card: kind `file`, waiting for nobody, the files in order.
    let cards = s.w.cards();
    assert_eq!(cards.len(), 1);
    let card = serde_json::to_value(&cards[0]).unwrap();
    assert_eq!(
        (card["kind"].as_str(), card["owner"].as_str()),
        (Some("file"), Some("papote"))
    );
    assert_eq!(
        (&card["status"], &card["outcome"]),
        (&Value::Null, &Value::Null)
    );
    let CardBody::File(data) = &cards[0].body else {
        panic!("not a file card: {card}");
    };
    assert_eq!(data.caption.as_deref(), Some("The page"));
    let (image, file) = (&data.files[0], &data.files[1]);
    assert_eq!(
        (
            image.name.as_str(),
            image.path.as_str(),
            image.mime.as_str()
        ),
        ("a.png", "shots/a.png", "image/png")
    );
    assert_eq!((image.bytes, image.image), (shot.len() as u64, true));
    assert_eq!(
        (file.name.as_str(), file.path.as_str(), file.mime.as_str()),
        ("report.pdf", ".\\out\\report.pdf", "application/pdf")
    );
    assert_eq!((file.bytes, file.image), (14, false));
    let wire = &card["data"]["files"][0];
    let mut keys: Vec<_> = wire
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["attachment", "bytes", "image", "mime", "name", "path"]
    );

    // Both are tied to the tool message that holds the result, so they live with the
    // conversation; the model's message holds no bytes.
    let tool =
        s.w.messages()
            .into_iter()
            .find(|m| m.role == Role::Tool)
            .unwrap();
    assert!(
        tool.blocks
            .iter()
            .all(|b| matches!(b, Block::ToolResult { images, .. } if images.is_empty()))
    );
    let tied = block_on(s.w.store.attachment(&image.attachment))
        .unwrap()
        .unwrap();
    assert_eq!(tied.message, Some(tool.id.clone()));
    let tied = block_on(s.w.store.file_attachment(&file.attachment))
        .unwrap()
        .unwrap();
    assert_eq!(tied.message, Some(tool.id));
    assert_eq!(
        s.staging.staged_bytes(&file.attachment).unwrap(),
        b"%PDF-1.4 hello"
    );

    // The window reads them back by id: the image, then the file in slices.
    let (mime, bytes) = block_on(s.w.engine.attachment_data(&s.w.conv, &image.attachment)).unwrap();
    assert_eq!((mime.as_str(), bytes), ("image/png", shot));
    let part = block_on(s.w.engine.file_data(&s.w.conv, &file.attachment, 6)).unwrap();
    assert_eq!(
        (part.name.as_str(), part.size, part.offset),
        ("report.pdf", 14, 6)
    );
    assert_eq!(part.bytes, b".4 hello");
    let past = block_on(s.w.engine.file_data(&s.w.conv, &file.attachment, 99)).unwrap();
    assert!(past.bytes.is_empty());
    // An image is no file, and a file is no image.
    let as_file = block_on(s.w.engine.file_data(&s.w.conv, &image.attachment, 0));
    assert!(
        matches!(as_file, Err(EngineError::NotFound { .. })),
        "{as_file:?}"
    );
    let as_image = block_on(s.w.engine.attachment_data(&s.w.conv, &file.attachment));
    assert!(
        matches!(as_image, Err(EngineError::NotFound { .. })),
        "{as_image:?}"
    );
}

#[test]
fn the_model_is_told_the_files_never_sent_their_bytes() {
    let s = shown();
    s.folder.put("a.png", &png(2, 2));
    s.folder.put("b.txt", b"UNIQUEBYTES");
    let (text, _) = call(&s, json!({ "paths": ["a.png", "b.txt"] }));
    assert!(text.contains("b.txt (text/plain, 11 B)"), "{text}");
    let seen = format!(
        "{} {:?}",
        serde_json::to_string(&s.w.messages()).unwrap(),
        s.w.provider.requests()
    );
    assert!(!seen.contains("UNIQUEBYTES"));
    assert!(
        s.w.messages()
            .iter()
            .flat_map(|m| &m.blocks)
            .all(|b| !matches!(b, Block::Image { .. }))
    );
}

#[test]
fn paths_that_leave_the_folder_or_name_no_file_are_refused_by_name() {
    let s = shown();
    s.folder.put("a.png", &png(2, 2));
    s.folder.put_folder("shots");
    s.folder.put_outside("out/secret.png");
    for (path, says) in [
        ("/etc/passwd", "absolute path"),
        ("C:\\Windows\\x.png", "absolute path"),
        ("a/../a.png", "`..`"),
        ("../a.png", "`..`"),
        ("out/secret.png", "outside the working folder"),
        ("shots", "folder"),
        ("none.png", "no such file"),
    ] {
        refused(&s, json!({ "paths": [path] }), &format!("{path}: "));
        refused(&s, json!({ "paths": [path] }), says);
    }
}

#[test]
fn a_bad_path_among_good_ones_keeps_nothing() {
    let s = shown();
    s.folder.put("a.png", &png(2, 2));
    s.folder.put("b.txt", b"hello");
    refused(
        &s,
        json!({ "paths": ["a.png", "b.txt", "none.txt"] }),
        "none.txt: no such file",
    );
    assert!(
        block_on(s.w.store.file_attachments(&s.w.conv.clone()))
            .unwrap()
            .is_empty()
    );
    assert!(block_on(s.staging.staged()).unwrap().is_empty());
}

#[test]
fn the_count_the_caption_and_the_shape_are_bounded() {
    let s = shown();
    let many: Vec<String> = (0..=ImageLimits::default().per_message)
        .map(|n| format!("{n}.png"))
        .collect();
    refused(&s, json!({ "paths": many }), "1 to 8 files");
    refused(&s, json!({ "paths": [] }), "1 to 8 files");
    refused(
        &s,
        json!({ "paths": ["a.png"], "caption": "x".repeat(501) }),
        "caption",
    );
    refused(
        &s,
        json!({ "paths": ["a.png"], "other": 1 }),
        "invalid params",
    );
}

#[test]
fn the_size_limits_are_held() {
    let mut s = shown();
    // An image over the image limit, though it is a picture by its bytes.
    s.folder.put("big.png", &png(2, 2));
    s.w.engine =
        s.w.restarted()
            .with_file_staging(s.staging.clone())
            .with_folder_files(s.folder.clone())
            .with_image_limits(ImageLimits {
                max_bytes: 10,
                ..ImageLimits::default()
            });
    refused(&s, json!({ "paths": ["big.png"] }), "big.png: the image is");
    // A file that is no image is held to the file limit, not the image's.
    let over = vec![7u8; crate::attachment::file::FILE_MAX_BYTES as usize + 1];
    s.folder.put("huge.bin", &over);
    s.folder.put("fits.bin", &[7u8; 64]);
    refused(
        &s,
        json!({ "paths": ["huge.bin"] }),
        "huge.bin: the file is",
    );
    let (text, is_error) = call(&s, json!({ "paths": ["fits.bin"] }));
    assert!(
        !is_error && text.contains("fits.bin (application/octet-stream, 64 B)"),
        "{text}"
    );
}

#[test]
fn a_file_that_is_no_image_needs_a_staging_folder_but_an_image_does_not() {
    let mut s = shown();
    s.w.engine = s.w.restarted().with_folder_files(s.folder.clone());
    s.folder.put("a.png", &png(2, 2));
    s.folder.put("b.txt", b"hello");
    refused(
        &s,
        json!({ "paths": ["b.txt"] }),
        "b.txt: showing a file that is not an image",
    );
    let (text, is_error) = call(&s, json!({ "paths": ["a.png"] }));
    assert!(!is_error, "{text}");
}

#[test]
fn without_a_folder_there_is_nothing_to_read() {
    let mut w = world();
    w.engine = w
        .restarted()
        .with_folder_files(Arc::new(MemoryFolderFiles::default()));
    w.provider.push_tool_call(
        "toolu_1",
        "papote__show_file",
        json!({ "paths": ["a.png"] }),
    );
    w.provider.push_text("No.");
    w.send("Show me.");
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.contains("no folder"), "{text}");
    assert!(w.cards().is_empty());
}
