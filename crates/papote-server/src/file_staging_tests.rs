//! The disk staging: parts appended in order, a file moved into the working folder and gone
//! from the staging folder, nothing written outside the working folder.

use super::*;

fn id(n: u32) -> AttachmentId {
    AttachmentId::parse(&format!("a_{n:026}")).unwrap()
}

#[tokio::test]
async fn parts_are_appended_in_order_and_the_file_is_moved_into_place() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let staging = DiskFileStaging::new(data.path().join("staged-files"));
    assert_eq!(staging.staged().await.unwrap(), Vec::<AttachmentId>::new());
    staging.create(&id(1)).await.unwrap();
    assert_eq!(
        staging.append(&id(1), 0, b"hello ".to_vec()).await.unwrap(),
        6
    );
    assert_eq!(
        staging.append(&id(1), 2, b"x".to_vec()).await,
        Err(StagingError::WrongOffset {
            offset: 2,
            received: 6
        })
    );
    assert_eq!(
        staging.append(&id(1), 6, b"world".to_vec()).await.unwrap(),
        11
    );
    assert_eq!(staging.len(&id(1)).await.unwrap(), Some(11));
    assert_eq!(staging.staged().await.unwrap(), vec![id(1)]);

    let relative = ".papote/attachments/c_1/hello.txt";
    assert!(staging.place(&id(1), work.path(), relative).await.unwrap());
    let placed = work.path().join(".papote/attachments/c_1/hello.txt");
    assert_eq!(fs::read(&placed).unwrap(), b"hello world");
    assert_eq!(staging.len(&id(1)).await.unwrap(), None);
    assert!(staging.staged().await.unwrap().is_empty());
    // Placed already: nothing to do.
    assert!(!staging.place(&id(1), work.path(), relative).await.unwrap());
}

#[tokio::test]
async fn a_place_outside_the_working_folder_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    staging.create(&id(2)).await.unwrap();
    for bad in [
        "../escape.txt",
        "/abs.txt",
        "a/../../b.txt",
        "C:/x.txt",
        "a\\..\\b",
    ] {
        assert!(
            matches!(
                staging.place(&id(2), work.path(), bad).await,
                Err(StagingError::Outside(_))
            ),
            "{bad}"
        );
    }
    // Still staged, and nothing written beside the working folder.
    assert_eq!(staging.len(&id(2)).await.unwrap(), Some(0));
    let parent = work.path().parent().unwrap();
    assert!(!parent.join("escape.txt").exists());
    staging.remove(&id(2)).await.unwrap();
    staging.remove(&id(2)).await.unwrap();
    assert_eq!(staging.len(&id(2)).await.unwrap(), None);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_out_of_the_working_folder_makes_nothing_outside() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), work.path().join(".papote")).unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    staging.create(&id(4)).await.unwrap();
    let placed = staging
        .place(&id(4), work.path(), ".papote/attachments/c_1/a.txt")
        .await;
    assert!(
        matches!(placed, Err(StagingError::Outside(_))),
        "{placed:?}"
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    assert_eq!(staging.len(&id(4)).await.unwrap(), Some(0));
}

#[tokio::test]
async fn only_attachment_ids_are_listed() {
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("notes.txt"), b"x").unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    staging.create(&id(3)).await.unwrap();
    assert_eq!(staging.staged().await.unwrap(), vec![id(3)]);
}
