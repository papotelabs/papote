//! The agent workflows: ComfyUI graphs in API format that turn words and numbers into images, each
//! with the inputs an agent may set. One is built in (Z-Image Turbo); the person adds others from
//! files exported with ComfyUI's Export (API) (`import.rs`). Text to image only: every workflow
//! has a `prompt` and saves images.

use serde_json::{Map, Value, json};

/// The id of the built-in workflow, and the default one.
pub const BUILTIN_ID: &str = "z-image-turbo";
/// The longest prompt or text input an agent may send, in characters.
pub const MAX_TEXT_INPUT: usize = 2000;
/// The size bounds of a width or height, in pixels, and the step they are rounded to.
pub const MIN_SIDE: u64 = 256;
pub const MAX_SIDE: u64 = 2048;
pub const SIDE_STEP: u64 = 16;
/// The largest seed: what a JSON number holds exactly.
pub const MAX_SEED: u64 = (1 << 53) - 1;
/// The prefix of the files the plugin's prompts save, in ComfyUI's output folder.
pub const FILE_PREFIX: &str = "papote";

/// What an input holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Integer,
    Number,
    Boolean,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Integer => "integer",
            Kind::Number => "number",
            Kind::Boolean => "boolean",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "text" => Kind::Text,
            "integer" => Kind::Integer,
            "number" => Kind::Number,
            "boolean" => Kind::Boolean,
            _ => return None,
        })
    }

    /// The kind of a literal value of the graph.
    pub fn of(v: &Value) -> Option<Kind> {
        match v {
            Value::String(_) => Some(Kind::Text),
            Value::Bool(_) => Some(Kind::Boolean),
            Value::Number(n) if n.is_u64() || n.is_i64() => Some(Kind::Integer),
            Value::Number(_) => Some(Kind::Number),
            _ => None,
        }
    }
}

/// One input an agent may set: which node's field it writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub name: String,
    pub node: String,
    pub field: String,
    pub kind: Kind,
    /// What the graph holds when the agent sends nothing; `Null` for the seed (random).
    pub default: Value,
}

/// One workflow agents may run.
#[derive(Debug, Clone, PartialEq)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub builtin: bool,
    pub graph: Value,
    pub inputs: Vec<Input>,
    /// The file it came from, as the person named it.
    pub source: Option<String>,
    pub added_at: u64,
    /// The sampler's steps, when the graph holds them.
    pub steps: Option<u64>,
    /// The last Test: `{ at, ok, seconds?, message? }`.
    pub last_test: Option<Value>,
}

/// The built-in Z-Image Turbo graph, as it worked on ComfyUI 0.50: 8 steps, about 10 s for 1024².
pub fn z_image_graph() -> Value {
    json!({
        "1": { "class_type": "UNETLoader", "inputs": { "unet_name": "z_image_turbo_bf16.safetensors", "weight_dtype": "default" } },
        "2": { "class_type": "ModelSamplingAuraFlow", "inputs": { "model": ["1", 0], "shift": 3 } },
        "3": { "class_type": "CLIPLoader", "inputs": { "clip_name": "qwen_3_4b.safetensors", "type": "lumina2" } },
        "4": { "class_type": "CLIPTextEncode", "inputs": { "text": "", "clip": ["3", 0] } },
        "5": { "class_type": "ConditioningZeroOut", "inputs": { "conditioning": ["4", 0] } },
        "6": { "class_type": "EmptySD3LatentImage", "inputs": { "width": 1024, "height": 1024, "batch_size": 1 } },
        "7": { "class_type": "KSampler", "inputs": { "model": ["2", 0], "seed": 0, "steps": 8, "cfg": 1, "sampler_name": "res_multistep",
            "scheduler": "simple", "positive": ["4", 0], "negative": ["5", 0], "latent_image": ["6", 0], "denoise": 1 } },
        "8": { "class_type": "VAELoader", "inputs": { "vae_name": "ae.safetensors" } },
        "9": { "class_type": "VAEDecode", "inputs": { "samples": ["7", 0], "vae": ["8", 0] } },
        "10": { "class_type": "SaveImage", "inputs": { "images": ["9", 0], "filename_prefix": FILE_PREFIX } }
    })
}

fn input(name: &str, node: &str, field: &str, kind: Kind, default: Value) -> Input {
    Input { name: name.into(), node: node.into(), field: field.into(), kind, default }
}

/// The built-in workflow, on or off as the person left it.
pub fn builtin(enabled: bool, last_test: Option<Value>) -> Workflow {
    Workflow {
        id: BUILTIN_ID.into(),
        name: "Z-Image Turbo · text to image".into(),
        description: "A fast general model for photos, illustrations and designs, good at following a detailed description and at short text in the picture. 1024 × 1024 by default.".into(),
        enabled,
        builtin: true,
        graph: z_image_graph(),
        inputs: vec![
            input("prompt", "4", "text", Kind::Text, json!("")),
            input("width", "6", "width", Kind::Integer, json!(1024)),
            input("height", "6", "height", Kind::Integer, json!(1024)),
            input("seed", "7", "seed", Kind::Integer, Value::Null),
        ],
        source: None,
        added_at: 0,
        steps: Some(8),
        last_test,
    }
}

impl Workflow {
    pub fn input(&self, name: &str) -> Option<&Input> {
        self.inputs.iter().find(|i| i.name == name)
    }

    /// The seed the person fixed for this workflow; `None` when it is random.
    pub fn fixed_seed(&self) -> Option<u64> {
        self.input("seed").and_then(|i| i.default.as_u64())
    }

    /// What its runs depend on, the graph and the inputs with their defaults, as a short text
    /// (FNV-1a of their JSON): it changes when either does. Not the seed's default: a variation
    /// takes a new seed whatever it is.
    pub fn revision(&self) -> String {
        let default = |i: &Input| if i.name == "seed" { Value::Null } else { i.default.clone() };
        let inputs: Vec<Value> = self.inputs.iter().map(|i| json!([i.name, i.node, i.field, i.kind.as_str(), default(i)])).collect();
        let text = json!([self.graph, inputs]).to_string();
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        format!("{hash:016x}")
    }

    /// The graph's class of node `id`.
    pub fn class_of(&self, node: &str) -> String {
        self.graph[node]["class_type"].as_str().unwrap_or("node").to_owned()
    }

    /// The graph to queue: `values` (by input name, checked) written into their nodes, the
    /// saving nodes' prefix set to [`FILE_PREFIX`].
    pub fn apply(&self, values: &Map<String, Value>) -> Value {
        let mut graph = self.graph.clone();
        for i in &self.inputs {
            let value = values.get(&i.name).cloned().unwrap_or_else(|| i.default.clone());
            if !value.is_null()
                && let Some(inputs) = graph.get_mut(&i.node).and_then(|n| n.get_mut("inputs")).and_then(Value::as_object_mut)
            {
                inputs.insert(i.field.clone(), value);
            }
        }
        for node in graph.as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
            if node["class_type"] == "SaveImage" && node["inputs"]["filename_prefix"].is_string() {
                node["inputs"]["filename_prefix"] = json!(FILE_PREFIX);
            }
        }
        graph
    }

    /// The literal values the graph keeps as saved (not an input): `steps 8, cfg 1, …`, the
    /// sampler's first, at most six named, the rest counted.
    pub fn kept(&self) -> String {
        let exposed = |node: &str, field: &str| self.inputs.iter().any(|i| i.node == node && i.field == field);
        let mut named = Vec::new();
        let mut rest = 0usize;
        let mut nodes: Vec<(&String, &Value)> = self.graph.as_object().map(|m| m.iter().collect()).unwrap_or_default();
        nodes.sort_by_key(|(id, n)| (!is_sampler(n["class_type"].as_str().unwrap_or("")), id.parse::<u64>().unwrap_or(u64::MAX)));
        for (id, node) in nodes {
            for (field, value) in node["inputs"].as_object().into_iter().flatten() {
                if exposed(id, field) || Kind::of(value).is_none() || field == "filename_prefix" {
                    continue;
                }
                if named.len() < 6 && is_sampler(node["class_type"].as_str().unwrap_or("")) {
                    named.push(format!("{field} {}", short(value)));
                } else {
                    rest += 1;
                }
            }
        }
        match (named.is_empty(), rest) {
            (true, 0) => String::new(),
            (true, n) => format!("{n} values kept as saved"),
            (false, 0) => named.join(", "),
            (false, n) => format!("{} and {n} more", named.join(", ")),
        }
    }

    /// The line `list_workflows` gives a model for this workflow.
    pub fn for_model(&self) -> String {
        let mut parts = Vec::new();
        let (w, h) = (self.input("width"), self.input("height"));
        for i in &self.inputs {
            if i.name == "height" && w.is_some() {
                continue;
            }
            parts.push(match i.name.as_str() {
                "prompt" => "prompt (text, required)".to_owned(),
                "width" if h.is_some() => format!(
                    "width, height (whole numbers {MIN_SIDE} to {MAX_SIDE}, default {} × {})",
                    show(&i.default),
                    h.map(|h| show(&h.default)).unwrap_or_default()
                ),
                "width" | "height" => format!("{} (whole number {MIN_SIDE} to {MAX_SIDE}, default {})", i.name, show(&i.default)),
                "seed" => match i.default.as_u64() {
                    // Fixed by the person: left out, it makes the same image again.
                    Some(seed) => format!("seed (whole number, default {seed}: give another for a new image)"),
                    None => "seed (whole number, random if left out)".to_owned(),
                },
                _ => format!("{} ({}, default {})", i.name, kind_words(i.kind), show(&i.default)),
            });
        }
        let steps = self.steps.map(|s| format!(" {s} steps.")).unwrap_or_default();
        format!("{}: {}. {}{steps} Inputs: {}.", self.id, self.name, self.description.trim_end_matches('.'), parts.join("; "))
    }
}

/// Whether a class samples (its literals are the ones a person tunes).
pub fn is_sampler(class: &str) -> bool {
    class.contains("Sampler") || class.contains("Guider") || class == "RandomNoise"
}

fn kind_words(k: Kind) -> &'static str {
    match k {
        Kind::Text => "text",
        Kind::Integer => "whole number",
        Kind::Number => "number",
        Kind::Boolean => "true or false",
    }
}

/// A value as a person or a model reads it: text quoted, `random` for none.
pub fn show(v: &Value) -> String {
    match v {
        Value::Null => "random".into(),
        Value::String(s) => format!("\"{}\"", crate::api::cut(s, 60)),
        other => other.to_string(),
    }
}

fn short(v: &Value) -> String {
    match v {
        Value::String(s) => crate::api::cut(s, 30),
        other => other.to_string(),
    }
}

/// Whether `id` may name a workflow: 1 to 40 lowercase letters, digits and `-`, a letter or digit first.
pub fn is_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty() && b.len() <= 40 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Whether `name` may name an input: 1 to 40 lowercase letters, digits and `_`, a letter first.
pub fn is_input_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty() && b.len() <= 40 && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

/// `value` checked for input `i`: `Err` says what to send instead. A width or height is rounded
/// to [`SIDE_STEP`]; text is cut of nothing, but refused past [`MAX_TEXT_INPUT`].
pub fn check_value(i: &Input, value: &Value) -> Result<Value, String> {
    let name = &i.name;
    match (i.name.as_str(), i.kind) {
        ("width" | "height", _) => {
            let n = value
                .as_u64()
                .filter(|n| (MIN_SIDE..=MAX_SIDE).contains(n))
                .ok_or_else(|| format!("{name} must be a whole number of pixels from {MIN_SIDE} to {MAX_SIDE}"))?;
            Ok(json!(((n + SIDE_STEP / 2) / SIDE_STEP * SIDE_STEP).clamp(MIN_SIDE, MAX_SIDE)))
        }
        ("seed", _) => value.as_u64().filter(|n| *n <= MAX_SEED).map(|n| json!(n)).ok_or_else(|| format!("{name} must be a whole number from 0 to {MAX_SEED}")),
        (_, Kind::Text) => match value.as_str() {
            Some(s) if s.chars().count() <= MAX_TEXT_INPUT => Ok(json!(s)),
            Some(_) => Err(format!("{name} holds at most {MAX_TEXT_INPUT} characters")),
            None => Err(format!("{name} must be text")),
        },
        (_, Kind::Integer) => value.as_i64().filter(|n| n.unsigned_abs() <= MAX_SEED).map(|n| json!(n)).ok_or_else(|| format!("{name} must be a whole number")),
        (_, Kind::Number) => value.as_f64().filter(|n| n.is_finite() && n.abs() <= 1e9).map(|n| json!(n)).ok_or_else(|| format!("{name} must be a number")),
        (_, Kind::Boolean) => value.as_bool().map(|b| json!(b)).ok_or_else(|| format!("{name} must be true or false")),
    }
}

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod tests;
