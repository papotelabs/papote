use super::*;
use crate::workspace_target::tests::{link, workspace};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{BROWSER_RECORD_START, BROWSER_RECORD_STOP, Recorded};
use serde_json::json;

fn agent() -> PageOwner {
    PageOwner::Conversation(
        ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G1").expect("a conversation id"),
    )
}

fn start(path: &str) -> BrowserRequest {
    BrowserRequest::parse(BROWSER_RECORD_START, &json!({ "path": path })).expect("a request")
}

#[test]
fn the_path_becomes_the_absolute_file_and_its_folders_exist() {
    let (_keep, folder) = workspace();
    let mut request = start("qa/runs/1/login.webm");
    let kept = prepare(Some(folder.clone()), &agent(), &mut request).expect("allowed");
    assert_eq!(kept, Some(folder.clone()));
    let BrowserRequest::RecordStart(params) = request else {
        panic!("still a record_start");
    };
    let target = folder
        .canonicalize()
        .expect("folder")
        .join("qa/runs/1/login.webm");
    assert_eq!(PathBuf::from(&params.path), target);
    assert!(target.parent().expect("parent").is_dir());
    assert!(!target.exists(), "nothing is written yet");
}

#[test]
fn other_requests_are_left_alone_and_a_stop_only_names_the_folder() {
    let (_keep, folder) = workspace();
    let mut status = BrowserRequest::Status;
    assert_eq!(
        prepare(Some(folder.clone()), &agent(), &mut status),
        Ok(None)
    );
    let mut stop = BrowserRequest::parse(BROWSER_RECORD_STOP, &json!({})).expect("a stop");
    assert_eq!(
        prepare(Some(folder.clone()), &agent(), &mut stop),
        Ok(Some(folder))
    );
    assert_eq!(stop, BrowserRequest::RecordStop);
}

#[test]
fn the_persons_page_and_a_workspace_without_a_folder_are_refused() {
    let (_keep, folder) = workspace();
    let why = prepare(Some(folder), &PageOwner::Person, &mut start("a.webm"))
        .expect_err("the person's page");
    assert_eq!(why.0, REFUSED);
    assert!(why.1.contains("not the person's"), "{}", why.1);
    let why = prepare(None, &agent(), &mut start("a.webm")).expect_err("no folder");
    assert!(
        why.1.contains("needs a workspace with a folder"),
        "{}",
        why.1
    );
}

#[test]
fn a_way_that_leads_outside_is_refused_before_any_folder_is_made() {
    let (keep, folder) = workspace();
    let outside = keep.path().join("outside");
    std::fs::create_dir(&outside).expect("outside folder");
    link(&folder.join("out"), &outside);
    let why = prepare(Some(folder), &agent(), &mut start("out/sub/x.webm")).expect_err("escapes");
    assert_eq!(why.0, REFUSED);
    assert!(why.1.contains("path leads outside"), "{}", why.1);
    assert!(!outside.join("sub").exists());
}

#[test]
fn a_failure_names_the_running_file_relative_to_the_workspace() {
    let (_keep, folder) = workspace();
    let root = folder.canonicalize().expect("folder");
    let file = root.join("qa").join("a.webm");
    let said = format!(
        "this page is already recording to {}: call record_stop",
        file.display()
    );
    let (code, why) = relativize_failure(Some(&folder), (REFUSED, said.clone()));
    assert_eq!(code, REFUSED);
    assert_eq!(
        why,
        "this page is already recording to qa/a.webm: call record_stop"
    );
    assert_eq!(relativize_failure(None, (REFUSED, said.clone())).1, said);
    assert_eq!(
        relativize_failure(Some(&folder), (REFUSED, "no page".into())).1,
        "no page"
    );
}

#[test]
fn an_answer_names_its_file_relative_to_the_workspace() {
    let (_keep, folder) = workspace();
    let file = folder
        .canonicalize()
        .expect("folder")
        .join("qa")
        .join("a.webm");
    let mut answer: BrowserAnswer = BrowserAnswer::Recorded(Recorded {
        path: file.to_string_lossy().into_owned(),
        duration_ms: 1,
        bytes: 2,
        frames: 3,
        stopped_by: papote_core::plugin::browser::StoppedBy::Request,
    });
    relativize(&folder, &mut answer);
    let BrowserAnswer::Recorded(recorded) = answer else {
        panic!("still recorded");
    };
    assert_eq!(recorded.path, "qa/a.webm");
}
