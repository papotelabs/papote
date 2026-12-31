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
