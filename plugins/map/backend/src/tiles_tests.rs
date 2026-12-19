use super::*;
use std::cell::RefCell;
use std::fs::File;
use std::rc::Rc;

const PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1a\nrest";

/// A fetch that answers `answer` and records each URL asked.
fn fake(answer: Result<Vec<u8>, String>) -> (Fetch, Rc<RefCell<Vec<String>>>) {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&asked);
    let fetch: Fetch = Box::new(move |url: &str| {
        seen.borrow_mut().push(url.to_owned());
        answer.clone()
    });
    (fetch, asked)
}

#[test]
fn names_tiles_on_the_openstreetmap_server() {
    assert_eq!(url(5, 16, 11), "https://tile.openstreetmap.org/5/16/11.png");
}

#[test]
fn fetches_once_then_reads_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, asked) = fake(Ok(PNG_BYTES.to_vec()));
    let mut tiles = Tiles::new(dir.path(), fetch);
    assert_eq!(tiles.get(3, 4, 2, true).as_deref(), Some(PNG_BYTES));
    assert_eq!(tiles.get(3, 4, 2, true).as_deref(), Some(PNG_BYTES));
    assert_eq!(asked.borrow().len(), 1);
    assert!(dir.path().join("tiles/3/4/2.png").exists());
    assert!(!dir.path().join("tiles/3/4/2.png.tmp").exists());
}

#[test]
fn offline_with_no_copy_is_none_and_fetches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, asked) = fake(Ok(PNG_BYTES.to_vec()));
    let mut tiles = Tiles::new(dir.path(), fetch);
    assert_eq!(tiles.get(1, 0, 0, false), None);
    assert!(asked.borrow().is_empty());
}

#[test]
fn neither_draws_nor_keeps_what_is_not_a_png() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, _) = fake(Ok(b"<html>429</html>".to_vec()));
    let mut tiles = Tiles::new(dir.path(), fetch);
    assert_eq!(tiles.get(1, 0, 0, true), None);
    assert!(!dir.path().join("tiles/1/0/0.png").exists());
}

#[test]
fn a_stale_copy_is_fetched_again_and_drawn_when_the_network_fails() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiles/2/1/1.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, PNG_BYTES).unwrap();
    let old = SystemTime::now() - FRESH - Duration::from_secs(60);
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(old)
        .unwrap();

    let (fetch, asked) = fake(Err("offline".into()));
    let mut tiles = Tiles::new(dir.path(), fetch);
    assert_eq!(tiles.get(2, 1, 1, true).as_deref(), Some(PNG_BYTES));
    assert_eq!(asked.borrow().len(), 1);

    let newer = b"\x89PNG\r\n\x1a\nnewer".to_vec();
    let (fetch, _) = fake(Ok(newer.clone()));
    let mut tiles = Tiles::new(dir.path(), fetch);
    assert_eq!(tiles.get(2, 1, 1, true), Some(newer.clone()));
    assert_eq!(std::fs::read(&path).unwrap(), newer);
}

#[test]
fn a_cache_it_cannot_write_still_draws_the_tile() {
    let dir = tempfile::tempdir().unwrap();
    // `tiles` is a file: no folder can be made under it.
    std::fs::write(dir.path().join("tiles"), "in the way").unwrap();
    let (fetch, _) = fake(Ok(PNG_BYTES.to_vec()));
    let mut tiles = Tiles::new(dir.path(), fetch);
    assert_eq!(tiles.get(0, 0, 0, true).as_deref(), Some(PNG_BYTES));
}
