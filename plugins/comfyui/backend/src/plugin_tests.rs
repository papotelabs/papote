use crate::testing::Fake;
use papote_plugin_sdk::outbox::TimerChange;
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::json;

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
    p.jobs.push(crate::jobs::Job {
        id: "rabc1234".into(),
        created: fake.w().now,
        by: crate::jobs::By::Person,
        workflow: wf.id,
        workflow_name: wf.name,
        prompt: "x".into(),
        width: None,
        height: None,
        steps: None,
        values: Default::default(),
        images: vec![image],
        test: false,
    });
    assert!(p.pump_once().is_empty());
    fake.w().now += crate::jobs::START_WAIT_MS + 1;
    let changed = p.pump_once();
    assert_eq!(changed[0]["images"][0]["state"], "failed");
    assert!(changed[0]["images"][0]["error"].as_str().unwrap().contains("3 minutes"));
}

#[test]
fn a_run_of_a_removed_workflow_fails_when_queued() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let image = p.new_image(false, None);
    assert_eq!(image.seed, None);
    p.jobs.push(crate::jobs::Job {
        id: "rabc1234".into(),
        created: 0,
        by: crate::jobs::By::Person,
        workflow: "gone".into(),
        workflow_name: "Gone".into(),
        prompt: "x".into(),
        width: None,
        height: None,
        steps: None,
        values: Default::default(),
        images: vec![image],
        test: false,
    });
    p.submit(0, 0);
    assert_eq!(p.jobs[0].images[0].error.as_deref(), Some("the workflow gone was removed"));
    fake.w().prompt_answer = Some((500, json!({})));
    p.jobs[0].workflow = "z-image-turbo".into();
    p.jobs[0].images[0].state = crate::jobs::State::Waiting;
    p.submit(0, 0);
    assert_eq!(p.jobs[0].images[0].error.as_deref(), Some("ComfyUI answered HTTP 500 to the new prompt"));
}
