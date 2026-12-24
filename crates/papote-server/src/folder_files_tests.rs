//! The disk reader of `papote.show_file`: a file inside the folder is read; a folder, a missing
//! file, a file over the limit and a link that leaves the folder are refused.

use super::*;

async fn read(folder: &Path, relative: &str, max: u64) -> Result<Vec<u8>, FolderReadError> {
    DiskFolderFiles.read(folder, relative, max).await
}

#[tokio::test]
async fn a_file_inside_the_folder_is_read_and_the_rest_is_refused() {
    let work = tempfile::tempdir().unwrap();
    fs::create_dir_all(work.path().join("shots")).unwrap();
    fs::write(work.path().join("shots/a.txt"), b"hello").unwrap();
    assert_eq!(
        read(work.path(), "shots/a.txt", 100).await.unwrap(),
        b"hello"
    );
    assert_eq!(
        read(work.path(), "shots", 100).await,
        Err(FolderReadError::NotAFile)
    );
    assert_eq!(
        read(work.path(), "shots/none.txt", 100).await,
        Err(FolderReadError::Missing)
    );
    assert_eq!(
        read(work.path(), "shots/a.txt", 4).await,
        Err(FolderReadError::TooBig { size: 5, max: 4 })
    );
}

#[tokio::test]
async fn a_link_that_leaves_the_folder_is_refused() {
    let work = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("secret.txt"), b"nope").unwrap();
    let link = work.path().join("out");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(elsewhere.path(), &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(elsewhere.path(), &link);
    if made.is_err() {
        // Windows without the right to make links: nothing to check here.
        return;
    }
    assert_eq!(
        read(work.path(), "out/secret.txt", 100).await,
        Err(FolderReadError::Outside)
    );
}
