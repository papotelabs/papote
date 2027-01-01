use crate::generate::Stopped;
use crate::jobs::{LOST_MS, START_WAIT_MS, State, UNSURE};
use crate::plugin::{PUMP_BUDGET_MS, QUICK};
use crate::store::{FULL, MAX_JOBS};
use crate::testing::{Fake, job};
use papote_plugin_sdk::outbox::TimerChange;
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::json;

/// Far enough: no turn here asks ComfyUI past it.
const LATER: u64 = u64::MAX;

#[test]
fn the_pump_runs_while_a_run_is_going_and_stops_after() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" } });
    let mut out = Outbox::default();
    p.call_tool(ToolCall::parse(&params), &mut out).unwrap();
    assert_eq!(out.take_timers(), vec![TimerChange::Every { id: "pump".into(), every_ms: 1000 }]);
    let id = fake.w().queued()[0].clone();
    fake.w().done(&id, "a.png");
    let mut tick = Outbox::default();
    p.timer("pump", &mut tick);
    assert!(tick.messages().iter().any(|m| m.contains("view.event") && m.contains("\"done\"")));
    assert_eq!(tick.take_timers(), vec![TimerChange::Stop { id: "pump".into() }]);
    p.timer("other", &mut Outbox::default());
}

#[test]
fn runs_and_settings_outlive_the_component() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" } });
    p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    let again = fake.plugin();
    assert_eq!(again.jobs.len(), 1);
    assert_eq!(again.jobs[0].prompt, "a fox");
    assert_eq!(again.config.comfy_dir.as_deref(), Some("C:\\Comfy\\ComfyUI"));
    assert_eq!(again.workflows[0].id, "z-image-turbo");
}

#[test]
fn an_image_lost_while_comfyui_starts_fails_after_three_minutes() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    let image = p.new_image(true, Some(3));
    p.jobs.push(job("rabc1234", &wf, None, fake.w().now, vec![image]));
    assert!(p.pump_once(LATER).is_empty());
    fake.w().now += START_WAIT_MS + 1;
    let changed = p.pump_once(LATER);
    assert_eq!(changed[0]["images"][0]["state"], "failed");
    assert!(changed[0]["images"][0]["error"].as_str().unwrap().contains("3 minutes"));
}

#[test]
fn a_run_of_a_removed_workflow_fails_when_queued() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let image = p.new_image(false, None);
    assert_eq!(image.seed, None);
    let mut gone = p.workflows[0].clone();
    gone.id = "gone".into();
    p.jobs.push(job("rabc1234", &gone, None, 0, vec![image]));
    p.submit(0, 0);
    assert_eq!(p.jobs[0].images[0].error.as_deref(), Some("the workflow gone was removed"));
    fake.w().prompt_answer = Some((500, json!({})));
    p.jobs[0].workflow = "z-image-turbo".into();
    p.jobs[0].images[0].state = State::Waiting;
    p.submit(0, 0);
    assert_eq!(p.jobs[0].images[0].error.as_deref(), Some("ComfyUI answered HTTP 500 to the new prompt"));
}

#[test]
fn a_prompt_whose_answer_was_lost_is_never_sent_twice_and_its_cancel_asks_comfyui() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    let image = p.new_image(true, Some(1));
    let prompt = image.prompt_id.clone();
    p.jobs.push(job("rabc1234", &wf, Some("c1"), fake.w().now, vec![image]));
    // ComfyUI queued it, but its answer never came back.
    fake.w().prompt_fails = Some(true);
    p.submit(0, 0);
    assert_eq!((p.jobs[0].images[0].state, p.jobs[0].images[0].sent.is_some()), (State::Queued, true));
    fake.w().prompt_fails = None;
    for _ in 0..3 {
        fake.w().now += LOST_MS;
        p.pump_once(LATER);
    }
    assert_eq!(fake.w().queued(), vec![prompt.clone()], "sent once: ComfyUI's queue shows it");
    assert_eq!(p.jobs[0].images[0].sent, None);
    // Stopping it asks ComfyUI, by its id.
    assert_eq!(p.cancel_job("rabc1234", LATER), Ok(Stopped { stopped: 1, unsure: 0 }));
    assert!(fake.w().posts.iter().any(|(u, _)| u.ends_with(&format!("/api/jobs/{prompt}/cancel"))));
    assert!(fake.w().pending.is_empty());
}

#[test]
fn a_prompt_comfyui_never_took_is_sent_again_within_three_minutes_of_the_first_try() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    let start = fake.w().now;
    for id in ["rabc1234", "rabc5678"] {
        let image = p.new_image(true, Some(1));
        p.jobs.push(job(id, &wf, Some("c1"), start, vec![image]));
    }
    let stopped = p.jobs[1].images[0].prompt_id.clone();
    // ComfyUI answers its stats, yet no prompt gets through.
    fake.w().prompt_fails = Some(false);
    p.submit(0, 0);
    p.submit(1, 0);
    // A cancel meanwhile: ComfyUI holds it nowhere, and it is never sent again.
    assert_eq!(p.cancel_job("rabc5678", LATER), Ok(Stopped { stopped: 1, unsure: 0 }));
    assert_eq!(p.jobs[1].images[0].state, State::Cancelled);
    while p.jobs[0].images[0].state != State::Failed {
        fake.w().now += 1_000;
        p.pump_once(LATER);
        assert!(fake.w().now - start <= START_WAIT_MS + LOST_MS + 2_000, "the tries end");
    }
    let queued = fake.w().queued();
    assert_eq!(queued.iter().filter(|q| **q == stopped).count(), 1);
    let tries = queued.len() - 1;
    assert!((2..=12).contains(&tries), "sent again after each wait, not each second: {tries}");
    assert_eq!(p.jobs[0].images[0].error.as_deref(), Some(UNSURE));
}

#[test]
fn an_image_comfyui_had_gets_a_fresh_while_after_the_component_restarts() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" } });
    p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    let id = fake.w().queued()[0].clone();
    fake.w().pending.clear();
    fake.w().running.push(id);
    // Seen running for a minute; only the first sighting was saved.
    for _ in 0..60 {
        fake.w().now += 1_000;
        p.pump_once(LATER);
    }
    let mut again = fake.plugin();
    fake.w().queue_error = true;
    fake.w().now += 1_000;
    again.pump_once(LATER);
    assert_eq!(again.jobs[0].images[0].state, State::Running, "one queue that does not answer is no lost image");
}

#[test]
fn a_new_run_takes_the_place_of_one_that_ended_and_never_of_one_going() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    for n in 0..MAX_JOBS {
        let image = p.new_image(true, Some(1));
        p.jobs.push(job(&format!("rold{n:04}"), &wf, Some("c0"), 0, vec![image]));
    }
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" }, "_meta": { "papote/conversation": { "id": "c1" } } });
    // A hundred going: refused before ComfyUI is asked anything.
    assert_eq!(p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).err().as_deref(), Some(FULL));
    let test = p.handle("workflows.test", &crate::testing::person(json!({ "id": "z-image-turbo" })), &mut Outbox::default());
    assert_eq!(test.unwrap_err().message, FULL);
    assert!(fake.w().gets.is_empty() && fake.w().posts.is_empty());
    assert_eq!(p.jobs.len(), MAX_JOBS);
    // Two ended: each new run takes the place of the oldest of them, and keeps its own.
    for n in 0..2 {
        p.jobs[n * 5].images[0].state = State::Done;
    }
    let r = p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    let id = r.card.unwrap().data["job"].as_str().unwrap().to_owned();
    assert_eq!((p.jobs.len(), p.jobs.last().map(|j| j.id.clone())), (MAX_JOBS, Some(id)));
    assert!(p.job_index("rold0000").is_none() && p.job_index("rold0005").is_some());
    fake.w().prompt_answer = Some((400, json!({ "error": { "message": "no" } })));
    let test = p.handle("workflows.test", &crate::testing::person(json!({ "id": "z-image-turbo" })), &mut Outbox::default()).unwrap();
    assert_eq!((test["test"].clone(), test["final"].clone()), (json!(true), json!(true)));
    assert_eq!(p.jobs.last().unwrap().id, test["id"].as_str().unwrap());
    assert!(p.job_index("rold0005").is_none() && p.jobs.len() == MAX_JOBS);
}

#[test]
fn a_turn_out_of_time_asks_nothing_and_ends_nothing() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    let now = fake.w().now;
    // A run waiting since long ago, and an image ComfyUI has not shown for long.
    let waiting = p.new_image(true, Some(1));
    p.jobs.push(job("rabc1234", &wf, None, now - START_WAIT_MS - 1, vec![waiting]));
    let mut queued = p.new_image(true, Some(2));
    queued.state = State::Queued;
    queued.seen = Some(now - LOST_MS - 1);
    p.jobs.push(job("rabc5678", &wf, None, now, vec![queued]));
    assert!(p.pump_once(now).is_empty(), "not asked is neither down nor lost");
    assert!(fake.w().gets.is_empty() && fake.w().posts.is_empty());
    assert_eq!((p.jobs[0].images[0].state, p.jobs[1].images[0].state), (State::Waiting, State::Queued));
}

#[test]
fn images_made_while_the_history_is_slow_all_end_done_over_the_turns() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    let now = fake.w().now;
    for n in 0..6u64 {
        let mut image = p.new_image(true, Some(n));
        image.state = State::Running;
        image.seen = Some(now - LOST_MS - 1);
        fake.w().done(&image.prompt_id, &format!("p{n}.png"));
        p.jobs.push(job(&format!("rabc000{n}"), &wf, None, now, vec![image]));
    }
    // Each history answer takes a request's whole time: three fit in a turn, the fourth is cut short.
    fake.w().history_ms = QUICK.as_millis() as u64;
    let deadline = fake.w().now + PUMP_BUDGET_MS;
    assert_eq!(p.pump_once(deadline).len(), 3);
    let deadline = fake.w().now + PUMP_BUDGET_MS;
    assert_eq!(p.pump_once(deadline).len(), 3);
    assert!(p.jobs.iter().all(|j| j.images[0].state == State::Done));
}

#[test]
fn an_image_made_when_no_time_is_left_to_ask_the_folder_keeps_none_guessed() {
    let fake = Fake::up();
    fake.w().stats["system"]["argv"] = json!(["main.py", "--output-directory=D:\\made"]);
    fake.w().view = Some((200, b"\x89PNG\r\n\x1a\nrest".to_vec()));
    let mut p = fake.plugin();
    p.config.comfy_dir = Some("C:\\Comfy\\ComfyUI".into());
    let wf = p.workflows[0].clone();
    let mut image = p.new_image(true, Some(1));
    image.state = State::Running;
    image.seen = Some(fake.w().now);
    fake.w().done(&image.prompt_id, "a.png");
    p.jobs.push(job("rabc1234", &wf, None, fake.w().now, vec![image]));
    // The history answers at the turn's last moment: ComfyUI's folder is not asked after.
    fake.w().history_ms = 3_000;
    let deadline = fake.w().now + 3_000;
    p.pump_once(deadline);
    assert_eq!((p.jobs[0].images[0].state, p.jobs[0].images[0].dir.clone()), (State::Done, None));
    assert!(p.handle("image.source", &json!({ "id": "rabc1234-1" }), &mut Outbox::default()).is_ok());
}

#[test]
fn a_cancel_of_a_prompt_whose_answer_was_lost_reads_how_it_ended() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    for id in ["rabc1234", "rabc5678"] {
        let image = p.new_image(true, Some(1));
        p.jobs.push(job(id, &wf, Some("c1"), fake.w().now, vec![image]));
    }
    // Both queued with no answer back, and not in sight since.
    fake.w().prompt_fails = Some(true);
    fake.w().hide_queued = true;
    p.submit(0, 0);
    p.submit(1, 0);
    fake.w().prompt_fails = None;
    // The first was made before the cancel: kept as made, not stopped.
    let made = p.jobs[0].images[0].prompt_id.clone();
    fake.w().done(&made, "a.png");
    assert_eq!(p.cancel_job("rabc1234", LATER), Ok(Stopped::default()));
    let first = &p.jobs[0].images[0];
    assert_eq!((first.state, first.file.as_ref().map(|f| f.filename.as_str())), (State::Done, Some("a.png")));
    // The second: its history does not answer, so whether ComfyUI holds it is not known.
    fake.w().history_ms = 5_000;
    let params = json!({ "name": "cancel", "arguments": { "run": "rabc5678" }, "_meta": { "papote/conversation": { "id": "c1" } } });
    let r = p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    assert!(r.text.starts_with("ComfyUI could not say whether it still holds 1 image: it is not sent again"), "{}", r.text);
    assert_eq!((p.jobs[1].images[0].state, p.jobs[1].images[0].stop), (State::Queued, true));
    // ComfyUI shows it nowhere: cancelled, never sent again.
    fake.w().history_ms = 0;
    for _ in 0..3 {
        fake.w().now += LOST_MS;
        p.pump_once(LATER);
    }
    assert_eq!(p.jobs[1].images[0].state, State::Cancelled);
    let second = p.jobs[1].images[0].prompt_id.clone();
    assert_eq!(fake.w().queued().iter().filter(|q| **q == second).count(), 1);
    // Kept so after a restart.
    assert_eq!(fake.plugin().jobs[1].images[0].state, State::Cancelled);
}

/// A run of `count` images queued with no answer back and not in sight since, as `id`.
fn unanswered(fake: &Fake, p: &mut crate::plugin::ComfyUi, id: &str, count: usize) {
    let wf = p.workflows[0].clone();
    let images = (0..count).map(|n| p.new_image(true, Some(n as u64))).collect();
    p.jobs.push(job(id, &wf, Some("c1"), fake.w().now, images));
    fake.w().prompt_fails = Some(true);
    fake.w().hide_queued = true;
    let j = p.jobs.len() - 1;
    for n in 0..count {
        p.submit(j, n);
    }
    fake.w().prompt_fails = None;
    fake.w().hide_queued = false;
}

#[test]
fn a_cancel_keeps_to_one_time_and_tells_what_it_did_not_reach_as_unsure() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    unanswered(&fake, &mut p, "rabc1234", 6);
    // Each history read takes a request's whole time and answers nothing.
    fake.w().history_ms = 5_000;
    let start = fake.w().now;
    let c = p.handle("job.cancel", &json!({ "job": "rabc1234" }), &mut Outbox::default()).unwrap();
    assert!(fake.w().now - start <= crate::generate::CANCEL_BUDGET_MS, "within the handler's time: {} ms", fake.w().now - start);
    assert_eq!((c["stopped"].clone(), c["unsure"].clone()), (json!(0), json!(6)));
    assert!(p.jobs[0].images.iter().all(|i| i.stop && i.state == State::Queued), "none told as stopped");
    // ComfyUI shows one: the pump carries its cancel out.
    fake.w().history_ms = 0;
    let shown = p.jobs[0].images[5].prompt_id.clone();
    fake.w().pending.push(shown.clone());
    p.pump_once(LATER);
    assert_eq!(p.jobs[0].images[5].state, State::Cancelled);
    assert!(fake.w().pending.is_empty() && fake.w().posts.iter().any(|(u, _)| u.ends_with(&format!("/api/jobs/{shown}/cancel"))));
}

#[test]
fn a_models_cancel_of_several_runs_keeps_to_one_time_for_all() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    unanswered(&fake, &mut p, "rabc1234", 3);
    unanswered(&fake, &mut p, "rabc5678", 3);
    fake.w().history_ms = 5_000;
    let start = fake.w().now;
    let params = json!({ "name": "cancel", "arguments": {}, "_meta": { "papote/conversation": { "id": "c1" } } });
    let r = p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    assert!(fake.w().now - start <= crate::generate::CANCEL_BUDGET_MS, "{} ms", fake.w().now - start);
    assert!(r.text.starts_with("ComfyUI could not say whether it still holds 6 images"), "{}", r.text);
}

#[test]
fn only_an_image_made_in_this_turn_gets_the_folder_comfyui_says_now() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    p.config.comfy_dir = Some("C:\\Comfy\\ComfyUI".into());
    let wf = p.workflows[0].clone();
    let images: Vec<_> = (0..2).map(|n| p.new_image(true, Some(n))).collect();
    let (a, b) = (images[0].prompt_id.clone(), images[1].prompt_id.clone());
    p.jobs.push(job("rabc1234", &wf, None, fake.w().now, images));
    for image in &mut p.jobs[0].images {
        image.state = State::Running;
        image.seen = Some(fake.w().now);
    }
    // The first is made when no time is left to ask where ComfyUI saves it.
    fake.w().running.push(b.clone());
    fake.w().done(&a, "a.png");
    fake.w().history_ms = 3_000;
    let deadline = fake.w().now + 3_000;
    p.pump_once(deadline);
    assert_eq!((p.jobs[0].images[0].state, p.jobs[0].images[0].dir.clone()), (State::Done, None));
    // ComfyUI saves elsewhere now; the second is made.
    fake.w().history_ms = 0;
    fake.w().stats["system"]["argv"] = json!(["main.py", "--output-directory=E:\\other"]);
    fake.w().done(&b, "b.png");
    p.pump_once(LATER);
    let dirs: Vec<Option<String>> = p.jobs[0].images.iter().map(|i| i.dir.clone()).collect();
    assert_eq!(dirs, vec![None, Some("E:\\other".into())]);
}

#[test]
fn a_run_that_cannot_start_drops_no_run_kept() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    for n in 0..MAX_JOBS {
        let mut image = p.new_image(true, Some(1));
        image.state = if n == 0 { State::Done } else { State::Queued };
        p.jobs.push(job(&format!("rold{n:04}"), &wf, Some("c1"), 0, vec![image]));
    }
    // ComfyUI is not running and was never started from Papote: nothing is made, nothing goes.
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" }, "_meta": { "papote/conversation": { "id": "c1" } } });
    assert!(p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap_err().contains("never started from Papote"));
    let test = p.handle("workflows.test", &crate::testing::person(json!({ "id": "z-image-turbo" })), &mut Outbox::default());
    assert!(test.unwrap_err().message.contains("not running"));
    let kept = fake.w().posts.is_empty() && p.jobs.len() == MAX_JOBS;
    assert!(kept && p.job_index("rold0000").is_some(), "the run that ended is still kept");
}

#[test]
fn an_image_keeps_the_folder_it_was_saved_in_across_a_restart() {
    let fake = Fake::up();
    fake.w().stats["system"]["argv"] = json!(["main.py", "--output-directory=D:\\made"]);
    fake.w().finish_on_sleep = true;
    let mut p = fake.plugin();
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" } });
    let r = p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    assert!(r.text.contains("saved to D:\\made\\papote_00001_.png"), "{}", r.text);
    let job = r.card.unwrap().data["job"].as_str().unwrap().to_owned();
    // Restarted: ComfyUI's stats are not read again before the card asks.
    let mut again = fake.plugin();
    let got = again.handle("job.get", &json!({ "job": job }), &mut Outbox::default()).unwrap();
    assert_eq!(got["images"][0]["path"], "D:\\made\\papote_00001_.png");
}

/// `count` runs of one image each, running and seen now, that ComfyUI's queue does not show.
fn out_of_the_queue(fake: &Fake, p: &mut crate::plugin::ComfyUi, count: u64) {
    let wf = p.workflows[0].clone();
    for n in 0..count {
        let mut image = p.new_image(true, Some(n));
        image.state = State::Running;
        image.seen = Some(fake.w().now);
        p.jobs.push(job(&format!("rabc000{n}"), &wf, None, fake.w().now, vec![image]));
    }
}

/// A run whose image ComfyUI's queue shows, marked to stop: a cancel that did not reach it.
fn owed(fake: &Fake, p: &mut crate::plugin::ComfyUi, id: &str) -> String {
    let wf = p.workflows[0].clone();
    let mut image = p.new_image(true, Some(9));
    image.state = State::Queued;
    image.seen = Some(fake.w().now);
    image.stop = true;
    let prompt = image.prompt_id.clone();
    p.jobs.push(job(id, &wf, Some("c1"), fake.w().now, vec![image]));
    fake.w().pending.push(prompt.clone());
    prompt
}

#[test]
fn a_cancel_owed_is_sent_before_slow_history_reads_take_the_turns_time() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    out_of_the_queue(&fake, &mut p, 4);
    let prompt = owed(&fake, &mut p, "rstop001");
    // Each history read takes a request's whole time: four take all of a turn's.
    fake.w().history_ms = 5_000;
    let deadline = fake.w().now + PUMP_BUDGET_MS;
    p.pump_once(deadline);
    assert!(fake.w().now <= deadline);
    assert_eq!(p.jobs[4].images[0].state, State::Cancelled, "cancelled, and not brought back by the queue read before");
    assert!(!fake.w().pending.contains(&prompt));
    assert!(p.jobs[..4].iter().all(|j| j.images[0].state == State::Running));
}

#[test]
fn cancels_that_hang_leave_the_history_reads_half_the_turn() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    out_of_the_queue(&fake, &mut p, 1);
    let made = p.jobs[0].images[0].prompt_id.clone();
    fake.w().done(&made, "a.png");
    for n in 0..4 {
        owed(&fake, &mut p, &format!("rstop00{n}"));
    }
    // Every cancel takes its whole time and gets no answer.
    fake.w().cancel_ms = 5_000;
    let deadline = fake.w().now + PUMP_BUDGET_MS;
    p.pump_once(deadline);
    assert_eq!(p.jobs[0].images[0].state, State::Done, "its history was read in the time left");
    assert!(p.jobs[1..].iter().all(|j| j.images[0].stop && j.images[0].state == State::Queued), "still owed, sent again next turn");
    // Next turn ComfyUI answers: the cancels owed go through.
    fake.w().cancel_ms = 0;
    let deadline = fake.w().now + PUMP_BUDGET_MS;
    p.pump_once(deadline);
    assert!(p.jobs[1..].iter().all(|j| j.images[0].state == State::Cancelled));
}
