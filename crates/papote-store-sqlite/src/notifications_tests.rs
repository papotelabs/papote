use super::*;
use papote_core::card::CardStatus;
use papote_core::ids::ConversationId;
use papote_core::notification::NotificationKind;
use papote_core::store::Store;
use papote_core::time::Timestamp;

fn note(n: u32, workspace: Option<&str>, at: i64) -> Notification {
    Notification {
        id: NotificationId::parse(&format!("n_{n:026}")).unwrap(),
        workspace: workspace.map(|w| WorkspaceSlug::parse(w).unwrap()),
        conversation: Some(ConversationId::parse(&format!("c_{n:026}")).unwrap()),
        card: None,
        kind: NotificationKind::TurnFinished,
        title: format!("t{n}"),
        body: None,
        action: None,
        refused: None,
        secret_store_locked: false,
        program_missing: None,
        plugin_updated: None,
        at: Timestamp(at),
        read: false,
        settled: None,
    }
}

const KEEP_ALL: NotificationRetention = NotificationRetention {
    before: Timestamp(0),
    max: 500,
};

async fn store_with(notes: &[Notification]) -> SqliteStore {
    let s = SqliteStore::open_in_memory().unwrap();
    for n in notes {
        s.insert_notification(n, KEEP_ALL).await.unwrap();
    }
    s
}

#[tokio::test]
async fn lists_newest_first_and_pages_with_before() {
    let s = store_with(&[note(1, Some("dev"), 1), note(2, None, 2), note(3, None, 3)]).await;
    let all = s.list_notifications(None, 10).await.unwrap();
    let titles: Vec<_> = all.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(titles, ["t3", "t2", "t1"]);
    assert_eq!(all[2], note(1, Some("dev"), 1));
    let older = s.list_notifications(Some(&all[1].id), 10).await.unwrap();
    assert_eq!(older, vec![note(1, Some("dev"), 1)]);
    assert_eq!(s.list_notifications(None, 1).await.unwrap().len(), 1);
}

#[tokio::test]
async fn marks_read_once_in_the_column_and_the_body() {
    let s = store_with(&[note(1, Some("dev"), 1), note(2, None, 2)]).await;
    let one = note(1, None, 1).id;
    let unknown = note(9, None, 9).id;
    let changed = s
        .mark_notifications_read(&[one.clone(), one.clone(), unknown])
        .await
        .unwrap();
    assert_eq!(changed, vec![one.clone()]);
    assert_eq!(s.notification_counts().await.unwrap().unread, 1);
    let listed = s.list_notifications(None, 10).await.unwrap();
    assert!(listed.iter().find(|n| n.id == one).unwrap().read);
    assert!(s.mark_notifications_read(&[one]).await.unwrap().is_empty());
}

#[tokio::test]
async fn mark_all_read_takes_a_workspace_or_every_one() {
    let s = store_with(&[
        note(1, Some("dev"), 1),
        note(2, Some("other"), 2),
        note(3, None, 3),
    ])
    .await;
    let dev = ReadScope {
        workspace: Some(WorkspaceSlug::parse("dev").unwrap()),
        ..ReadScope::default()
    };
    let changed = s.mark_all_notifications_read(&dev).await.unwrap();
    assert_eq!(changed, vec![note(1, None, 1).id]);
    let rest = s
        .mark_all_notifications_read(&ReadScope::default())
        .await
        .unwrap();
    assert_eq!(rest, vec![note(2, None, 2).id, note(3, None, 3).id]);
    assert_eq!(s.notification_counts().await.unwrap().unread, 0);
}

#[tokio::test]
async fn mark_all_read_takes_a_conversation_and_both_scopes_together() {
    let mut second = note(4, Some("dev"), 4);
    second.conversation = note(1, None, 1).conversation;
    let s = store_with(&[note(1, Some("dev"), 1), note(2, Some("dev"), 2), second]).await;
    let scope = |workspace: &str| ReadScope {
        workspace: Some(WorkspaceSlug::parse(workspace).unwrap()),
        conversation: note(1, None, 1).conversation,
    };
    let elsewhere = s
        .mark_all_notifications_read(&scope("other"))
        .await
        .unwrap();
    assert!(elsewhere.is_empty());
    let changed = s.mark_all_notifications_read(&scope("dev")).await.unwrap();
    assert_eq!(changed, vec![note(1, None, 1).id, note(4, None, 4).id]);
    assert_eq!(s.notification_counts().await.unwrap().unread, 1);
    let listed = s.list_notifications(None, 10).await.unwrap();
    assert!(
        listed
            .iter()
            .filter(|n| n.id != note(2, None, 2).id)
            .all(|n| n.read)
    );
    let conversation_only = ReadScope {
        conversation: note(1, None, 1).conversation,
        ..ReadScope::default()
    };
    assert!(
        s.mark_all_notifications_read(&conversation_only)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn insert_drops_the_oldest_by_age_then_by_count() {
    let s = store_with(&[note(1, None, 10), note(2, None, 20), note(3, None, 30)]).await;
    let keep = NotificationRetention {
        before: Timestamp(15),
        max: 2,
    };
    s.insert_notification(&note(4, None, 40), keep)
        .await
        .unwrap();
    let ids: Vec<_> = s.list_notifications(None, 10).await.unwrap();
    let titles: Vec<_> = ids.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(titles, ["t4", "t3"]);
}

#[tokio::test]
async fn settles_the_waiting_needs_you_of_a_card_once_and_counts_them() {
    let card = CardId::parse(&format!("k_{:026}", 7)).unwrap();
    let waiting = |n| Notification {
        kind: NotificationKind::NeedsYou,
        card: Some(card.clone()),
        ..note(n, None, i64::from(n))
    };
    let s = store_with(&[waiting(1), waiting(2), note(3, None, 3)]).await;
    s.mark_notifications_read(&[note(2, None, 2).id])
        .await
        .unwrap();
    let counts = s.notification_counts().await.unwrap();
    assert_eq!((counts.unread, counts.needs_you), (2, 1));
    let settled = NotificationSettled {
        status: CardStatus::Answered,
        at: Timestamp(9),
        summary: Some("SQLite".into()),
    };
    let changed = s.settle_notifications(&card, &settled).await.unwrap();
    assert_eq!(changed, vec![note(1, None, 1).id, note(2, None, 2).id]);
    let counts = s.notification_counts().await.unwrap();
    assert_eq!((counts.unread, counts.needs_you), (2, 0));
    let listed = s.list_notifications(None, 10).await.unwrap();
    assert_eq!(listed[2].settled, Some(settled.clone()));
    assert!(listed[1].read && listed[1].settled.is_some());
    assert_eq!(listed[0].settled, None);
    assert!(
        s.settle_notifications(&card, &settled)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_purged_conversation_takes_its_notifications() {
    let s = store_with(&[note(1, None, 1), note(2, None, 2)]).await;
    s.purge_conversation(&ConversationId::parse(&format!("c_{:026}", 1)).unwrap())
        .await
        .unwrap();
    let left = s.list_notifications(None, 10).await.unwrap();
    assert_eq!(left, vec![note(2, None, 2)]);
}

#[tokio::test]
async fn a_deleted_workspaces_entries_follow_its_conversations_out_or_go() {
    let s = SqliteStore::open_in_memory().unwrap();
    s.commit(crate::tests::records()).await.unwrap();
    let mut notice = note(2, Some("dev"), 2);
    notice.conversation = None;
    for n in [note(1, Some("dev"), 1), notice, note(3, Some("kept"), 3)] {
        s.insert_notification(&n, KEEP_ALL).await.unwrap();
    }
    let dev = WorkspaceSlug::parse("dev").unwrap();
    s.delete_workspace(&dev, Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    let left = s.list_notifications(None, 10).await.unwrap();
    assert_eq!(left, vec![note(3, Some("kept"), 3), note(1, None, 1)]);
    let scope = ReadScope {
        workspace: Some(dev),
        conversation: None,
    };
    assert!(
        s.mark_all_notifications_read(&scope)
            .await
            .unwrap()
            .is_empty(),
        "a new workspace of the same slug inherits none"
    );
}

#[tokio::test]
async fn dismisses_ids_oldest_first_passing_over_unknown_ones() {
    let s = store_with(&[note(1, None, 1), note(2, None, 2), note(3, None, 3)]).await;
    let scope = DismissScope::Ids(vec![
        note(3, None, 3).id,
        note(9, None, 9).id,
        note(1, None, 1).id,
        note(3, None, 3).id,
    ]);
    let gone = s.dismiss_notifications(&scope).await.unwrap();
    assert_eq!(gone, vec![note(1, None, 1).id, note(3, None, 3).id]);
    let left = s.list_notifications(None, 10).await.unwrap();
    assert_eq!(left, vec![note(2, None, 2)]);
    assert_eq!(s.notification_counts().await.unwrap().unread, 1);
    assert!(s.dismiss_notifications(&scope).await.unwrap().is_empty());
}

#[tokio::test]
async fn dismissing_a_conversation_takes_its_read_and_unread_entries_only() {
    let mut second = note(4, Some("dev"), 4);
    second.conversation = note(1, None, 1).conversation;
    let s = store_with(&[note(1, Some("dev"), 1), note(2, Some("dev"), 2), second]).await;
    s.mark_notifications_read(&[note(1, None, 1).id])
        .await
        .unwrap();
    let conversation = note(1, None, 1).conversation.unwrap();
    let gone = s
        .dismiss_notifications(&DismissScope::Conversation(conversation.clone()))
        .await
        .unwrap();
    assert_eq!(gone, vec![note(1, None, 1).id, note(4, None, 4).id]);
    let left = s.list_notifications(None, 10).await.unwrap();
    assert_eq!(left, vec![note(2, Some("dev"), 2)]);
    let again = DismissScope::Conversation(conversation);
    assert!(s.dismiss_notifications(&again).await.unwrap().is_empty());
}

/// 1 in `dev` (read), 2 in `ops`, 3 outside any, 4 in `dev`: the newest, raised after the
/// person saw 3.
async fn four_places() -> SqliteStore {
    let s = store_with(&[
        note(1, Some("dev"), 1),
        note(2, Some("ops"), 2),
        note(3, None, 3),
        note(4, Some("dev"), 4),
    ])
    .await;
    s.mark_notifications_read(&[note(1, None, 1).id])
        .await
        .unwrap();
    s
}

fn through(n: u32, place: DismissPlace) -> DismissScope {
    DismissScope::Through {
        through: note(n, None, 0).id,
        place,
    }
}

fn ids(of: &[u32]) -> Vec<NotificationId> {
    of.iter().map(|&n| note(n, None, 0).id).collect()
}

async fn left(s: &SqliteStore) -> Vec<NotificationId> {
    let mut left: Vec<_> = (s.list_notifications(None, 10).await.unwrap())
        .into_iter()
        .map(|n| n.id)
        .collect();
    left.reverse();
    left
}

#[tokio::test]
async fn dismissing_through_an_entry_takes_every_older_one_and_no_newer() {
    let s = four_places().await;
    let gone = s
        .dismiss_notifications(&through(3, DismissPlace::Everywhere))
        .await
        .unwrap();
    assert_eq!(gone, ids(&[1, 2, 3]));
    assert_eq!(left(&s).await, ids(&[4]));
    assert_eq!(s.notification_counts().await.unwrap().unread, 1);
}

#[tokio::test]
async fn dismissing_through_an_entry_keeps_to_one_workspace_or_to_none() {
    let s = four_places().await;
    let dev = DismissPlace::Workspace(WorkspaceSlug::parse("dev").unwrap());
    let gone = s.dismiss_notifications(&through(3, dev)).await.unwrap();
    assert_eq!(gone, ids(&[1]));
    let outside = through(4, DismissPlace::OutsideWorkspaces);
    assert_eq!(s.dismiss_notifications(&outside).await.unwrap(), ids(&[3]));
    assert_eq!(left(&s).await, ids(&[2, 4]));
}

#[tokio::test]
async fn dismissing_through_an_entry_already_gone_takes_the_older_ones() {
    let s = four_places().await;
    let two = DismissScope::Ids(ids(&[2]));
    s.dismiss_notifications(&two).await.unwrap();
    let gone = s
        .dismiss_notifications(&through(2, DismissPlace::Everywhere))
        .await
        .unwrap();
    assert_eq!(gone, ids(&[1]));
    assert_eq!(left(&s).await, ids(&[3, 4]));
}

#[tokio::test]
async fn dismissing_through_the_newest_clears_a_full_bell() {
    let full: Vec<_> = (1..=500)
        .map(|n| note(n, Some("dev"), i64::from(n)))
        .collect();
    let s = store_with(&full).await;
    let gone = s
        .dismiss_notifications(&through(500, DismissPlace::Everywhere))
        .await
        .unwrap();
    assert_eq!(gone.len(), 500);
    assert_eq!(gone.first(), Some(&full[0].id));
    assert!(left(&s).await.is_empty());
}
