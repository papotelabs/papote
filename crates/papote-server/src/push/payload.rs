//! A push's plaintext: the [`PushPayload`] of a bell entry as JSON, and the length its record is
//! padded to, one of a few fixed [`BUCKETS`], so the length of what travels says little of the
//! text. Without `showText` the title, body and link are not in it at all.

use super::wire::{PAYLOAD_VERSION, PushPayload};
use papote_core::notification::{Notification, NotificationKind, clip};
use papote_core::notify::NotifyAction;

/// Most characters of the title and of the body, as the shell cuts a desktop notification's.
pub const TEXT_MAX: usize = 140;

/// Most characters of the workspace's display name.
pub const NAME_MAX: usize = 64;

/// Longest link carried; a longer one is left out (the entry still opens its workspace).
pub const LINK_MAX: usize = 512;

/// The lengths a record is padded to (plaintext, delimiter and padding). The largest, with the
/// header and the tag, stays well under the 4096 bytes a push service takes.
pub const BUCKETS: [usize; 4] = [512, 1024, 2048, 3072];

/// The payload of `entry` for a browser that shows the text or not, its workspace named
/// `workspace_name`.
pub fn of_entry(
    entry: &Notification,
    show_text: bool,
    workspace_name: Option<&str>,
) -> PushPayload {
    let link = match &entry.action {
        Some(NotifyAction::Link { link, .. })
            if entry.kind == NotificationKind::Notify
                && entry.conversation.is_none()
                && entry.workspace.is_some()
                && link.len() <= LINK_MAX =>
        {
            Some(link.clone())
        }
        _ => None,
    };
    let text = |t: &str| show_text.then(|| clip(t, TEXT_MAX, true)).flatten();
    PushPayload {
        v: PAYLOAD_VERSION,
        test: false,
        id: Some(entry.id.clone()),
        kind: Some(entry.kind),
        workspace: entry.workspace.clone(),
        workspace_name: workspace_name.and_then(|n| clip(n, NAME_MAX, true)),
        conversation: entry.conversation.clone(),
        title: text(&entry.title),
        body: entry.body.as_deref().and_then(text),
        link: link.filter(|_| show_text),
    }
}

/// The payload of a test push.
pub fn test() -> PushPayload {
    PushPayload {
        v: PAYLOAD_VERSION,
        test: true,
        id: None,
        kind: None,
        workspace: None,
        workspace_name: None,
        conversation: None,
        title: None,
        body: None,
        link: None,
    }
}

/// The JSON of `payload` and the bucket it is padded to. What does not fit the largest bucket
/// is left out, least needed first: the link, the body, the title, the workspace's name.
pub fn plaintext(mut payload: PushPayload) -> Option<(Vec<u8>, usize)> {
    let largest = BUCKETS[BUCKETS.len() - 1];
    for step in 0..5 {
        match step {
            1 => payload.link = None,
            2 => payload.body = None,
            3 => payload.title = None,
            4 => payload.workspace_name = None,
            _ => {}
        }
        let json = serde_json::to_vec(&payload).ok()?;
        if json.len() < largest {
            let bucket = BUCKETS.into_iter().find(|b| json.len() < *b)?;
            return Some((json, bucket));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::ids::{ConversationId, NotificationId, WorkspaceSlug};
    use papote_core::time::Timestamp;

    fn entry(kind: NotificationKind) -> Notification {
        Notification {
            id: NotificationId::parse("n_01JD3X9A2K0000000000000000").unwrap(),
            workspace: Some(WorkspaceSlug::parse("dev").unwrap()),
            conversation: None,
            card: None,
            kind,
            title: "Deploy   finished\non prod".into(),
            body: Some("SECRET-BODY ".repeat(40)),
            action: Some(NotifyAction::Link {
                label: "Open".into(),
                link: "/w/dev?rpane=activity".into(),
            }),
            refused: None,
            secret_store_locked: false,
            program_missing: None,
            plugin_updated: None,
            at: Timestamp(1),
            read: false,
            settled: None,
        }
    }

    #[test]
    fn with_the_text_title_body_and_link_are_cut_and_carried() {
        let p = of_entry(&entry(NotificationKind::Notify), true, Some("Dev"));
        assert_eq!(p.title.as_deref(), Some("Deploy finished on prod"));
        let body = p.body.unwrap();
        assert_eq!(body.chars().count(), TEXT_MAX);
        assert!(body.ends_with('…'));
        assert_eq!(p.link.as_deref(), Some("/w/dev?rpane=activity"));
        assert_eq!(p.workspace_name.as_deref(), Some("Dev"));
    }

    #[test]
    fn without_the_text_nothing_of_it_is_in_the_bytes() {
        let p = of_entry(&entry(NotificationKind::Notify), false, Some("Dev"));
        let (json, bucket) = plaintext(p).unwrap();
        let text = String::from_utf8(json).unwrap();
        for leaked in ["Deploy", "SECRET-BODY", "rpane", "title", "body", "link"] {
            assert!(!text.contains(leaked), "{leaked} in {text}");
        }
        assert!(text.contains("\"workspaceName\":\"Dev\""));
        assert_eq!(bucket, BUCKETS[0]);
    }

    #[test]
    fn a_link_only_for_a_plugins_notify_about_no_conversation() {
        let mut about = entry(NotificationKind::Notify);
        about.conversation = Some(ConversationId::parse("c_01JD3X9A2K0000000000000000").unwrap());
        assert_eq!(of_entry(&about, true, None).link, None);
        assert_eq!(
            of_entry(&entry(NotificationKind::NeedsYou), true, None).link,
            None
        );
        let mut nowhere = entry(NotificationKind::Notify);
        nowhere.workspace = None;
        assert_eq!(of_entry(&nowhere, true, None).link, None);
    }

    #[test]
    fn lengths_fall_in_buckets_and_the_largest_is_never_passed() {
        let mut huge = entry(NotificationKind::Notify);
        // Control characters take six bytes each once escaped in JSON.
        huge.title = "\u{1}".repeat(TEXT_MAX * 4);
        huge.body = Some("\u{1}x".repeat(TEXT_MAX * 4));
        let (json, bucket) = plaintext(of_entry(&huge, true, Some(&"é".repeat(300)))).unwrap();
        assert!(json.len() < bucket && BUCKETS.contains(&bucket));
        let (json, bucket) = plaintext(test()).unwrap();
        assert_eq!(bucket, BUCKETS[0]);
        assert_eq!(String::from_utf8(json).unwrap(), r#"{"v":1,"test":true}"#);
    }
}
