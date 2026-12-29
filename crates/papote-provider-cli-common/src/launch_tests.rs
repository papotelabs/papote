use super::*;
use crate::fake::{Fake, request};
use crate::shared::Config;
use papote_core::provider::ProviderErrorKind;

fn shared(data: &Path, program: Option<&Path>) -> Shared<Fake> {
    Shared::new(Config::new(program.map(Path::to_owned), data.to_owned()))
}

#[tokio::test]
async fn the_ground_has_the_runs_folder_and_the_scratch_one_unless_the_request_names_a_folder() {
    let data = tempfile::tempdir().unwrap();
    let shared = shared(data.path(), None);
    let mut asked = request();
    let ground = prepare(&shared, &asked).await.unwrap();
    assert_eq!(ground.run, asked.run.to_string());
    assert_eq!(ground.runs, data.path().join("fake-cli").join("runs"));
    assert_eq!(ground.folder, data.path().join("fake-cli").join("home"));

    let file = ground.runs.join("a.txt");
    ground
        .write_files(&asked, &[(&file, "text")], "files")
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "text");
    assert!(ground.folder.is_dir());

    let own = data.path().join("own");
    asked.working_folder = Some(own.to_string_lossy().into_owned());
    let ground = prepare(&shared, &asked).await.unwrap();
    assert_eq!(ground.folder, own);
    ground.write_files(&asked, &[], "files").await.unwrap();
    assert!(
        !own.exists(),
        "the request's folder is the person's: not made"
    );
}

#[tokio::test]
async fn a_file_that_cannot_be_written_fails_naming_the_cli_and_what() {
    let data = tempfile::tempdir().unwrap();
    let shared = shared(data.path(), None);
    let asked = request();
    let ground = prepare(&shared, &asked).await.unwrap();
    let blocked = ground.runs.join("missing").join("a.txt");
    let Err(e) = ground
        .write_files(&asked, &[(&blocked, "text")], "instructions")
        .await
    else {
        panic!("no folder, no file");
    };
    assert_eq!(e.kind, ProviderErrorKind::Unavailable);
    assert!(
        e.message
            .starts_with("Fake CLI's instructions could not be written: "),
        "{}",
        e.message
    );
}

#[tokio::test]
async fn a_process_that_does_not_start_fails_and_leaves_no_file_behind() {
    let data = tempfile::tempdir().unwrap();
    let missing = data.path().join("no-such-program");
    let shared = shared(data.path(), Some(&missing));
    let Err(e) = Fake::start(&shared, request()).await else {
        panic!("a program that does not exist does not start");
    };
    assert_eq!(e.kind, ProviderErrorKind::Unavailable);
    let left: Vec<_> = std::fs::read_dir(shared.runs_dir()).unwrap().collect();
    assert!(left.is_empty(), "the segment's files go with it: {left:?}");
    assert_eq!(shared.running.count(), 0);
}
