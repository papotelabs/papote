use super::*;
use crate::workflow::z_image_graph;
use serde_json::json;

fn flux() -> Value {
    json!({
        "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "a long default prompt here", "clip": ["11", 0] } },
        "7": { "class_type": "CLIPTextEncode", "inputs": { "text": "", "clip": ["11", 0] } },
        "26": { "class_type": "FluxGuidance", "inputs": { "conditioning": ["6", 0], "guidance": 3.5 } },
        "22": { "class_type": "BasicGuider", "inputs": { "conditioning": ["26", 0], "model": ["12", 0] } },
        "25": { "class_type": "RandomNoise", "inputs": { "noise_seed": 5 } },
        "27": { "class_type": "EmptySD3LatentImage", "inputs": { "width": 832, "height": 1216, "batch_size": 1 } },
        "17": { "class_type": "BasicScheduler", "inputs": { "steps": 20, "scheduler": "simple", "denoise": 1, "model": ["12", 0] } },
        "9": { "class_type": "SaveImage", "inputs": { "images": ["8", 0], "filename_prefix": "flux" } }
    })
}

#[test]
fn an_api_export_gives_its_prompt_size_and_seed() {
    let wf = from_file(&flux().to_string(), "flux-portrait", "Flux portrait", "Portraits.", Some("flux.json"), 5).unwrap();
    let names: Vec<(&str, &str, &str)> = wf.inputs.iter().map(|i| (i.name.as_str(), i.node.as_str(), i.field.as_str())).collect();
    assert_eq!(names, vec![("prompt", "6", "text"), ("width", "27", "width"), ("height", "27", "height"), ("seed", "25", "noise_seed")]);
    assert_eq!((wf.enabled, wf.builtin, wf.added_at, wf.source.as_deref()), (true, false, 5, Some("flux.json")));
    let back = from_stored(&to_stored(&wf)).unwrap();
    assert_eq!(back, wf);
}

#[test]
fn the_prompt_follows_the_samplers_positive_link() {
    let wf = from_file(&z_image_graph().to_string(), "z", "Z", "", None, 0).unwrap();
    assert_eq!(wf.input("prompt").unwrap().node, "4");
    assert_eq!(wf.steps, Some(8));
    assert_eq!(wf.input("seed").unwrap().field, "seed");
}

#[test]
fn what_is_not_an_api_workflow_is_refused_with_what_to_do() {
    let editor = json!({ "nodes": [], "links": [], "version": 0.4 }).to_string();
    assert!(from_file(&editor, "a", "A", "", None, 0).unwrap_err().contains("Export (API)"));
    assert!(from_file("not json", "a", "A", "", None, 0).unwrap_err().contains("not JSON"));
    assert!(from_file("[1]", "a", "A", "", None, 0).unwrap_err().contains("API format"));
    assert!(from_file("{}", "a", "A", "", None, 0).is_err());
    assert!(from_file(&json!({ "1": { "inputs": {} } }).to_string(), "a", "A", "", None, 0).unwrap_err().contains("class_type"));
    let no_save = json!({ "1": { "class_type": "CLIPTextEncode", "inputs": { "text": "x" } } }).to_string();
    assert!(from_file(&no_save, "a", "A", "", None, 0).unwrap_err().contains("Save Image"));
    let no_prompt = json!({ "1": { "class_type": "SaveImage", "inputs": { "filename_prefix": "x" } } }).to_string();
    assert!(from_file(&no_prompt, "a", "A", "", None, 0).unwrap_err().contains("no prompt"));
    assert!(from_file(&"x".repeat(MAX_FILE + 1), "a", "A", "", None, 0).unwrap_err().contains("KiB"));
    assert!(from_file(&flux().to_string(), "Bad Id", "A", "", None, 0).unwrap_err().contains("lowercase"));
    assert!(from_file(&flux().to_string(), "a", " ", "", None, 0).unwrap_err().contains("name"));
    assert!(from_file(&flux().to_string(), "a", "A", &"d".repeat(601), None, 0).unwrap_err().contains("600"));
}

#[test]
fn inputs_are_chosen_among_the_graphs_literals() {
    let mut wf = from_file(&flux().to_string(), "f", "F", "", None, 0).unwrap();
    let literals = literals(&wf);
    assert!(literals.iter().any(|l| l["node"] == "26" && l["field"] == "guidance" && l["kind"] == "number"));
    assert!(!literals.iter().any(|l| l["field"] == "filename_prefix" || (l["node"] == "6" && l["field"] == "text")));
    add_input(&mut wf, "guidance", "26", "guidance").unwrap();
    assert_eq!(wf.input("guidance").unwrap().default, json!(3.5));
    assert!(add_input(&mut wf, "guidance", "26", "guidance").unwrap_err().contains("already"));
    assert!(add_input(&mut wf, "seed", "17", "steps").is_err());
    assert!(add_input(&mut wf, "x", "26", "conditioning").unwrap_err().contains("not a value"));
    assert!(remove_input(&mut wf, "prompt").is_err());
    remove_input(&mut wf, "guidance").unwrap();
    assert!(remove_input(&mut wf, "guidance").is_err());
    // Each input on a field of its own, until the limit.
    let fields: Map<String, Value> = (0..MAX_INPUTS).map(|n| (format!("f{n}"), json!(n))).collect();
    wf.graph["40"] = json!({ "class_type": "Extra", "inputs": fields });
    for n in 0..MAX_INPUTS {
        let _ = add_input(&mut wf, &format!("i{n}"), "40", &format!("f{n}"));
    }
    assert_eq!(wf.inputs.len(), MAX_INPUTS);
    assert!(add_input(&mut wf, "more", "17", "denoise").unwrap_err().contains("at most"));
}

#[test]
fn one_field_is_one_input_only() {
    let mut wf = from_file(&z_image_graph().to_string(), "z", "Z", "", None, 0).unwrap();
    // The width is an input already: a second one there would overwrite what an agent sends it.
    assert_eq!(add_input(&mut wf, "image_width", "6", "width").unwrap_err(), "That field is the input width already.");
    remove_input(&mut wf, "width").unwrap();
    add_input(&mut wf, "image_width", "6", "width").unwrap();
}

#[test]
fn the_size_is_the_one_the_samplers_latent_comes_from() {
    let mut graph = z_image_graph();
    // An unused size first by id: not the one the sampler draws.
    graph["0"] = json!({ "class_type": "EmptyLatentImage", "inputs": { "width": 512, "height": 512, "batch_size": 1 } });
    let wf = from_file(&graph.to_string(), "z", "Z", "", None, 0).unwrap();
    assert_eq!((wf.input("width").unwrap().node.as_str(), wf.input("height").unwrap().node.as_str()), ("6", "6"));
    let sent = wf.apply(&[("width".to_owned(), json!(768))].into_iter().collect());
    assert_eq!((sent["6"]["inputs"]["width"].clone(), sent["0"]["inputs"]["width"].clone()), (json!(768), json!(512)));
    // Through an upscale between the latent and the sampler.
    let mut upscaled = z_image_graph();
    upscaled["11"] = json!({ "class_type": "LatentUpscale", "inputs": { "samples": ["6", 0], "upscale_method": "nearest-exact", "crop": "disabled", "width": 0, "height": 0 } });
    upscaled["7"]["inputs"]["latent_image"] = json!(["11", 0]);
    upscaled["0"] = graph["0"].clone();
    assert_eq!(from_file(&upscaled.to_string(), "z", "Z", "", None, 0).unwrap().input("width").unwrap().node, "6");
}

#[test]
fn a_stored_workflow_that_no_longer_reads_is_left_out() {
    assert_eq!(from_stored(&json!({ "id": "a", "name": "A", "graph": [] })), None);
    assert_eq!(from_stored(&json!({ "id": "a", "name": "A", "graph": {}, "inputs": [] })), None);
    assert_eq!(
        from_stored(&json!({ "id": "a", "name": "A", "graph": {}, "inputs": [{ "name": "prompt", "node": "1", "field": "text", "kind": "list" }] })),
        None
    );
}
