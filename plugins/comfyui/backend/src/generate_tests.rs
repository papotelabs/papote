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
