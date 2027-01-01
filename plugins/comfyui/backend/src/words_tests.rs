use super::*;
use crate::api::FileRef;
use crate::jobs::By;
use serde_json::Map;

fn job(states: &[State]) -> Job {
    Job {
        id: "rabc1234".into(),
        created: 0,
        by: By::Person,
        workflow: "z-image-turbo".into(),
        workflow_name: "Z-Image Turbo".into(),
        prompt: "a red fox".into(),
        width: Some(1024),
        height: Some(768),
        steps: Some(8),
        values: Map::new(),
        images: states
            .iter()
            .map(|s| Image {
                state: *s,
                started: Some(1_000),
                ended: Some(4_000),
                file: Some(FileRef { filename: "f.png".into(), subfolder: String::new(), kind: "output".into() }),
                error: (*s == State::Failed).then(|| "UNETLoader: value not in list".to_owned()),
                ..Image::new("0f1e2d3c-4b5a-4968-8776-655443322110".into(), Some(7))
            })
            .collect(),
        test: false,
        revision: None,
    }
}

#[test]
fn a_done_run_says_the_facts_and_that_the_model_cannot_see() {
    let (text, failed) = ended(&job(&[State::Done, State::Cancelled]), &|_| Some("C:\\out\\f.png".into()));
    assert!(!failed);
    assert!(text.starts_with("Made 1 image in 3 s with Z-Image Turbo (z-image-turbo)."), "{text}");
    assert!(text.contains("Image rabc1234-1: saved to C:\\out\\f.png; 1024 × 768; seed 7; 8 steps; 3 s."), "{text}");
    assert!(text.contains("Image rabc1234-2: cancelled.") && text.contains("Prompt: \"a red fox\"") && text.ends_with(BLIND), "{text}");
    let (two, _) = ended(&job(&[State::Done, State::Done]), &|_| None);
    assert!(two.starts_with("Made 2 images") && two.contains("ComfyUI's output folder"), "{two}");
}

#[test]
fn a_failure_says_what_to_do_next() {
    let (text, failed) = ended(&job(&[State::Failed]), &|_| None);
    assert!(failed && text.contains("is not installed in ComfyUI"), "{text}");
    let (text, failed) = ended(&job(&[State::Cancelled]), &|_| None);
    assert!(!failed && text.contains("was cancelled"), "{text}");
    assert!(next_step("CUDA out of memory").contains("smaller"));
    assert!(next_step("ComfyUI stopped answering").contains("comfyui__status"));
    assert!(next_step("strange").contains("Tell the person"));
}

#[test]
fn a_run_going_says_where_it_is_and_how_to_follow_it() {
    let mut j = job(&[State::Queued]);
    j.images[0].ahead = Some(2);
    let text = going(&j, 0);
    assert!(text.contains("waiting in ComfyUI's queue, 2 ahead") && text.contains("comfyui__status with run \"rabc1234\""), "{text}");
    let mut i = j.images[0].clone();
    i.ahead = Some(0);
    assert_eq!(where_is(&i, 0), "next in ComfyUI's queue");
    i.state = State::Running;
    assert_eq!(where_is(&i, 3_500), "being made for 2.5 s");
    i.state = State::Waiting;
    assert!(where_is(&i, 0).contains("start"));
}

#[test]
fn comfyuis_own_status() {
    assert!(
        comfy_status(Ok((Some("0.50.0".into()), Some((0, 0)))), false, 1)
            .starts_with("ComfyUI 0.50.0 is running on this computer. It is idle. 1 workflow is on")
    );
    assert!(comfy_status(Ok((None, Some((1, 0)))), false, 2).contains("nothing waits. 2 workflows are on"));
    assert!(comfy_status(Ok((None, Some((1, 3)))), false, 1).contains("3 more wait"));
    // A queue that did not answer is not an idle one.
    let unread = comfy_status(Ok((None, None)), false, 1);
    assert!(unread.contains("is running") && unread.contains("queue could not be read") && !unread.contains("idle"), "{unread}");
    assert!(comfy_status(Err("down".into()), true, 1).contains("is starting"));
    assert!(comfy_status(Err("down".into()), false, 1).contains("is not running"));
}
