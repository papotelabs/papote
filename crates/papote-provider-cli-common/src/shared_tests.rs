use super::*;
use crate::fake::Fake;
use papote_core::ids::ConversationId;

#[test]
fn the_segment_files_of_a_cli_are_under_its_own_folder() {
    let shared = Shared::<Fake>::new(Config::new(None, PathBuf::from("data")));
    let expected = PathBuf::from("data").join("fake-cli").join("runs");
    assert_eq!(shared.runs_dir(), expected);
    assert_eq!(runs_dir(Path::new("data"), "fake-cli"), expected);
}

#[tokio::test]
async fn a_sweep_removes_the_files_a_crash_left_and_spares_a_running_segments() {
    let data = tempfile::tempdir().unwrap();
    let runs = runs_dir(data.path(), Fake::ID);
    std::fs::create_dir_all(&runs).unwrap();
    for name in [
        "r_live.settings.json",
        "r_live.system.md",
        "r_dead.system.md",
    ] {
        std::fs::write(runs.join(name), "x").unwrap();
    }
    let ids = papote_core::fakes::CountingIds::default();
    let running = Arc::new(Running::default());
    let _tree = running.add_run(ConversationId::generate(&ids), "r_live");
    sweep(&runs, |name| running.owns_file(name)).await;
    assert!(runs.join("r_live.settings.json").exists());
    assert!(runs.join("r_live.system.md").exists());
    assert!(!runs.join("r_dead.system.md").exists());
}

#[tokio::test]
async fn sweeping_a_folder_never_made_is_nothing_to_do() {
    let data = tempfile::tempdir().unwrap();
    let shared = Shared::<Fake>::new(Config::new(None, data.path().to_owned()));
    shared.sweep_once().await;
    assert!(!shared.runs_dir().exists());
}

#[tokio::test]
async fn the_endpoint_starts_once_and_is_then_the_same() {
    let shared = Shared::<Fake>::new(Config::new(None, PathBuf::from("data")));
    let first = shared.endpoint().await.unwrap();
    let again = shared.endpoint().await.unwrap();
    assert!(Arc::ptr_eq(&first, &again));
    assert_ne!(first.port(), 0);
}
