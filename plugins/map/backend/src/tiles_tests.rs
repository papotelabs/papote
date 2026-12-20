use super::*;
use std::cell::RefCell;
use std::fs::{self, File};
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

/// A fetch that answers a PNG of `size` bytes for any tile.
fn sized(size: usize) -> Fetch {
    Box::new(move |_url: &str| {
        let mut bytes = PNG_BYTES.to_vec();
        bytes.resize(size, 0);
        Ok(bytes)
    })
}

fn tile(dir: &Path, zoom: u8, x: u32, y: u32) -> PathBuf {
    dir.join(format!("tiles/{zoom}/{x}/{y}.png"))
}

#[test]
fn the_cache_keeps_to_its_cap_and_drops_the_tile_used_longest_ago() {
    let dir = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::with_cap(dir.path(), sized(100), 300);
    for x in 0..3 {
        assert!(tiles.get(5, x, 0, true).is_some());
    }
    assert_eq!(tiles.cached_bytes(), 300);
    // Tile 0 is used again: tile 1 is now the one used longest ago.
    assert!(tiles.get(5, 0, 0, false).is_some());
    assert!(tiles.get(5, 3, 0, true).is_some());
    assert_eq!(tiles.cached_bytes(), 300);
    assert!(tile(dir.path(), 5, 0, 0).exists());
    assert!(!tile(dir.path(), 5, 1, 0).exists());
    assert!(tile(dir.path(), 5, 2, 0).exists());
    assert!(tile(dir.path(), 5, 3, 0).exists());
}

#[test]
fn the_order_of_use_outlives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = Tiles::with_cap(dir.path(), sized(100), 1000);
    for x in 0..3 {
        assert!(first.get(6, x, 0, true).is_some());
    }
    // Their last uses, on disk, as an earlier run would have left them: tile 2 oldest, tile 0 newest.
    let now = SystemTime::now();
    for (x, ago) in [(0, 10), (1, 20), (2, 30)] {
        File::options()
            .write(true)
            .open(tile(dir.path(), 6, x, 0))
            .unwrap()
            .set_times(fs::FileTimes::new().set_accessed(now - Duration::from_secs(ago)))
            .unwrap();
    }
    // A new run, with room for three tiles, reads the folder and adds a fourth.
    let mut again = Tiles::with_cap(dir.path(), sized(100), 300);
    assert_eq!(again.cached_bytes(), 300);
    assert!(again.get(6, 3, 0, true).is_some());
    assert!(!tile(dir.path(), 6, 2, 0).exists());
    assert!(tile(dir.path(), 6, 1, 0).exists());
    assert!(tile(dir.path(), 6, 0, 0).exists());
    assert_eq!(again.cached_bytes(), 300);
}

/// Tiles `0..count` of zoom 7, of 100 bytes each, as an earlier run left them: tile 0 used
/// longest ago.
fn left_behind(dir: &Path, count: u32) {
    let now = SystemTime::now();
    for x in 0..count {
        let path = tile(dir, 7, x, 0);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = PNG_BYTES.to_vec();
        bytes.resize(100, 0);
        fs::write(&path, bytes).unwrap();
        let ago = Duration::from_secs(u64::from(count - x) * 10);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_accessed(now - ago))
            .unwrap();
    }
}

#[test]
fn a_cache_found_over_its_cap_is_cut_at_the_first_tile_used() {
    let dir = tempfile::tempdir().unwrap();
    left_behind(dir.path(), 5);
    let (fetch, asked) = fake(Err("offline".into()));
    let mut tiles = Tiles::with_cap(dir.path(), fetch, 300);
    // A fresh tile, read from the cache: nothing is written, yet the cap applies. The tile
    // drawn, though the one used longest ago on disk, is now the last used: it stays.
    assert!(tiles.get(7, 0, 0, true).is_some());
    assert!(asked.borrow().is_empty());
    let left: Vec<bool> = (0..5).map(|x| tile(dir.path(), 7, x, 0).exists()).collect();
    assert_eq!(left, [true, false, false, true, true]);
    assert_eq!(tiles.cached_bytes(), 300);
}

#[test]
fn a_cache_found_over_its_cap_is_cut_when_counted() {
    let dir = tempfile::tempdir().unwrap();
    left_behind(dir.path(), 5);
    let mut tiles = Tiles::with_cap(dir.path(), fake(Err("offline".into())).0, 200);
    assert_eq!(tiles.cached_bytes(), 200);
    assert!(!tile(dir.path(), 7, 2, 0).exists());
    assert!(tile(dir.path(), 7, 3, 0).exists());
}

#[test]
fn a_tile_larger_than_the_cap_is_still_drawn_from_the_bytes_read() {
    let dir = tempfile::tempdir().unwrap();
    left_behind(dir.path(), 1);
    let mut tiles = Tiles::with_cap(dir.path(), fake(Err("offline".into())).0, 50);
    assert_eq!(tiles.get(7, 0, 0, false).map(|b| b.len()), Some(100));
    assert!(!tile(dir.path(), 7, 0, 0).exists());
    assert_eq!(tiles.cached_bytes(), 0);
}

#[test]
fn a_tile_it_cannot_delete_stays_counted_and_the_next_one_goes() {
    let dir = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::with_cap(dir.path(), sized(100), 300);
    for x in 0..3 {
        assert!(tiles.get(5, x, 0, true).is_some());
    }
    // Tile 0, the one used longest ago, cannot be deleted: a folder stands in its place.
    let stuck = tile(dir.path(), 5, 0, 0);
    fs::remove_file(&stuck).unwrap();
    fs::create_dir(&stuck).unwrap();
    assert!(tiles.get(5, 3, 0, true).is_some());
    assert!(stuck.exists());
    assert!(!tile(dir.path(), 5, 1, 0).exists());
    assert!(tile(dir.path(), 5, 2, 0).exists());
    assert!(tile(dir.path(), 5, 3, 0).exists());
    assert_eq!(tiles.cached_bytes(), 300, "tile 0 is still counted");
    // A file again: it goes at the next tile written.
    fs::remove_dir(&stuck).unwrap();
    fs::write(&stuck, [0u8; 100]).unwrap();
    assert!(tiles.get(5, 4, 0, true).is_some());
    assert!(!stuck.exists());
    assert!(tile(dir.path(), 5, 2, 0).exists());
    assert_eq!(tiles.cached_bytes(), 300);
}

#[test]
fn a_use_keeps_the_fetch_time_for_freshness() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, asked) = fake(Ok(PNG_BYTES.to_vec()));
    let mut tiles = Tiles::new(dir.path(), fetch);
    tiles.get(2, 0, 0, true);
    let path = tile(dir.path(), 2, 0, 0);
    let old = SystemTime::now() - FRESH - Duration::from_secs(60);
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(old)
        .unwrap();
    // Offline: the stale copy is drawn and marked used, its age untouched.
    assert!(tiles.get(2, 0, 0, false).is_some());
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), old);
    // Online again: it is fetched anew.
    tiles.get(2, 0, 0, true);
    assert_eq!(asked.borrow().len(), 2);
}

#[test]
fn the_index_skips_what_is_not_a_tile() {
    let dir = tempfile::tempdir().unwrap();
    let column = dir.path().join("tiles/1/0");
    fs::create_dir_all(&column).unwrap();
    fs::write(column.join("0.png"), [0u8; 40]).unwrap();
    fs::write(column.join("1.png.tmp"), [0u8; 70]).unwrap();
    fs::create_dir_all(column.join("2.png")).unwrap();
    fs::write(dir.path().join("tiles/1/stray.txt"), "x").unwrap();
    let mut tiles = Tiles::new(dir.path(), fake(Ok(Vec::new())).0);
    assert_eq!(tiles.cached_bytes(), 40);
}

#[test]
fn the_cap_is_about_fifty_megabytes() {
    assert_eq!(CAP, 50_000_000);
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
