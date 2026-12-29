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
async fn an_append_to_nothing_staged_fails_with_the_disk_error() {
    let data = tempfile::tempdir().unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    assert!(matches!(
        staging.append(&id(5), 0, vec![1]).await,
        Err(StagingError::Io(_))
    ));
}

#[tokio::test]
async fn a_folder_is_not_a_staged_file() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    fs::create_dir(data.path().join(id(6).as_str())).unwrap();
    assert_eq!(staging.len(&id(6)).await.unwrap(), None);
    assert!(!staging.place(&id(6), work.path(), "a.txt").await.unwrap());
    // Removing a folder is a disk error, not silence.
    assert!(matches!(
        staging.remove(&id(6)).await,
        Err(StagingError::Io(_))
    ));
}

#[tokio::test]
async fn a_file_replaces_the_one_at_its_place_and_a_folder_there_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    fs::write(work.path().join("a.txt"), b"old").unwrap();
    staging.create(&id(7)).await.unwrap();
    staging.append(&id(7), 0, b"new".to_vec()).await.unwrap();
    assert!(staging.place(&id(7), work.path(), "a.txt").await.unwrap());
    assert_eq!(fs::read(work.path().join("a.txt")).unwrap(), b"new");

    fs::create_dir(work.path().join("dir")).unwrap();
    staging.create(&id(8)).await.unwrap();
    assert!(matches!(
        staging.place(&id(8), work.path(), "dir").await,
        Err(StagingError::Outside(_))
    ));
    assert_eq!(staging.len(&id(8)).await.unwrap(), Some(0));
}

#[tokio::test]
async fn a_missing_working_folder_is_a_disk_error() {
    let data = tempfile::tempdir().unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    staging.create(&id(9)).await.unwrap();
    let gone = data.path().join("nowhere");
    assert!(matches!(
        staging.place(&id(9), &gone, "a/b.txt").await,
        Err(StagingError::Io(_))
    ));
}

#[test]
fn the_cross_volume_copy_replaces_a_plain_file_and_refuses_a_link() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("from");
    fs::write(&from, b"new").unwrap();
    let to = tmp.path().join("to");
    copy_new(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"new");
    fs::write(&to, b"old and longer").unwrap();
    copy_new(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"new");
    // A hard link needs no privilege: the copy must not write through it.
    let outside = tmp.path().join("outside");
    fs::write(&outside, b"keep").unwrap();
    let planted = tmp.path().join("planted");
    fs::hard_link(&outside, &planted).unwrap();
    copy_new(&from, &planted).unwrap();
    assert_eq!(fs::read(&outside).unwrap(), b"keep");
    assert_eq!(fs::read(&planted).unwrap(), b"new");
}

#[tokio::test]
async fn a_staged_file_is_read_in_slices_and_stays() {
    let data = tempfile::tempdir().unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    assert_eq!(staging.read(&id(4), 0, 10).await.unwrap(), None);
    staging.create(&id(4)).await.unwrap();
    staging
        .append(&id(4), 0, b"hello world".to_vec())
        .await
        .unwrap();
    let hello = staging.read(&id(4), 0, 5).await.unwrap();
    assert_eq!(hello, Some(b"hello".to_vec()));
    let world = staging.read(&id(4), 6, 100).await.unwrap();
    assert_eq!(world, Some(b"world".to_vec()));
    let past = staging.read(&id(4), 99, 5).await.unwrap();
    assert_eq!(past, Some(Vec::new()));
    assert_eq!(staging.len(&id(4)).await.unwrap(), Some(11));
}

#[tokio::test]
async fn only_attachment_ids_are_listed() {
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("notes.txt"), b"x").unwrap();
    let staging = DiskFileStaging::new(data.path().to_path_buf());
    staging.create(&id(3)).await.unwrap();
    assert_eq!(staging.staged().await.unwrap(), vec![id(3)]);
}
