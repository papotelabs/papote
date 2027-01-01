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

fn sdxl() -> String {
    json!({
        "4": { "class_type": "CheckpointLoaderSimple", "inputs": { "ckpt_name": "sdxl.safetensors" } },
        "5": { "class_type": "EmptyLatentImage", "inputs": { "width": 1024, "height": 1024, "batch_size": 1 } },
        "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "a cat", "clip": ["4", 1] } },
        "7": { "class_type": "CLIPTextEncode", "inputs": { "text": "blurry", "clip": ["4", 1] } },
        "3": { "class_type": "KSampler", "inputs": { "seed": 1, "steps": 30, "cfg": 7.5, "positive": ["6", 0], "negative": ["7", 0], "latent_image": ["5", 0], "model": ["4", 0] } },
        "9": { "class_type": "SaveImage", "inputs": { "filename_prefix": "ComfyUI", "images": ["8", 0] } }
    })
    .to_string()
}

#[test]
fn the_list_names_what_comfyui_lacks() {
    let fake = Fake::up();
    fake.w().object_info.insert("UNETLoader".into(), json!({ "UNETLoader": { "input": { "required": { "unet_name": [["other.safetensors"]] } } } }));
    fake.w().object_info.insert("CLIPLoader".into(), json!({ "CLIPLoader": { "input": { "required": { "clip_name": [["qwen_3_4b.safetensors"]] } } } }));
    let mut p = fake.plugin();
    let list = ask(&mut p, "workflows.list", json!({})).unwrap();
    let z = &list["workflows"][0];
    assert_eq!((z["id"].clone(), z["builtin"].clone(), z["enabled"].clone()), (json!("z-image-turbo"), json!(true), json!(true)));
    let problems: Vec<String> = serde_json::from_value(z["problems"].clone()).unwrap();
    assert!(problems.iter().any(|p| p.contains("z_image_turbo_bf16.safetensors (UNETLoader) is not in")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("The node KSampler is not installed")), "{problems:?}");
    assert!(!problems.iter().any(|p| p.contains("qwen")), "{problems:?}");
    assert!(z["forModel"].as_str().unwrap().contains("prompt (text, required)"));
    let asked = fake.w().gets.len();
    ask(&mut p, "workflows.list", json!({})).unwrap();
    assert_eq!(fake.w().gets.len(), asked + 1, "the nodes are asked once while ComfyUI runs");
    fake.w().up = false;
    let list = ask(&mut p, "workflows.list", json!({})).unwrap();
    assert_eq!((list["workflows"][0]["problems"].clone(), list["comfyUp"].clone()), (Value::Null, json!(false)));
}

#[test]
fn the_person_adds_names_tunes_and_removes_a_workflow() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    let add = json!({ "text": sdxl(), "id": "sdxl", "name": "SDXL", "description": "Painterly.", "source": "sdxl_api.json" });
    assert!(message(ask(&mut p, "workflows.add", add.clone())).contains("Only the person"));
    let list = ask(&mut p, "workflows.add", person(add.clone())).unwrap();
    assert_eq!(list["workflows"][1]["id"], "sdxl");
    assert!(message(ask(&mut p, "workflows.add", person(add))).contains("has the id sdxl already"));
    let editor = json!({ "text": "{\"nodes\":[],\"links\":[]}", "id": "e", "name": "E" });
    assert!(message(ask(&mut p, "workflows.add", person(editor))).contains("Export (API)"));
    ask(&mut p, "workflows.update", person(json!({ "id": "sdxl", "name": "SDXL art", "enabled": false, "defaults": { "width": 832, "seed": null } }))).unwrap();
    let wf = p.workflow("sdxl").unwrap();
    assert_eq!(
        (wf.name.as_str(), wf.enabled, wf.input("width").unwrap().default.clone(), wf.input("seed").unwrap().default.clone()),
        ("SDXL art", false, json!(832), Value::Null)
    );
    assert!(message(ask(&mut p, "workflows.update", person(json!({ "id": "sdxl", "defaults": { "prompt": "x" } })))).contains("no input prompt"));
    assert!(message(ask(&mut p, "workflows.update", person(json!({ "id": "sdxl", "defaults": { "width": 1 } })))).contains("256 to 2048"));
    let literals = ask(&mut p, "workflows.literals", person(json!({ "id": "sdxl" }))).unwrap();
    assert!(literals["literals"].as_array().unwrap().iter().any(|l| l["node"] == "3" && l["field"] == "cfg"));
    ask(&mut p, "workflows.addInput", person(json!({ "id": "sdxl", "name": "negative", "node": "7", "field": "text" }))).unwrap();
    assert_eq!(p.workflow("sdxl").unwrap().input("negative").unwrap().default, "blurry");
    let replaced = ask(&mut p, "workflows.replace", person(json!({ "id": "sdxl", "text": sdxl() }))).unwrap();
    assert_eq!(replaced["dropped"], json!([]));
    assert!(p.workflow("sdxl").unwrap().input("negative").is_some(), "an input still found is kept");
    assert_eq!(p.workflow("sdxl").unwrap().name, "SDXL art");
    ask(&mut p, "workflows.removeInput", person(json!({ "id": "sdxl", "name": "negative" }))).unwrap();
    assert!(message(ask(&mut p, "workflows.removeInput", person(json!({ "id": "sdxl", "name": "prompt" })))).contains("stays"));
    ask(&mut p, "workflows.remove", person(json!({ "id": "sdxl" }))).unwrap();
    assert!(p.workflow("sdxl").is_none());
    assert!(!fake.w().files["workflows.json"].contains("sdxl"));
}

#[test]
fn a_change_that_cannot_be_saved_is_undone_so_it_can_be_tried_again() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    let add = json!({ "text": sdxl(), "id": "sdxl", "name": "SDXL" });
    fake.w().fail_writes = true;
    assert!(message(ask(&mut p, "workflows.add", person(add.clone()))).contains("the disk is full"));
    assert!(p.workflow("sdxl").is_none());
    fake.w().fail_writes = false;
    ask(&mut p, "workflows.add", person(add)).unwrap();
    fake.w().fail_writes = true;
    for (m, params) in [
        ("workflows.update", json!({ "id": "sdxl", "name": "Other" })),
        ("workflows.remove", json!({ "id": "sdxl" })),
        ("workflows.removeInput", json!({ "id": "sdxl", "name": "width" })),
        ("workflows.replace", json!({ "id": "sdxl", "text": sdxl() })),
    ] {
        assert!(ask(&mut p, m, person(params)).is_err(), "{m}");
    }
    let wf = p.workflow("sdxl").unwrap();
    assert_eq!((wf.name.as_str(), wf.input("width").is_some()), ("SDXL", true));
}

#[test]
fn workflows_are_never_saved_larger_than_they_can_be_read_back() {
    let fake = Fake::down();
    let mut p = fake.plugin();
    // Each file within the 512 KiB an import takes; three of them past the 1 MiB a file is read up to.
    let big = |n: usize| {
        let mut g: Value = serde_json::from_str(&sdxl()).unwrap();
        g["6"]["inputs"]["text"] = json!("a cat ".repeat(400 * 1024 / 6));
        json!({ "text": g.to_string(), "id": format!("big-{n}"), "name": format!("Big {n}") })
    };
    ask(&mut p, "workflows.add", person(big(1))).unwrap();
    ask(&mut p, "workflows.add", person(big(2))).unwrap();
    let kept = fake.w().files["workflows.json"].clone();
    assert!(message(ask(&mut p, "workflows.add", person(big(3)))).contains("larger than 1 MiB"));
    assert_eq!(fake.w().files["workflows.json"], kept, "the file kept is not replaced");
    assert_eq!(p.workflows.len(), 3);
    assert_eq!(fake.plugin().workflows.len(), 3, "what was saved reads back");
}

#[test]
fn a_replaced_file_keeps_no_second_input_on_one_field() {
    let mut p = Fake::down().plugin();
    ask(&mut p, "workflows.add", person(json!({ "text": sdxl(), "id": "sdxl", "name": "SDXL" }))).unwrap();
    ask(&mut p, "workflows.removeInput", person(json!({ "id": "sdxl", "name": "width" }))).unwrap();
    ask(&mut p, "workflows.addInput", person(json!({ "id": "sdxl", "name": "image_width", "node": "5", "field": "width" }))).unwrap();
    // The file again: its own width comes back, and the input on the same field is said dropped.
    let replaced = ask(&mut p, "workflows.replace", person(json!({ "id": "sdxl", "text": sdxl() }))).unwrap();
    assert_eq!(replaced["dropped"], json!(["image_width"]));
    let wf = p.workflow("sdxl").unwrap();
    assert_eq!(wf.inputs.iter().filter(|i| i.node == "5" && i.field == "width").count(), 1);
    let mut values = serde_json::Map::new();
    values.insert("width".into(), json!(768));
    assert_eq!(wf.apply(&values)["5"]["inputs"]["width"], 768);
}

#[test]
fn a_test_uses_the_seed_the_person_fixed() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    ask(&mut p, "workflows.test", person(json!({ "id": "z-image-turbo" }))).unwrap();
    p.workflows[0].inputs[3].default = json!(42);
    let job = ask(&mut p, "workflows.test", person(json!({ "id": "z-image-turbo" }))).unwrap();
    assert_eq!(job["images"][0]["seed"], 42);
    let sent = fake.w().posts.iter().rev().find(|(u, _)| u.ends_with("/api/prompt")).unwrap().1.clone();
    assert_eq!(sent["prompt"]["7"]["inputs"]["seed"], 42);
}

#[test]
fn the_built_in_workflow_is_only_switched_and_tested() {
    let mut p = Fake::down().plugin();
    ask(&mut p, "workflows.update", person(json!({ "id": "z-image-turbo", "enabled": false }))).unwrap();
    assert!(!p.workflows[0].enabled);
    for (m, params) in [
        ("workflows.update", json!({ "id": "z-image-turbo", "name": "Mine" })),
        ("workflows.remove", json!({ "id": "z-image-turbo" })),
        ("workflows.replace", json!({ "id": "z-image-turbo", "text": sdxl() })),
        ("workflows.addInput", json!({ "id": "z-image-turbo", "name": "shift", "node": "2", "field": "shift" })),
    ] {
        assert!(message(ask(&mut p, m, person(params))).contains("built-in workflow cannot be changed"), "{m}");
    }
    assert!(message(ask(&mut p, "workflows.remove", person(json!({ "id": "nope" })))).contains("no workflow nope"));
    assert_eq!(ask(&mut p, "workflows.nope", person(json!({}))).unwrap_err().code, -32601);
}

#[test]
fn a_test_makes_one_image_and_keeps_its_outcome() {
    let fake = Fake::up();
    let mut p = fake.plugin();
    let down = Fake::down();
    let mut q = down.plugin();
    assert!(message(ask(&mut q, "workflows.test", person(json!({ "id": "z-image-turbo" })))).contains("not running"));
    let job = ask(&mut p, "workflows.test", person(json!({ "id": "z-image-turbo" }))).unwrap();
    assert_eq!((job["test"].clone(), job["width"].clone()), (json!(true), json!(1024)));
    let id = fake.w().queued()[0].clone();
    fake.w().done(&id, "papote_00001_.png");
    let mut out = Outbox::default();
    p.timer(crate::plugin::PUMP, &mut out);
    let test = p.workflows[0].last_test.clone().unwrap();
    assert_eq!((test["ok"].clone(), test["seconds"].clone()), (json!(true), json!(2.5)));
    let s = ask(&mut p, "state.read", json!({})).unwrap();
    assert_eq!(s["current"], Value::Null, "a test is not the run the bar shows");
    // A workflow ComfyUI refuses at once keeps that outcome too.
    fake.w().prompt_answer = Some((400, json!({ "error": { "message": "Prompt outputs failed validation" } })));
    ask(&mut p, "workflows.test", person(json!({ "id": "z-image-turbo" }))).unwrap();
    let test = p.workflows[0].last_test.clone().unwrap();
    assert!(test["message"].as_str().unwrap().contains("failed validation"), "{test}");
}
