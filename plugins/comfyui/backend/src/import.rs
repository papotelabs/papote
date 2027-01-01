//! A workflow the person adds: a file ComfyUI exported with Workflow › Export (API), read as
//! untrusted. It is refused unless it is a graph in API format (`{ "<id>": { "class_type",
//! "inputs" } }`) that saves images and has a prompt; its prompt, size and seed are found by
//! following the sampler's links. Also the stored form of every workflow, and back.

use crate::workflow::{Input, Kind, MAX_SIDE, MIN_SIDE, Workflow, is_id, is_input_name, is_sampler};
use serde_json::{Map, Value, json};

/// The largest file read, as JSON text.
pub const MAX_FILE: usize = 512 * 1024;
/// The most nodes a graph may have.
pub const MAX_NODES: usize = 400;
/// The most inputs a workflow may expose.
pub const MAX_INPUTS: usize = 20;

/// Why a file is not a workflow agents can run, in words for the person.
const NOT_API: &str = "This is not a ComfyUI workflow in API format. In ComfyUI, open the workflow and use Workflow › Export (API), then add that file.";

/// `text` read as an API-format graph, or why not.
pub fn parse_graph(text: &str) -> Result<Map<String, Value>, String> {
    if text.len() > MAX_FILE {
        return Err(format!("The file is larger than {} KiB: a workflow in API format is far smaller.", MAX_FILE / 1024));
    }
    let value: Value = serde_json::from_str(text).map_err(|e| format!("The file is not JSON ({e}). {NOT_API}"))?;
    let Value::Object(graph) = value else { return Err(NOT_API.into()) };
    if graph.contains_key("nodes") && graph.contains_key("links") {
        return Err("This workflow was saved for the ComfyUI editor, not in API format. In ComfyUI, use Workflow › Export (API) and add that file.".into());
    }
    if graph.is_empty() || graph.len() > MAX_NODES {
        return Err(format!("{NOT_API} (it should hold 1 to {MAX_NODES} nodes)"));
    }
    for (id, node) in &graph {
        let class = node["class_type"].as_str();
        if id.is_empty() || id.len() > 40 || class.is_none_or(|c| c.is_empty() || c.len() > 120) || !node["inputs"].is_object() {
            return Err(format!("{NOT_API} (node {:?} has no class_type and inputs)", crate::api::cut(id, 20)));
        }
    }
    Ok(graph)
}

/// The node a link `[id, output]` leads to.
fn link(v: &Value) -> Option<&str> {
    let a = v.as_array()?;
    (a.len() == 2 && a[1].is_u64()).then(|| a[0].as_str()).flatten()
}

/// The text-encoding node the conditioning `from` comes from, within a few hops.
fn text_node<'a>(graph: &'a Map<String, Value>, from: &'a str) -> Option<&'a str> {
    let mut at = from;
    for _ in 0..6 {
        let node = graph.get(at)?;
        if node["inputs"]["text"].is_string() {
            return Some(at);
        }
        let inputs = node["inputs"].as_object()?;
        at = ["conditioning", "positive", "conditioning_1", "guidance"]
            .iter()
            .filter_map(|k| inputs.get(*k).and_then(link))
            .next()
            .or_else(|| inputs.values().find_map(link))?;
    }
    None
}

/// The prompt's node: the one feeding the sampler's `positive` (or a guider's `conditioning`),
/// else the one text encoder there is, else the longest of them.
fn prompt_node(graph: &Map<String, Value>) -> Option<String> {
    let mut ids: Vec<&String> = graph.keys().collect();
    ids.sort_by_key(|id| id.parse::<u64>().unwrap_or(u64::MAX));
    for id in &ids {
        let inputs = &graph[*id]["inputs"];
        if !is_sampler(graph[*id]["class_type"].as_str().unwrap_or("")) {
            continue;
        }
        for key in ["positive", "conditioning"] {
            if let Some(from) = link(&inputs[key])
                && let Some(found) = text_node(graph, from)
            {
                return Some(found.to_owned());
            }
        }
    }
    let encoders: Vec<&&String> = ids
        .iter()
        .filter(|id| graph[id.as_str()]["inputs"]["text"].is_string() && graph[id.as_str()]["class_type"].as_str().is_some_and(|c| c.contains("TextEncode")))
        .collect();
    encoders.into_iter().max_by_key(|id| graph[id.as_str()]["inputs"]["text"].as_str().map_or(0, str::len)).map(|id| (*id).clone())
}

/// The node whose `width` and `height` make the sampler's latent image: followed from a
/// sampler's `latent_image` up to a few hops (an upscale, a batch between), so an unused size
/// elsewhere in the graph is never the one an agent sets.
fn size_node(graph: &Map<String, Value>, ids: &[&String]) -> Option<String> {
    let sized = |id: &str| {
        graph.get(id).is_some_and(|n| ["width", "height"].iter().all(|k| n["inputs"][*k].as_u64().is_some_and(|v| (MIN_SIDE..=MAX_SIDE).contains(&v))))
    };
    for id in ids.iter().filter(|id| is_sampler(graph[id.as_str()]["class_type"].as_str().unwrap_or(""))) {
        let mut at = link(&graph[id.as_str()]["inputs"]["latent_image"]);
        for _ in 0..6 {
            let Some(node) = at else { break };
            if sized(node) {
                return Some(node.to_owned());
            }
            let inputs = graph.get(node).and_then(|n| n["inputs"].as_object());
            at = inputs.and_then(|i| ["samples", "latent", "latent_image"].iter().find_map(|k| i.get(*k).and_then(link)).or_else(|| i.values().find_map(link)));
        }
    }
    None
}

/// A new workflow from `text`, the file the person gave, named `name` with the id `id`.
pub fn from_file(text: &str, id: &str, name: &str, description: &str, source: Option<&str>, now: u64) -> Result<Workflow, String> {
    let graph = parse_graph(text)?;
    if !graph.values().any(|n| n["class_type"] == "SaveImage") {
        return Err("This workflow saves no image: it needs a Save Image node. Agent workflows are text to image for now.".into());
    }
    let Some(prompt) = prompt_node(&graph) else {
        return Err("Found no prompt in this workflow: it needs a text encoder (CLIP Text Encode) whose text is the description of the image.".into());
    };
    let mut inputs = vec![Input { name: "prompt".into(), node: prompt.clone(), field: "text".into(), kind: Kind::Text, default: json!("") }];
    let mut ids: Vec<&String> = graph.keys().collect();
    ids.sort_by_key(|id| id.parse::<u64>().unwrap_or(u64::MAX));
    let mut steps = None;
    // The sampler's own latent when it can be followed; else the first node that holds a size.
    let sized = size_node(&graph, &ids);
    for id in ids {
        let node = &graph[id];
        let inputs_of = &node["inputs"];
        let side = |k: &str| inputs_of[k].as_u64().filter(|n| (MIN_SIDE..=MAX_SIDE).contains(n));
        let is_size = sized.as_ref().map_or(side("width").is_some() && side("height").is_some(), |s| s == id);
        if inputs.iter().all(|i| i.name != "width") && is_size {
            inputs.push(Input { name: "width".into(), node: id.clone(), field: "width".into(), kind: Kind::Integer, default: inputs_of["width"].clone() });
            inputs.push(Input { name: "height".into(), node: id.clone(), field: "height".into(), kind: Kind::Integer, default: inputs_of["height"].clone() });
        }
        let class = node["class_type"].as_str().unwrap_or("");
        if inputs.iter().all(|i| i.name != "seed") && (is_sampler(class)) {
            for field in ["seed", "noise_seed"] {
                if inputs_of[field].is_u64() {
                    inputs.push(Input { name: "seed".into(), node: id.clone(), field: field.into(), kind: Kind::Integer, default: Value::Null });
                    break;
                }
            }
        }
        if steps.is_none() && is_sampler(class) {
            steps = inputs_of["steps"].as_u64();
        }
    }
    let rank = |name: &str| ["prompt", "width", "height", "seed"].iter().position(|n| *n == name).unwrap_or(4);
    inputs.sort_by_key(|i| rank(&i.name));
    let wf = Workflow {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        enabled: true,
        builtin: false,
        graph: Value::Object(graph),
        inputs,
        source: source.map(|s| crate::api::cut(s, 120)),
        added_at: now,
        steps,
        last_test: None,
    };
    check_meta(&wf)?;
    Ok(wf)
}

/// The name, id and description a workflow may carry.
pub fn check_meta(wf: &Workflow) -> Result<(), String> {
    if !is_id(&wf.id) {
        return Err("The id agents call it by holds 1 to 40 lowercase letters, digits and dashes (product-shot).".into());
    }
    let name = wf.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err("A workflow's name holds 1 to 80 characters.".into());
    }
    if wf.description.chars().count() > 600 {
        return Err("What the model reads holds at most 600 characters.".into());
    }
    Ok(())
}

/// The graph's literal fields an input may set: `(node, field, kind, value, label)`, by node id.
pub fn literals(wf: &Workflow) -> Vec<Value> {
    let mut ids: Vec<&String> = wf.graph.as_object().map(|m| m.keys().collect()).unwrap_or_default();
    ids.sort_by_key(|id| id.parse::<u64>().unwrap_or(u64::MAX));
    let mut out = Vec::new();
    for id in ids {
        let node = &wf.graph[id];
        for (field, value) in node["inputs"].as_object().into_iter().flatten() {
            if let Some(kind) = Kind::of(value)
                && field != "filename_prefix"
                && !wf.inputs.iter().any(|i| &i.node == id && &i.field == field)
            {
                out.push(json!({ "node": id, "field": field, "kind": kind.as_str(), "value": value,
                    "label": format!("{} {} › {field}", crate::api::cut(id, 20), crate::api::cut(node["class_type"].as_str().unwrap_or(""), 60)) }));
            }
            if out.len() >= 300 {
                return out;
            }
        }
    }
    out
}

/// Adds input `name` on `node`'s `field`, a literal of the graph, its value the default.
pub fn add_input(wf: &mut Workflow, name: &str, node: &str, field: &str) -> Result<(), String> {
    if !is_input_name(name) || matches!(name, "prompt" | "width" | "height" | "seed" | "count" | "workflow" | "inputs") {
        return Err("An input's name holds 1 to 40 lowercase letters, digits and _, a letter first, and is none of prompt, width, height, seed, count, workflow, inputs.".into());
    }
    if wf.inputs.iter().any(|i| i.name == name) {
        return Err(format!("The workflow has an input {name} already."));
    }
    // Two inputs on one field: the second's default would overwrite what an agent sent the first.
    if let Some(other) = wf.inputs.iter().find(|i| i.node == node && i.field == field) {
        return Err(format!("That field is the input {} already.", other.name));
    }
    if wf.inputs.len() >= MAX_INPUTS {
        return Err(format!("A workflow has at most {MAX_INPUTS} inputs."));
    }
    let value = wf.graph.get(node).and_then(|n| n["inputs"].get(field)).cloned().unwrap_or(Value::Null);
    let Some(kind) = Kind::of(&value) else { return Err("That field is not a value of the workflow (a text, a number or a switch).".into()) };
    wf.inputs.push(Input { name: name.into(), node: node.into(), field: field.into(), kind, default: value });
    Ok(())
}

/// Removes input `name`; the prompt stays.
pub fn remove_input(wf: &mut Workflow, name: &str) -> Result<(), String> {
    if name == "prompt" {
        return Err("The prompt is what agents describe the image with: it stays.".into());
    }
    let before = wf.inputs.len();
    wf.inputs.retain(|i| i.name != name);
    if wf.inputs.len() == before { Err(format!("The workflow has no input {name}.")) } else { Ok(()) }
}

/// The stored form of `wf` (`workflows.json`).
pub fn to_stored(wf: &Workflow) -> Value {
    json!({
        "id": wf.id, "name": wf.name, "description": wf.description, "enabled": wf.enabled,
        "graph": wf.graph, "source": wf.source, "addedAt": wf.added_at, "steps": wf.steps, "lastTest": wf.last_test,
        "inputs": wf.inputs.iter().map(|i| json!({ "name": i.name, "node": i.node, "field": i.field, "kind": i.kind.as_str(), "default": i.default })).collect::<Vec<_>>(),
    })
}

/// A stored workflow read back; `None` for one that no longer reads (a hand edit), left out.
pub fn from_stored(v: &Value) -> Option<Workflow> {
    let s = |k: &str| v[k].as_str().map(str::to_owned);
    let graph = v["graph"].clone();
    if !graph.is_object() {
        return None;
    }
    let mut inputs = Vec::new();
    for i in v["inputs"].as_array()?.iter().take(MAX_INPUTS) {
        inputs.push(Input {
            name: i["name"].as_str()?.into(),
            node: i["node"].as_str()?.into(),
            field: i["field"].as_str()?.into(),
            kind: Kind::parse(i["kind"].as_str()?)?,
            default: i["default"].clone(),
        });
    }
    if !inputs.iter().any(|i| i.name == "prompt") {
        return None;
    }
    let wf = Workflow {
        id: s("id")?,
        name: s("name")?,
        description: s("description").unwrap_or_default(),
        enabled: v["enabled"].as_bool().unwrap_or(true),
        builtin: false,
        graph,
        inputs,
        source: s("source"),
        added_at: v["addedAt"].as_u64().unwrap_or(0),
        steps: v["steps"].as_u64(),
        last_test: v.get("lastTest").filter(|t| t.is_object()).cloned(),
    };
    check_meta(&wf).ok().map(|()| wf)
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
