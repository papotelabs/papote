//! Files of any type in messages: uploaded in parts into the staging folder, named safely and
//! uniquely, sent by reference once whole, placed in the working folder (a conversation's own,
//! made at its first turn, included) before the model reads the message, removed only while
//! unsent, and swept from the staging folder when no record names them.

use super::working_folder::{made, root, set_folder, with_filler};
use super::{World, world};
use crate::attachment::file::{FILE_MAX_BYTES, FILE_PART_MAX_BYTES};
use crate::attachment::{AttachmentStore, FileAttachmentInfo, UNSENT_KEPT_MS};
use crate::conversation::ConversationState;
use crate::engine::{EngineError, FileUpload};
use crate::fakes::{MemoryFileStaging, block_on};
use crate::ids::AttachmentId;
use crate::message::Block;
use crate::not_found::NotFoundReason;
use std::sync::Arc;

/// `w`'s engine staging files in memory.
fn staged(w: &mut World) -> Arc<MemoryFileStaging> {
    let staging = Arc::new(MemoryFileStaging::default());
    w.engine = w.restarted().with_file_staging(staging.clone());
    staging
}

/// A workspace with a folder, files staged in memory.
fn with_folder() -> (World, Arc<MemoryFileStaging>) {
    let mut w = world();
    set_folder(&w);
    let staging = staged(&mut w);
    (w, staging)
}

fn begin(w: &World, name: &str, size: u64) -> Result<FileAttachmentInfo, EngineError> {
    block_on(w.engine.add_file_attachment(&w.conv, name, size))
}

fn part(
    w: &World,
    id: &AttachmentId,
    offset: u64,
    bytes: &[u8],
) -> Result<FileUpload, EngineError> {
    block_on(w.engine.add_file_part(id, offset, bytes.to_vec()))
}

/// A whole file named `name` holding `bytes`.
fn upload(w: &World, name: &str, bytes: &[u8]) -> FileAttachmentInfo {
    let info = begin(w, name, bytes.len() as u64).unwrap();
    if !bytes.is_empty() {
        assert!(part(w, &info.id, 0, bytes).unwrap().complete);
    }
    info
}

fn invalid<T: std::fmt::Debug>(r: Result<T, EngineError>, says: &str) {
    match r {
        Err(EngineError::Invalid(m)) => assert!(m.contains(says), "{m:?} lacks {says:?}"),
        other => panic!("expected Invalid ({says}), got {other:?}"),
    }
}

fn send(w: &World, text: &str, ids: &[AttachmentId]) -> crate::ids::RunId {
    block_on(w.engine.send_with(&w.conv, text, ids))
        .unwrap()
        .into_turn()
        .unwrap()
}

#[test]
fn a_file_needs_a_folder_to_work_in_and_a_staging_folder() {
    let mut w = world();
    let _staging = staged(&mut w);
    invalid(begin(&w, "a.txt", 3), "workspace with a folder");
    let w = world();
    set_folder(&w);
    invalid(begin(&w, "a.txt", 3), "not available");
}

#[test]
fn a_name_is_made_safe_and_unique_in_its_conversation() {
    let (w, staging) = with_folder();
    let a = begin(&w, "..\\..\\secret/report.pdf", 10).unwrap();
    assert_eq!(a.name, "report.pdf");
    assert_eq!(a.path, format!(".papote/attachments/{}/report.pdf", w.conv));
    assert_eq!(staging.staged_bytes(&a.id), Some(Vec::new()));
    let kept = block_on(w.store.file_attachment(&a.id)).unwrap().unwrap();
    assert_eq!((kept.info, kept.message), (a.clone(), None));
    assert_eq!(begin(&w, "REPORT.pdf", 10).unwrap().name, "REPORT-2.pdf");
    assert_eq!(begin(&w, "report.pdf", 10).unwrap().name, "report-3.pdf");
    assert_eq!(begin(&w, "..", 0).unwrap().name, "file");
    // Another conversation's names are its own.
    let other = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    let there = block_on(w.engine.add_file_attachment(&other, "report.pdf", 1)).unwrap();
    assert_eq!(there.name, "report.pdf");
}

#[test]
fn the_size_and_the_parts_are_held_to_their_limits() {
    let (w, _) = with_folder();
    invalid(
        begin(&w, "big.bin", u64::from(FILE_MAX_BYTES) + 1),
        "over the limit of 52428800 (50 MB)",
    );
    invalid(begin(&w, "huge.bin", u64::MAX), "over the limit");
    assert!(begin(&w, "max.bin", u64::from(FILE_MAX_BYTES)).is_ok());
    let f = begin(&w, "a.txt", 6).unwrap();
    invalid(part(&w, &f.id, 0, b"1234567"), "past the file's size of 6");
    assert_eq!(
        part(&w, &f.id, 0, b"abc").unwrap(),
        FileUpload {
            received: 3,
            complete: false
        }
    );
    invalid(part(&w, &f.id, 0, b"abc"), "starts at byte 0, but 3 bytes");
    assert_eq!(
        part(&w, &f.id, 3, b"def").unwrap(),
        FileUpload {
            received: 6,
            complete: true
        }
    );
    let big = begin(&w, "b.bin", u64::from(FILE_MAX_BYTES)).unwrap();
    invalid(
        part(&w, &big.id, 0, &vec![0; FILE_PART_MAX_BYTES + 1]),
        "over the limit of 4194304",
    );
    let unknown = AttachmentId::parse(&format!("a_{:026}", 999)).unwrap();
    assert!(matches!(
        part(&w, &unknown, 0, b"x"),
        Err(EngineError::NotFound {
            reason: NotFoundReason::UnknownAttachment,
            ..
        })
    ));
}

#[test]
fn an_ended_conversation_takes_no_file() {
    let (w, _) = with_folder();
    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    assert!(matches!(begin(&w, "a.txt", 1), Err(EngineError::Ended)));
}

#[test]
fn a_whole_file_is_sent_by_reference_and_placed_before_the_model_reads_it() {
    let (w, staging) = with_folder();
    let half = begin(&w, "half.txt", 4).unwrap();
    part(&w, &half.id, 0, b"ha").unwrap();
    invalid(
        block_on(
            w.engine
                .send_with(&w.conv, "hi", std::slice::from_ref(&half.id)),
        ),
        "still uploading",
    );
    let f = upload(&w, "notes.md", b"# Notes");
    let img = block_on(
        w.engine
            .add_attachment(&w.conv, crate::attachment::fixtures::png(2, 2)),
    )
    .unwrap();
    w.provider.push_text("Read it.");
    let run = send(&w, "Summarise", &[f.id.clone(), img.id.clone()]);
    let user = &w.messages()[0];
    assert_eq!(
        user.blocks,
        vec![
            Block::image(&img),
            Block::file(&f),
            Block::Text {
                text: "Summarise".into()
            }
        ]
    );
    let tied = block_on(w.store.file_attachment(&f.id)).unwrap().unwrap();
    assert_eq!(tied.message.as_ref(), Some(&user.id));
    // Not placed before the turn is driven: the folder may not exist yet.
    assert!(staging.placed().is_empty());
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(
        staging.placed(),
        vec![(root(), f.path.clone(), b"# Notes".to_vec())]
    );
    assert_eq!(staging.staged_bytes(&f.id), None);
    let request = &w.provider.requests()[0];
    assert_eq!(request.messages[0].blocks[1], Block::file(&f));
    // Sent: it can neither be sent again, changed, nor removed.
    invalid(
        block_on(
            w.engine
                .send_with(&w.conv, "again", std::slice::from_ref(&f.id)),
        ),
        "already sent",
    );
    assert!(matches!(
        part(&w, &f.id, 7, b"x"),
        Err(EngineError::Conflict(_))
    ));
    assert!(matches!(
        block_on(w.engine.remove_attachment(&f.id)),
        Err(EngineError::Conflict(_))
    ));
    // A later turn places nothing again.
    w.provider.push_text("Ok.");
    let run = block_on(w.engine.send(&w.conv, "And?")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(staging.placed().len(), 1);
}

#[test]
fn files_alone_title_the_conversation_with_the_first_name() {
    let (w, _) = with_folder();
    let f = upload(&w, "budget.xlsx", b"x");
    w.provider.push_text("Ok.");
    let run = send(&w, "", std::slice::from_ref(&f.id));
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(w.conversation().title, "budget.xlsx");
}

#[test]
fn a_files_count_is_held_apart_from_the_images() {
    let (w, _) = with_folder();
    let files: Vec<AttachmentId> = (0..21)
        .map(|n| upload(&w, &format!("f{n}.txt"), b"x").id)
        .collect();
    invalid(
        block_on(w.engine.send_with(&w.conv, "hi", &files)),
        "21 files in one message, over the limit of 20",
    );
    assert!(w.messages().is_empty());
}

#[test]
fn the_first_message_s_files_are_placed_in_the_conversation_s_own_folder() {
    let mut w = with_filler();
    let staging = staged(&mut w);
    let f = upload(&w, "spec.pdf", b"%PDF");
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("Ok.");
    let run = send(&w, "Read the spec", std::slice::from_ref(&f.id));
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(
        staging.placed(),
        vec![(root().join(".papote/work/a"), f.path, b"%PDF".to_vec())]
    );
}

#[test]
fn an_unsent_file_is_removed_with_its_staged_bytes() {
    let (w, staging) = with_folder();
    let f = upload(&w, "a.txt", b"abc");
    block_on(w.engine.remove_attachment(&f.id)).unwrap();
    assert_eq!(block_on(w.store.file_attachment(&f.id)).unwrap(), None);
    assert_eq!(staging.staged_bytes(&f.id), None);
    assert!(matches!(
        block_on(w.engine.remove_attachment(&f.id)),
        Err(EngineError::NotFound {
            reason: NotFoundReason::UnknownAttachment,
            ..
        })
    ));
    // Its name is free again.
    assert_eq!(upload(&w, "a.txt", b"x").name, "a.txt");
}

#[test]
fn the_start_drops_old_unsent_files_and_sweeps_what_no_record_names() {
    let (w, staging) = with_folder();
    let old = upload(&w, "old.txt", b"o");
    let sent = upload(&w, "sent.txt", b"s");
    w.provider.push_text("Ok.");
    let run = send(&w, "", std::slice::from_ref(&sent.id));
    block_on(w.engine.drive(&run)).unwrap();
    let orphan = AttachmentId::parse(&format!("a_{:026}", 900)).unwrap();
    staging.leave(orphan.clone(), b"left by a crash".to_vec());
    assert_eq!(
        block_on(w.engine.purge_unsent_attachments()).unwrap(),
        (0, 1)
    );
    assert_eq!(staging.staged_bytes(&orphan), None);
    assert!(staging.staged_bytes(&old.id).is_some());

    w.clock.advance(UNSENT_KEPT_MS);
    let fresh = upload(&w, "fresh.txt", b"f");
    assert_eq!(
        block_on(w.engine.purge_unsent_attachments()).unwrap(),
        (1, 1)
    );
    assert_eq!(block_on(w.store.file_attachment(&old.id)).unwrap(), None);
    assert_eq!(staging.staged_bytes(&old.id), None);
    assert!(
        block_on(w.store.file_attachment(&sent.id))
            .unwrap()
            .is_some()
    );
    assert_eq!(staging.staged_bytes(&fresh.id), Some(b"f".to_vec()));

    // A purged conversation's staged files go at the next start.
    let kept = upload(&w, "kept.txt", b"k");
    block_on(w.engine.delete(&w.conv)).unwrap();
    block_on(w.engine.finish_deletions()).unwrap();
    assert_eq!(
        block_on(w.engine.purge_unsent_attachments()).unwrap(),
        (0, 2)
    );
    assert_eq!(staging.staged_bytes(&kept.id), None);
    assert_eq!(staging.staged_bytes(&fresh.id), None);
}
