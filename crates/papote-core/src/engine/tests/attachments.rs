//! Images in messages: uploaded alone, checked by their bytes, sent with a message (tied in
//! its commit), removed only while unsent, read only from their conversation.

use super::{World, world};
use crate::attachment::AttachmentStore;
use crate::attachment::fixtures::{gif, jpeg, png};
use crate::attachment::{AttachmentInfo, ImageLimits, ImageMime, UNSENT_KEPT_MS};
use crate::conversation::ConversationState;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::{AttachmentId, ConversationId};
use crate::message::{Block, Role};
use crate::not_found::NotFoundReason;

fn add(w: &World, bytes: Vec<u8>) -> Result<AttachmentInfo, EngineError> {
    block_on(w.engine.add_attachment(&w.conv, bytes))
}

fn invalid<T: std::fmt::Debug>(r: Result<T, EngineError>, says: &str) {
    match r {
        Err(EngineError::Invalid(m)) => assert!(m.contains(says), "{m:?} lacks {says:?}"),
        other => panic!("expected Invalid ({says}), got {other:?}"),
    }
}

fn not_found<T: std::fmt::Debug>(r: Result<T, EngineError>, reason: NotFoundReason) {
    assert!(
        matches!(&r, Err(EngineError::NotFound { reason: got, .. }) if *got == reason),
        "{r:?}"
    );
}

fn other_conversation(w: &World) -> ConversationId {
    block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id
}

#[test]
fn an_image_is_read_from_its_bytes_and_kept_unsent() {
    let w = world();
    let info = add(&w, png(1280, 720)).unwrap();
    assert!(info.id.as_str().starts_with("a_"));
    assert_eq!(
        (info.mime, info.width, info.height, info.size),
        (ImageMime::Png, 1280, 720, 33)
    );
    let kept = block_on(w.store.attachment(&info.id)).unwrap().unwrap();
    assert_eq!((kept.conversation, kept.message), (w.conv.clone(), None));
    assert_eq!(add(&w, jpeg(10, 20)).unwrap().mime, ImageMime::Jpeg);
    assert_eq!(add(&w, gif(3, 3)).unwrap().mime, ImageMime::Gif);
}

#[test]
fn a_refused_type_a_corrupt_header_and_the_limits_are_invalid() {
    let w = world();
    invalid(add(&w, b"<svg xmlns=\"x\"/>".to_vec()), "only PNG");
    invalid(add(&w, b"not an image at all".to_vec()), "only PNG");
    invalid(add(&w, png(10, 10)[..20].to_vec()), "corrupt");
    invalid(add(&w, png(8001, 10)), "8000 on a side");
    let mut big = png(10, 10);
    big.resize(5 * 1024 * 1024 + 1, 0);
    invalid(add(&w, big), "over the limit of 5242880");
}

#[test]
fn the_limits_can_be_set_lower() {
    let mut w = world();
    let limits = ImageLimits {
        max_bytes: 20,
        max_side: 100,
        per_message: 1,
    };
    w.engine = w.restarted().with_image_limits(limits);
    assert_eq!(w.engine.image_limits(), limits);
    invalid(add(&w, png(10, 10)), "over the limit of 20");
    let a = add(&w, gif(100, 100)).unwrap();
    let b = add(&w, gif(1, 1)).unwrap();
    invalid(add(&w, gif(101, 1)), "100 on a side");
    invalid(
        block_on(w.engine.send_with(&w.conv, "", &[a.id, b.id])),
        "over the limit of 1",
    );
}

#[test]
fn an_unknown_or_ended_conversation_takes_no_image() {
    let w = world();
    let unknown = ConversationId::parse(&format!("c_{:026}", 999)).unwrap();
    not_found(
        block_on(w.engine.add_attachment(&unknown, png(1, 1))),
        NotFoundReason::UnknownConversation,
    );
    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    assert!(matches!(add(&w, png(1, 1)), Err(EngineError::Ended)));
}

#[test]
fn a_send_holds_its_images_first_ties_them_and_needs_no_text() {
    let w = world();
    let a = add(&w, png(1280, 720)).unwrap();
    let b = add(&w, jpeg(10, 20)).unwrap();
    w.provider.push_text("Two images.");
    let run = block_on(
        w.engine
            .send_with(&w.conv, "  ", &[a.id.clone(), b.id.clone()]),
    )
    .unwrap()
    .into_turn()
    .unwrap();
    let user = &w.messages()[0];
    assert_eq!(user.role, Role::User);
    assert_eq!(user.blocks, vec![Block::image(&a), Block::image(&b)]);
    assert_eq!(w.conversation().title, "Image");
    for id in [&a.id, &b.id] {
        let tied = block_on(w.store.attachment(id)).unwrap().unwrap();
        assert_eq!(tied.message.as_ref(), Some(&user.id));
    }
    block_on(w.engine.drive(&run)).unwrap();

    // With text: the images, then the text; the title stays the first one.
    let c = add(&w, gif(5, 5)).unwrap();
    w.provider.push_text("Ok.");
    let run = block_on(
        w.engine
            .send_with(&w.conv, "Look", std::slice::from_ref(&c.id)),
    )
    .unwrap()
    .into_turn()
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let last_user = w
        .messages()
        .into_iter()
        .rfind(|m| m.role == Role::User)
        .unwrap();
    assert_eq!(
        last_user.blocks,
        vec![
            Block::image(&c),
            Block::Text {
                text: "Look".into()
            }
        ]
    );
    assert_eq!(w.conversation().title, "Image");
}

#[test]
fn a_send_refuses_images_unknown_elsewhere_sent_twice_or_too_many() {
    let w = world();
    invalid(block_on(w.engine.send_with(&w.conv, " ", &[])), "empty");
    let other = other_conversation(&w);
    let foreign = block_on(w.engine.add_attachment(&other, png(1, 1))).unwrap();
    invalid(
        block_on(
            w.engine
                .send_with(&w.conv, "hi", std::slice::from_ref(&foreign.id)),
        ),
        "not one of this conversation",
    );
    let unknown = AttachmentId::parse(&format!("a_{:026}", 999)).unwrap();
    invalid(
        block_on(w.engine.send_with(&w.conv, "hi", &[unknown])),
        "not one of this conversation",
    );
    let a = add(&w, png(1, 1)).unwrap();
    invalid(
        block_on(
            w.engine
                .send_with(&w.conv, "hi", &[a.id.clone(), a.id.clone()]),
        ),
        "named twice",
    );
    let nine: Vec<AttachmentId> = (0..9).map(|_| add(&w, png(1, 1)).unwrap().id).collect();
    invalid(
        block_on(w.engine.send_with(&w.conv, "hi", &nine)),
        "9 images in one message, over the limit of 8",
    );
    // A refused send saved nothing and tied nothing.
    assert!(w.messages().is_empty());
    let kept = block_on(w.store.attachment(&a.id)).unwrap().unwrap();
    assert_eq!(kept.message, None);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);

    // Eight is allowed; once sent, an image cannot be sent again.
    w.provider.push_text("Many.");
    let sent = block_on(w.engine.send_with(&w.conv, "", &nine[..8])).unwrap();
    let run = sent.into_turn().unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    invalid(
        block_on(w.engine.send_with(&w.conv, "again", &nine[..1])),
        "already sent",
    );
}

#[test]
fn only_an_unsent_image_is_removed() {
    let w = world();
    let a = add(&w, png(1, 1)).unwrap();
    let b = add(&w, png(1, 1)).unwrap();
    block_on(w.engine.remove_attachment(&a.id)).unwrap();
    assert_eq!(block_on(w.store.attachment(&a.id)).unwrap(), None);
    not_found(
        block_on(w.engine.remove_attachment(&a.id)),
        NotFoundReason::UnknownAttachment,
    );
    w.provider.push_text("Seen.");
    let sent = block_on(w.engine.send_with(&w.conv, "", std::slice::from_ref(&b.id))).unwrap();
    let run = sent.into_turn().unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert!(matches!(
        block_on(w.engine.remove_attachment(&b.id)),
        Err(EngineError::Conflict(_))
    ));
    // A send naming the removed one is refused.
    invalid(
        block_on(w.engine.send_with(&w.conv, "", &[a.id])),
        "not one of this conversation",
    );
}

#[test]
fn an_image_is_read_only_from_its_own_conversation() {
    let w = world();
    let a = add(&w, png(7, 8)).unwrap();
    let (mime, bytes) = block_on(w.engine.attachment_data(&w.conv, &a.id)).unwrap();
    assert_eq!((mime, bytes), (ImageMime::Png, png(7, 8)));
    let other = other_conversation(&w);
    not_found(
        block_on(w.engine.attachment_data(&other, &a.id)),
        NotFoundReason::UnknownAttachment,
    );
    let unknown = ConversationId::parse(&format!("c_{:026}", 999)).unwrap();
    not_found(
        block_on(w.engine.attachment_data(&unknown, &a.id)),
        NotFoundReason::UnknownConversation,
    );
}

#[test]
fn unsent_images_older_than_a_day_go_at_start_and_sent_ones_stay() {
    let w = world();
    let unsent = add(&w, png(1, 1)).unwrap();
    let sent = add(&w, png(1, 1)).unwrap();
    w.provider.push_text("Ok.");
    let run = block_on(
        w.engine
            .send_with(&w.conv, "", std::slice::from_ref(&sent.id)),
    )
    .unwrap()
    .into_turn()
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(
        block_on(w.engine.purge_unsent_attachments()).unwrap(),
        (0, 0)
    );
    w.clock.advance(UNSENT_KEPT_MS);
    let fresh = add(&w, png(1, 1)).unwrap();
    assert_eq!(
        block_on(w.engine.purge_unsent_attachments()).unwrap(),
        (1, 0)
    );
    assert_eq!(block_on(w.store.attachment(&unsent.id)).unwrap(), None);
    assert!(block_on(w.store.attachment(&sent.id)).unwrap().is_some());
    assert!(block_on(w.store.attachment(&fresh.id)).unwrap().is_some());
}

#[test]
fn a_deleted_conversation_hides_its_images_and_its_purge_removes_them() {
    let w = world();
    let a = add(&w, png(1, 1)).unwrap();
    block_on(w.engine.delete(&w.conv)).unwrap();
    not_found(
        block_on(w.engine.remove_attachment(&a.id)),
        NotFoundReason::UnknownAttachment,
    );
    block_on(w.engine.restore(&w.conv)).unwrap();
    assert!(block_on(w.engine.attachment_data(&w.conv, &a.id)).is_ok());
    block_on(w.engine.delete(&w.conv)).unwrap();
    block_on(w.engine.finish_deletions()).unwrap();
    assert_eq!(block_on(w.store.attachment(&a.id)).unwrap(), None);
}
