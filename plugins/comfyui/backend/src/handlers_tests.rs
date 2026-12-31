use crate::plugin::ComfyUi;
use crate::testing::{Fake, person};
use papote_plugin_sdk::{Outbox, Plugin, RpcError};
use serde_json::{Value, json};

fn ask(p: &mut ComfyUi, method: &str, params: Value) -> Result<Value, RpcError> {
    p.handle(method, &params, &mut Outbox::default())
}

fn message(r: Result<Value, RpcError>) -> String {
    r.unwrap_err().message
}

#[test]
fn the_state_tells_comfyui_its_folder_and_the_queue() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let s = ask(&mut p, "state.read", json!({})).unwrap();
    assert_eq!(
        (s["comfy"]["up"].clone(), s["comfy"]["version"].clone(), s["comfy"]["vramTotal"].clone()),
        (json!(true), json!("0.50.0"), json!(16_000_000_000u64))
    );
    assert_eq!((s["found"].clone(), s["folder"].clone(), s["startForAgents"].clone()), (json!("C:\\Comfy"), Value::Null, json!(true)));
    assert_eq!(s["command"], "python_embeded\\python.exe -s ComfyUI\\main.py --windows-standalone-build --disable-auto-launch");
    assert_eq!(s["queue"], json!({ "running": 0, "pending": 0 }));
    assert_eq!(s["workflows"], json!({ "on": 1, "total": 1 }));
    assert!(fake.w().files.contains_key("config.json"), "what was found is kept");
    fake.w().up = false;
    let s = ask(&mut p, "state.read", json!({})).unwrap();
    assert_eq!((s["comfy"]["up"].clone(), s["comfy"]["why"].clone()), (json!(false), json!("connection refused")));
}

#[test]
fn only_the_person_starts_stops_and_sets_the_folder() {
    let mut p = Fake::down().plugin();
    for (m, params) in [("comfy.start", json!({})), ("comfy.stop", json!({})), ("config.set", json!({ "startForAgents": false }))] {
        assert!(message(ask(&mut p, m, params)).contains("Only the person"), "{m}");
    }
}

#[test]
fn start_tries_each_command_and_keeps_the_one_that_ran() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    assert!(message(ask(&mut p, "comfy.start", person(json!({})))).contains("Choose ComfyUI's folder"));
    assert!(message(ask(&mut p, "comfy.start", person(json!({ "folder": "C:\\a\\..\\b" })))).contains("no .."));
    fake.w().start_refusals.push("the program …python_embeded\\python.exe was not found".into());
    let r = ask(&mut p, "comfy.start", person(json!({ "folder": "C:\\Comfy" }))).unwrap();
    assert_eq!(r, json!({ "started": true, "run": "run1" }));
    assert_eq!(p.config.launch.as_ref().unwrap().program, "C:\\Comfy\\.venv\\Scripts\\python.exe");
    assert_eq!(p.config.folder.as_deref(), Some("C:\\Comfy"));
    // The folder is outside the workspace: the program and main.py go by whole path, and no cwd
    // is sent (the core takes a cwd only inside the workspace; ComfyUI finds its files from main.py).
    let started: Vec<Value> = fake.w().run_calls.iter().filter(|(m, _)| m == "run.start").map(|(_, p)| p.clone()).collect();
    let last = started.last().unwrap();
    assert!(last.get("cwd").is_none(), "{last}");
    assert_eq!(last["program"], "C:\\Comfy\\.venv\\Scripts\\python.exe");
    assert_eq!(last["args"][0], "C:\\Comfy\\main.py");
    // A second press while it starts is the same run.
    assert_eq!(ask(&mut p, "comfy.start", person(json!({}))).unwrap()["run"], "run1");
    let s = ask(&mut p, "state.read", json!({})).unwrap();
    assert_eq!((s["run"]["live"].clone(), s["startedOnce"].clone()), (json!(true), json!(true)));
    ask(&mut p, "comfy.stop", person(json!({}))).unwrap();
    let s = ask(&mut p, "state.read", json!({})).unwrap();
    assert_eq!(s["run"]["lastLines"], json!(["Starting server", "Traceback: CUDA error"]));
    assert!(message(ask(&mut p, "comfy.stop", person(json!({})))).contains("not started from Papote"));
    // Starting again forgets the ended run first.
    ask(&mut p, "comfy.start", person(json!({}))).unwrap();
    assert!(fake.w().run_calls.iter().any(|(m, _)| m == "run.forget"));
    fake.w().start_refusals = vec!["nope was not found".into()];
    fake.w().runs.clear();
    p.config.launch = None;
    for _ in 0..3 {
        fake.w().start_refusals.push("x was not found".into());
    }
    assert!(message(ask(&mut p, "comfy.start", person(json!({ "folder": "C:\\Empty" })))).contains("No ComfyUI to start in C:\\Empty"));
    fake.w().start_refusals.push("the core refused".into());
    assert!(message(ask(&mut p, "comfy.start", person(json!({ "folder": "C:\\Comfy" })))).contains("could not be started: the core refused"));
}

#[test]
fn a_comfyui_that_answers_already_is_not_started_again() {
    let mut p = Fake::up().plugin();
    assert!(message(ask(&mut p, "comfy.start", person(json!({ "folder": "C:\\Comfy" })))).contains("already answers"));
    assert!(message(ask(&mut p, "comfy.stop", person(json!({})))).contains("stop it where it was started"));
}

#[test]
fn the_folder_and_the_agents_switch_are_kept() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    let r = ask(&mut p, "config.set", person(json!({ "folder": " D:\\Comfy ", "startForAgents": false }))).unwrap();
    assert_eq!(r, json!({ "folder": "D:\\Comfy", "startForAgents": false }));
    assert!(message(ask(&mut p, "config.set", person(json!({ "folder": "relative" })))).contains("whole path"));
    assert!(message(ask(&mut p, "config.set", person(json!({ "other": 1 })))).contains("unknown argument"));
    let again = fake.plugin();
    assert_eq!((again.config.folder.as_deref(), again.config.start_for_agents), (Some("D:\\Comfy"), false));
}

#[test]
fn a_card_follows_cancels_and_varies_its_run() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" } });
    let r = p.call_tool(papote_plugin_sdk::ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    let job = r.card.unwrap().data["job"].as_str().unwrap().to_owned();
    let got = ask(&mut p, "job.get", json!({ "job": job })).unwrap();
    assert_eq!((got["images"][0]["state"].clone(), got["final"].clone()), (json!("queued"), json!(false)));
    let mut out = Outbox::default();
    let c = p.handle("job.cancel", &json!({ "job": job }), &mut out).unwrap();
    assert_eq!((c["stopped"].clone(), c["job"]["images"][0]["state"].clone()), (json!(1), json!("cancelled")));
    assert!(out.messages().iter().any(|m| m.contains("view.event") && m.contains("\"jobs\"")));
    let v = ask(&mut p, "job.variation", json!({ "job": job })).unwrap();
    assert_eq!(v["images"].as_array().unwrap().len(), 2);
    assert_eq!(fake.w().queued().len(), 2);
    assert!(message(ask(&mut p, "job.get", json!({ "job": "rzzzzzzz" }))).contains("no longer kept"));
    assert!(message(ask(&mut p, "job.get", json!({ "job": "../x" }))).contains("not a run id"));
    for _ in 0..6 {
        ask(&mut p, "job.variation", json!({ "job": job })).unwrap();
    }
    assert!(message(ask(&mut p, "job.variation", json!({ "job": job }))).contains("at most 8"));
    fake.w().up = false;
    let j = p.job_index(&job).unwrap();
    p.jobs[j].images.truncate(1);
    assert!(message(ask(&mut p, "job.variation", json!({ "job": job }))).contains("not running"));
}

#[test]
fn an_image_is_sent_as_its_preview_only_when_it_is_an_image() {
    let fake = Fake::up();
    fake.w().finish_on_sleep = true;
    let mut p = fake.plugin();
    let params = json!({ "name": "generate", "arguments": { "prompt": "a fox" } });
    let r = p.call_tool(papote_plugin_sdk::ToolCall::parse(&params), &mut Outbox::default()).unwrap();
    let id = format!("{}-1", r.card.unwrap().data["job"].as_str().unwrap());
    assert!(message(ask(&mut p, "image.source", json!({ "id": id }))).contains("HTTP 404"));
    fake.w().view = Some((200, b"\x89PNG\r\n\x1a\nrest".to_vec()));
    let img = ask(&mut p, "image.source", json!({ "id": id })).unwrap();
    assert_eq!(img["mime"], "image/png");
    assert_eq!(img["data"], crate::host::base64(b"\x89PNG\r\n\x1a\nrest"));
    fake.w().view = Some((200, b"RIFF\0\0\0\0WEBPVP8 ".to_vec()));
    assert_eq!(ask(&mut p, "image.source", json!({ "id": id })).unwrap()["mime"], "image/webp");
    fake.w().view = Some((200, b"<html>".to_vec()));
    assert!(message(ask(&mut p, "image.source", json!({ "id": id }))).contains("not an image"));
    assert!(message(ask(&mut p, "image.source", json!({ "id": id.replace("-1", "-2") }))).contains("no such image"));
    assert!(message(ask(&mut p, "image.source", json!({ "id": "rzzzzzzz" }))).contains("image id"));
    let view = fake.w().gets.iter().rev().find(|u| u.contains("/api/view")).cloned().unwrap();
    assert!(view.contains("preview=webp;90") && view.starts_with("http://127.0.0.1:8188/"), "{view}");
    assert_eq!(ask(&mut p, "nope", json!({})).unwrap_err().code, -32601);
}
