use super::*;

fn conv(n: u32) -> ConversationId {
    ConversationId::parse(&format!("c_{n:026}")).unwrap()
}

/// A folder holding what `claude` leaves there: a copy of an image.
fn fill(dir: &Path) {
    let images = dir
        .join("claude")
        .join("hash")
        .join("session")
        .join("images");
    std::fs::create_dir_all(&images).unwrap();
    std::fs::write(images.join("1.png"), b"png").unwrap();
}

#[test]
fn each_conversation_has_its_folder_under_the_data_folder() {
    let data = Path::new("data");
    assert_eq!(
        folder(data, &conv(7)),
        data.join("claude-code")
            .join("tmp")
            .join("c_00000000000000000000000007")
    );
}

#[tokio::test]
async fn a_purge_removes_the_conversations_folder_and_only_it() {
    let data = tempfile::tempdir().unwrap();
    fill(&folder(data.path(), &conv(1)));
    fill(&folder(data.path(), &conv(2)));

    remove(data.path(), &conv(1)).await.unwrap();
    assert!(!folder(data.path(), &conv(1)).exists());
    assert!(folder(data.path(), &conv(2)).exists());
    // A conversation that never ran on Claude Code has nothing to remove.
    remove(data.path(), &conv(3)).await.unwrap();
}

#[tokio::test]
async fn the_sweep_removes_the_folders_of_conversations_gone() {
    let data = tempfile::tempdir().unwrap();
    for n in 1..=3 {
        fill(&folder(data.path(), &conv(n)));
    }
    let stray = root(data.path()).join("not-a-conversation");
    std::fs::create_dir_all(&stray).unwrap();

    let live = HashSet::from([conv(2)]);
    let swept = sweep(data.path(), &live).await;
    assert_eq!(swept.removed, 2);
    assert!(swept.failed.is_empty(), "{:?}", swept.failed);
    assert!(!folder(data.path(), &conv(1)).exists());
    assert!(folder(data.path(), &conv(2)).exists());
    assert!(!folder(data.path(), &conv(3)).exists());
    assert!(
        stray.exists(),
        "only conversation folders are Papote's to sweep"
    );
}

#[tokio::test]
async fn nothing_to_sweep_before_the_first_image() {
    let data = tempfile::tempdir().unwrap();
    let swept = sweep(data.path(), &HashSet::new()).await;
    assert_eq!(swept.removed, 0);
    assert!(swept.failed.is_empty());
}

/// A file a process holds without sharing deletion, as a running `claude` may: the removal
/// fails, the sweep says so without stopping, and the next sweep, once it is let go, removes it.
#[cfg(windows)]
#[tokio::test]
async fn a_locked_folder_is_reported_and_removed_at_the_next_sweep() {
    use std::os::windows::fs::OpenOptionsExt;
    let data = tempfile::tempdir().unwrap();
    let locked = folder(data.path(), &conv(1));
    fill(&locked);
    fill(&folder(data.path(), &conv(2)));
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(locked.join("claude/hash/session/images/1.png"))
        .unwrap();

    assert!(remove(data.path(), &conv(1)).await.is_err());
    let swept = sweep(data.path(), &HashSet::new()).await;
    assert_eq!(swept.removed, 1, "the other folder is still removed");
    assert_eq!(swept.failed.len(), 1);
    assert_eq!(swept.failed[0].0, locked);

    drop(held);
    let swept = sweep(data.path(), &HashSet::new()).await;
    assert_eq!(swept.removed, 1);
    assert!(!locked.exists());
}
