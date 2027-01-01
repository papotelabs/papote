use crate::jobs::{LOST_MS, START_WAIT_MS, State, UNSURE};
use crate::store::MAX_JOBS;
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
    assert_eq!(p.cancel_job("rabc1234"), Ok(1));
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
    // A cancel meanwhile: ComfyUI does not hold it, and it is never sent again.
    assert_eq!(p.cancel_job("rabc5678"), Ok(1));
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
fn a_new_run_keeps_its_place_when_a_hundred_are_kept() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    for n in 0..MAX_JOBS {
        let image = p.new_image(true, Some(1));
        p.jobs.push(job(&format!("rold{n:04}"), &wf, Some("c0"), 0, vec![image]));
    }
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" }, "_meta": { "papote/conversation": { "id": "c1" } } });
    let r = p.call_tool(ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    let id = r.card.unwrap().data["job"].as_str().unwrap().to_owned();
    assert_eq!((p.jobs.len(), p.jobs.last().map(|j| j.id.clone())), (MAX_JOBS, Some(id)));
    // The newest is the only run that ended: it stays, and it is the one answered.
    fake.w().prompt_answer = Some((400, json!({ "error": { "message": "no" } })));
    let test = p.handle("workflows.test", &crate::testing::person(json!({ "id": "z-image-turbo" })), &mut Outbox::default()).unwrap();
    assert_eq!((test["test"].clone(), test["final"].clone()), (json!(true), json!(true)));
    assert_eq!(p.jobs.last().unwrap().id, test["id"].as_str().unwrap());
    assert_eq!(p.jobs.len(), MAX_JOBS);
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
