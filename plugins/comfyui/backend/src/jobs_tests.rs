use super::*;
use crate::api::FileRef;
use serde_json::json;

const A: &str = "0f1e2d3c-4b5a-4968-8776-655443322110";
const B: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

fn job(states: &[State]) -> Job {
    let ids = [A, B];
    Job {
        id: "rabc1234".into(),
        created: 100,
        by: By::Agent { conversation: Some("c1".into()), title: Some("Logo".into()) },
        workflow: "z-image-turbo".into(),
        workflow_name: "Z".into(),
        prompt: "a fox".into(),
        width: Some(1024),
        height: Some(1024),
        steps: Some(8),
        values: Map::new(),
        images: states.iter().enumerate().map(|(n, s)| Image { state: *s, seen: Some(100), ..Image::new(ids[n].into(), Some(n as u64)) }).collect(),
        test: false,
        revision: Some("0123456789abcdef".into()),
    }
}

fn queue(running: &[&str], pending: &[&str]) -> Queue {
    Queue { running: running.iter().map(|s| (*s).to_owned()).collect(), pending: pending.iter().map(|s| (*s).to_owned()).collect() }
}

#[test]
fn an_image_moves_from_the_queue_to_done() {
    let mut j = job(&[State::Queued]);
    let mut none = |_: &str| Look::Unread;
    assert!(j.advance(Some(&queue(&[B], &[A])), 200, &mut none));
    assert_eq!((j.images[0].state, j.images[0].ahead), (State::Queued, Some(1)));
    assert!(j.advance(Some(&queue(&[A], &[])), 300, &mut none));
    assert_eq!((j.images[0].state, j.images[0].started), (State::Running, Some(300)));
    assert!(!j.advance(Some(&queue(&[A], &[])), 400, &mut none));
    let file = FileRef { filename: "papote_00001_.png".into(), subfolder: String::new(), kind: "output".into() };
    let mut done = |_: &str| Look::Ended(Ended::Done { files: vec![file.clone()], started: Some(1_000), ended: Some(3_450) });
    assert!(j.advance(Some(&queue(&[], &[])), 500, &mut done));
    assert_eq!((j.images[0].state, j.images[0].seconds()), (State::Done, Some(2.5)));
    assert!(j.is_final());
    assert_eq!(j.image_id(0), "rabc1234-1");
}

#[test]
fn failures_cancels_and_lost_images_end() {
    let mut j = job(&[State::Running, State::Queued]);
    let mut ended = |id: &str| Look::Ended(if id == A { Ended::Failed("KSampler failed: oom".into()) } else { Ended::Cancelled });
    assert!(j.advance(Some(&queue(&[], &[])), 200, &mut ended));
    assert_eq!((j.images[0].state, j.images[1].state), (State::Failed, State::Cancelled));
    let mut empty_done = |_: &str| Look::Ended(Ended::Done { files: vec![], started: None, ended: None });
    let mut k = job(&[State::Running]);
    k.advance(Some(&queue(&[], &[])), 200, &mut empty_done);
    assert_eq!(k.images[0].error.as_deref(), Some("ComfyUI finished but saved no image"));
    let mut lost = job(&[State::Queued, State::Running]);
    let mut nothing = |_: &str| Look::Absent;
    assert!(!lost.advance(Some(&queue(&[], &[])), 100 + LOST_MS, &mut nothing));
    assert!(lost.advance(Some(&queue(&[], &[])), 101 + LOST_MS, &mut nothing));
    assert!(lost.images[0].error.as_deref().unwrap().contains("no longer knows"));
    let mut down = job(&[State::Running]);
    assert!(down.advance(None, 101 + LOST_MS, &mut nothing));
    assert!(down.images[0].error.as_deref().unwrap().contains("stopped answering"));
}

#[test]
fn a_history_not_asked_ends_nothing_and_one_not_answered_is_not_taken_for_absent() {
    // The turn's time ran out before its history was asked: it stays as it is, however long unseen.
    let mut deferred = job(&[State::Queued, State::Running]);
    deferred.images[1].sent = Some(100);
    let mut later = |_: &str| Look::Later;
    assert!(!deferred.advance(Some(&queue(&[], &[])), 101 + START_WAIT_MS, &mut later));
    assert_eq!((deferred.images[0].state, deferred.images[1].state, deferred.images[1].sent), (State::Queued, State::Running, Some(100)));
    // Asked and not answered: ComfyUI did not say it lost the image.
    let mut unread = job(&[State::Queued]);
    let mut silent = |_: &str| Look::Unread;
    assert!(!unread.advance(Some(&queue(&[], &[])), 100 + LOST_MS, &mut silent));
    assert!(unread.advance(Some(&queue(&[], &[])), 101 + LOST_MS, &mut silent));
    assert_eq!(unread.images[0].error.as_deref(), Some("ComfyUI stopped answering while it made this image"));
}

#[test]
fn an_unsent_image_whose_cancel_ran_is_cancelled_never_sent_again_and_kept_if_made() {
    let stopping = || {
        let mut j = job(&[State::Queued]);
        j.images[0].sent = Some(100);
        j.images[0].stop = true;
        j
    };
    let mut absent = |_: &str| Look::Absent;
    let mut j = stopping();
    assert!(j.advance(Some(&queue(&[], &[])), 101 + LOST_MS, &mut absent));
    assert_eq!((j.images[0].state, j.images[0].sent), (State::Cancelled, None));
    let mut silent = |_: &str| Look::Unread;
    let mut j = stopping();
    assert!(j.advance(Some(&queue(&[], &[])), 101 + START_WAIT_MS, &mut silent));
    assert_eq!((j.images[0].state, j.images[0].error.clone()), (State::Cancelled, None));
    // ComfyUI made it all the same: it is kept as made.
    let file = FileRef { filename: "papote_00002_.png".into(), subfolder: String::new(), kind: "output".into() };
    let mut made = |_: &str| Look::Ended(Ended::Done { files: vec![file.clone()], started: None, ended: None });
    let mut j = stopping();
    assert!(j.advance(Some(&queue(&[], &[])), 200, &mut made));
    assert_eq!((j.images[0].state, j.images[0].file.clone()), (State::Done, Some(file.clone())));
}

#[test]
fn an_image_sent_with_no_answer_is_sent_again_only_once_comfyui_shows_it_never_took_it() {
    let sent = || {
        let mut j = job(&[State::Queued]);
        j.images[0].sent = Some(100);
        j
    };
    let mut nothing = |_: &str| Look::Absent;
    // In the queue after all: it was taken, and is followed as any other.
    let mut taken = sent();
    assert!(taken.advance(Some(&queue(&[], &[A])), 200, &mut nothing));
    assert_eq!((taken.images[0].state, taken.images[0].sent), (State::Queued, None));
    // Neither queued nor in the history, well after: ComfyUI never took it.
    let mut lost = sent();
    assert!(!lost.advance(Some(&queue(&[], &[])), 100 + LOST_MS, &mut nothing));
    assert!(lost.advance(Some(&queue(&[], &[])), 101 + LOST_MS, &mut nothing));
    assert_eq!((lost.images[0].state, lost.images[0].sent, lost.images[0].seen), (State::Waiting, Some(100), None));
    // A history that never answers cannot tell: it waits, then ends as not known.
    let mut unknown = sent();
    let mut silent = |_: &str| Look::Unread;
    assert!(!unknown.advance(Some(&queue(&[], &[])), 100 + START_WAIT_MS, &mut silent));
    assert!(unknown.advance(Some(&queue(&[], &[])), 101 + START_WAIT_MS, &mut silent));
    assert_eq!((unknown.images[0].state, unknown.images[0].error.as_deref()), (State::Failed, Some(UNSURE)));
}

#[test]
fn a_run_is_stored_and_read_back_and_a_bad_record_is_dropped() {
    let mut j = job(&[State::Done, State::Waiting]);
    j.images[0].file = Some(FileRef { filename: "a.png".into(), subfolder: "s".into(), kind: "output".into() });
    j.images[0].dir = Some("D:\\out".into());
    j.images[1].sent = Some(150);
    j.images[1].stop = true;
    assert_eq!(Job::from_stored(&j.to_stored()), Some(j.clone()));
    let mut odd_dir = j.to_stored();
    odd_dir["images"][0]["dir"] = json!("..\\x");
    assert_eq!(Job::from_stored(&odd_dir).unwrap().images[0].dir, None);
    let person = Job { by: By::Person, ..j.clone() };
    assert_eq!(Job::from_stored(&person.to_stored()), Some(person));
    let mut bad = j.to_stored();
    bad["images"][0]["promptId"] = json!("../../x");
    assert_eq!(Job::from_stored(&bad), None);
    let mut bad_id = j.to_stored();
    bad_id["id"] = json!("R/../x");
    assert_eq!(Job::from_stored(&bad_id), None);
    let s = j.summary(500);
    assert_eq!(
        (s["final"].clone(), s["byAgent"].clone(), s["title"].clone(), s["images"][1]["state"].clone()),
        (json!(false), json!(true), json!("Logo"), json!("waiting"))
    );
}

#[test]
fn run_ids_are_short_and_checked() {
    let id = new_job_id(0xdead_beef_cafe);
    assert!(is_job_id(&id) && id.len() == 8, "{id}");
    assert_eq!(parse_run_ref(" rabc1234 "), Some(("rabc1234".into(), None)));
    assert_eq!(parse_run_ref("rabc1234-2"), Some(("rabc1234".into(), Some(1))));
    for bad in ["rabc1234-0", "rabc1234-9", "rabc1234-x", "x", "rABC1234", "r", "../r1234567"] {
        assert_eq!(parse_run_ref(bad), None, "{bad}");
    }
    for s in [State::Waiting, State::Queued, State::Running, State::Done, State::Failed, State::Cancelled] {
        assert_eq!(State::parse(s.as_str()), Some(s));
    }
    assert_eq!(State::parse("lost"), None);
}
