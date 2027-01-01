use crate::plugin::ComfyUi;
use crate::store::Launch;
use crate::testing::Fake;
use papote_plugin_sdk::{Outbox, Plugin, ToolCall, ToolResult};
use serde_json::{Value, json};

fn call(p: &mut ComfyUi, name: &str, args: Value) -> Result<ToolResult, String> {
    let params = json!({ "name": name, "arguments": args, "_meta": { "papote/conversation": { "id": "c1", "title": "Logo ideas" } } });
    p.call_tool(ToolCall::parse(&params), &mut Outbox::default())
}

#[test]
fn an_image_made_within_the_wait_is_answered_with_its_file_and_card() {
    let fake = Fake::up();
    fake.w().finish_on_sleep = true;
    let mut p = fake.plugin();
    let r = call(&mut p, "generate", json!({ "prompt": "  a fox  ", "width": 1000, "seed": 9 })).unwrap();
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("saved to C:\\Comfy\\ComfyUI\\output\\papote_00001_.png; 1008 × 1024; seed 9; 8 steps"), "{}", r.text);
    assert!(r.text.contains("Prompt: \"a fox\"") && r.text.contains("you cannot"), "{}", r.text);
    let card = r.card.unwrap();
    assert_eq!((card.kind.as_str(), card.data["prompt"].as_str(), card.data["width"].as_u64()), ("image", Some("a fox"), Some(1008)));
    assert_eq!(card.data["seeds"], json!([9]));
    assert!(card.fallback.contains("a fox"));
    let w = fake.w();
    let sent = &w.posts[0].1;
    assert_eq!(sent["prompt"]["4"]["inputs"]["text"], "a fox");
    assert_eq!(sent["prompt"]["7"]["inputs"]["seed"], 9);
    assert_eq!(sent["client_id"], "papote-comfyui");
}

#[test]
fn a_slow_run_is_answered_as_going_and_followed_with_status() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let r = call(&mut p, "generate", json!({ "prompt": "a fox", "count": 2 })).unwrap();
    assert!(r.text.contains("is still going") && r.text.contains("comfyui__status"), "{}", r.text);
    let start = 1_700_000_000_000u64;
    assert!(fake.w().now - start <= 10_000, "the wait stays within 10 s");
    let run = r.card.unwrap().data["job"].as_str().unwrap().to_owned();
    let ids = fake.w().queued();
    assert_eq!(ids.len(), 2);
    fake.w().done(&ids[0], "a.png");
    fake.w().done(&ids[1], "b.png");
    let s = call(&mut p, "status", json!({ "run": run })).unwrap();
    assert!(s.text.starts_with("Made 2 images") && s.card.is_none(), "{}", s.text);
    let s2 = call(&mut p, "status", json!({ "run": format!("{run}-1"), "wait": false })).unwrap();
    assert!(s2.text.contains("Made 2 images"));
}

#[test]
fn every_input_is_bounded_and_each_refusal_says_what_to_send() {
    let mut p = Fake::up().plugin();
    let err = |p: &mut ComfyUi, args: Value| call(p, "generate", args).unwrap_err();
    assert!(err(&mut p, json!({})).contains("prompt is required"));
    assert!(err(&mut p, json!({ "prompt": " " })).contains("describe the image"));
    assert!(err(&mut p, json!({ "prompt": "x".repeat(2001) })).contains("at most 2000"));
    assert!(err(&mut p, json!({ "prompt": "x", "count": 5 })).contains("from 1 to 4"));
    assert!(err(&mut p, json!({ "prompt": "x", "width": 5000 })).contains("256 to 2048"));
    assert!(err(&mut p, json!({ "prompt": "x", "workflow": "nope" })).contains("comfyui__list_workflows"));
    assert!(err(&mut p, json!({ "prompt": "x", "inputs": { "style": "y" } })).contains("has no input \"style\""));
    assert!(err(&mut p, json!({ "prompt": "x", "inputs": [1] })).contains("object"));
    assert!(err(&mut p, json!({ "prompt": "x", "size": 3 })).contains("unknown argument"));
    p.workflows[0].enabled = false;
    assert!(err(&mut p, json!({ "prompt": "x" })).contains("turned off"));
    let list = call(&mut p, "list_workflows", json!({})).unwrap();
    assert!(list.text.contains("No workflow is on"));
    p.workflows[0].enabled = true;
    let list = call(&mut p, "list_workflows", json!({})).unwrap();
    assert!(list.text.contains("z-image-turbo: Z-Image Turbo") && list.text.contains("Leave workflow out"), "{}", list.text);
}

#[test]
fn when_comfyui_is_down_the_model_is_told_who_can_start_it() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    assert!(call(&mut p, "generate", json!({ "prompt": "x" })).unwrap_err().contains("never started from Papote"));
    p.config.start_for_agents = false;
    assert!(call(&mut p, "generate", json!({ "prompt": "x" })).unwrap_err().contains("has not allowed agents"));
    p.config.start_for_agents = true;
    p.config.folder = Some("C:\\Comfy".into());
    p.config.launch = Some(Launch { program: "C:\\Comfy\\python_embeded\\python.exe".into(), args: vec![] });
    fake.w().start_refusals.push("the person declined".into());
    assert!(call(&mut p, "generate", json!({ "prompt": "x" })).unwrap_err().contains("could not be started: the person declined"));
    let r = call(&mut p, "generate", json!({ "prompt": "x" })).unwrap();
    assert!(r.text.contains("waiting for ComfyUI to start"), "{}", r.text);
    assert!(fake.w().run_calls.iter().any(|(m, _)| m == "run.start"));
    let status = call(&mut p, "status", json!({})).unwrap();
    assert!(status.text.contains("is starting"), "{}", status.text);
    // It comes up: the pump queues the image waiting for it.
    fake.w().up = true;
    fake.w().stats = Fake::up().w().stats.clone();
    let mut out = Outbox::default();
    p.timer(crate::plugin::PUMP, &mut out);
    assert_eq!(fake.w().queued().len(), 1);
    let status = call(&mut p, "status", json!({})).unwrap();
    assert!(status.text.contains("ComfyUI 0.50.0 is running") && status.text.contains("1 waiting in its queue"), "{}", status.text);
}

#[test]
fn cancel_stops_this_conversations_images_only() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let mine = call(&mut p, "generate", json!({ "prompt": "a" })).unwrap().card.unwrap().data["job"].as_str().unwrap().to_owned();
    let other = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee".to_owned();
    fake.w().running.insert(0, other.clone());
    let r = call(&mut p, "cancel", json!({})).unwrap();
    assert_eq!(r.text, "Stopped 1 image. Anything else ComfyUI is doing goes on.");
    assert_eq!(fake.w().running, vec![other]);
    let cancels: Vec<String> = fake.w().posts.iter().filter(|(u, _)| u.contains("/cancel")).map(|(u, _)| u.clone()).collect();
    assert_eq!(cancels.len(), 1);
    assert!(cancels[0].contains(&fake.w().queued()[0]));
    assert!(call(&mut p, "cancel", json!({ "run": mine })).unwrap().text.contains("already done"));
    assert!(call(&mut p, "cancel", json!({})).unwrap().text.contains("Nothing to stop"));
    assert!(call(&mut p, "cancel", json!({ "run": "nope" })).unwrap_err().contains("not a run id"));
    assert!(call(&mut p, "cancel", json!({ "run": "rzzzzzzz" })).unwrap_err().contains("There is no run"));
    assert!(call(&mut p, "status", json!({ "run": "rzzzzzzz" })).unwrap_err().contains("There is no run"));
    assert!(call(&mut p, "status", json!({ "run": "../x" })).unwrap_err().contains("not a run id"));
    assert!(call(&mut p, "nope", json!({})).unwrap_err().contains("Unknown tool"));
}

fn call_as(p: &mut ComfyUi, conversation: Option<&str>, name: &str, args: Value) -> Result<ToolResult, String> {
    let meta = conversation.map_or(json!({}), |c| json!({ "papote/conversation": { "id": c } }));
    let params = json!({ "name": name, "arguments": args, "_meta": meta });
    p.call_tool(ToolCall::parse(&params), &mut Outbox::default())
}

#[test]
fn a_conversation_neither_reads_nor_stops_anothers_run_nor_a_test() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let theirs = call(&mut p, "generate", json!({ "prompt": "a" })).unwrap().card.unwrap().data["job"].as_str().unwrap().to_owned();
    let test = p.handle("workflows.test", &crate::testing::person(json!({ "id": "z-image-turbo" })), &mut Outbox::default()).unwrap();
    let test = test["id"].as_str().unwrap().to_owned();
    for run in [&theirs, &test] {
        for (tool, args) in [("status", json!({ "run": run, "wait": false })), ("cancel", json!({ "run": run }))] {
            let e = call_as(&mut p, Some("c2"), tool, args.clone()).unwrap_err();
            assert_eq!(e, format!("There is no run {run} in this conversation: give the id comfyui__generate answered here."), "{tool}");
            assert!(call_as(&mut p, None, tool, args).is_err(), "a call with no conversation has no runs");
        }
    }
    assert!(!fake.w().posts.iter().any(|(u, _)| u.ends_with("/cancel")), "nothing was stopped");
    assert!(call_as(&mut p, Some("c1"), "status", json!({ "run": theirs, "wait": false })).unwrap().text.contains("still going"));
    assert_eq!(call_as(&mut p, Some("c1"), "cancel", json!({ "run": theirs })).unwrap().text, "Stopped 1 image. Anything else ComfyUI is doing goes on.");
}

#[test]
fn the_wait_ends_within_its_ten_seconds_when_comfyuis_history_is_slow() {
    let fake = Fake::up();
    {
        let mut w = fake.w();
        // Taken, but seen in neither the queue nor the history, each history answer 3 s late.
        w.hide_queued = true;
        w.history_ms = 3_000;
    }
    let mut p = fake.plugin();
    let start = fake.w().now;
    let r = call(&mut p, "generate", json!({ "prompt": "a fox", "count": 3 })).unwrap();
    assert!(r.text.contains("still going"), "{}", r.text);
    assert!(fake.w().now - start <= 10_000, "answered after {} ms", fake.w().now - start);
}

#[test]
fn comfyuis_status_tells_a_queue_it_could_not_read() {
    let fake = Fake::up();
    fake.w().queue_error = true;
    let mut p = fake.plugin();
    let s = call(&mut p, "status", json!({})).unwrap().text;
    assert!(s.contains("is running") && s.contains("queue could not be read") && !s.contains("idle"), "{s}");
}

#[test]
fn the_seed_is_the_one_asked_for_then_the_workflows_then_random() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let seeds = |fake: &Fake| {
        fake.w().posts.iter().filter(|(u, _)| u.ends_with("/api/prompt")).map(|(_, b)| b["prompt"]["7"]["inputs"]["seed"].clone()).collect::<Vec<_>>()
    };
    let card = call(&mut p, "generate", json!({ "prompt": "a", "inputs": { "seed": 5 } })).unwrap().card.unwrap();
    assert_eq!((seeds(&fake), card.data["seeds"].clone()), (vec![json!(5)], json!([5])));
    fake.w().posts.clear();
    call(&mut p, "generate", json!({ "prompt": "a", "seed": 9, "inputs": { "seed": 5 } })).unwrap();
    assert_eq!(seeds(&fake), vec![json!(9)]);
    fake.w().posts.clear();
    p.workflows[0].inputs[3].default = json!(42);
    call(&mut p, "generate", json!({ "prompt": "a", "count": 2 })).unwrap();
    assert_eq!(seeds(&fake), vec![json!(42), json!(43)]);
    fake.w().posts.clear();
    p.workflows[0].inputs[3].default = Value::Null;
    call(&mut p, "generate", json!({ "prompt": "a" })).unwrap();
    assert!(seeds(&fake)[0].as_u64().is_some_and(|s| s != 42 && s != 5));
}

#[test]
fn a_cancel_that_fails_keeps_the_images_it_stopped_before() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let wf = p.workflows[0].clone();
    let mut waiting = p.new_image(true, Some(1));
    waiting.state = crate::jobs::State::Waiting;
    let mut queued = p.new_image(true, Some(2));
    queued.state = crate::jobs::State::Queued;
    p.jobs.push(crate::testing::job("rabc1234", &wf, Some("c1"), 0, vec![waiting, queued]));
    fake.w().cancel_error = true;
    let e = call(&mut p, "cancel", json!({ "run": "rabc1234" })).unwrap_err();
    assert!(e.contains("may still be made"), "{e}");
    let again = fake.plugin();
    let states: Vec<_> = again.jobs[0].images.iter().map(|i| i.state).collect();
    assert_eq!(states, vec![crate::jobs::State::Cancelled, crate::jobs::State::Queued], "the first one is never queued after a restart");
}
