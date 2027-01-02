//! The agents' tools, as `tools/list` gives them (`comfyui__<name>` on the wire): plain words, so a
//! small text-only model that never heard of ComfyUI can use them. It sends words and numbers and
//! gets words back; it never sees an image. What each does is `plugin.rs`'s and `generate.rs`'s.

use crate::workflow::{BUILTIN_ID, MAX_SEED, MAX_SIDE, MAX_TEXT_INPUT, MIN_SIDE};
use serde_json::{Value, json};

/// The tools, in `tools/list`'s order; `plugin.json`'s `tools` lists the same.
pub const NAMES: [&str; 4] = ["generate", "list_workflows", "status", "cancel"];
/// The most images one call makes.
pub const MAX_COUNT: u64 = 4;
/// How long a tool waits for images, in seconds. The plugin answers one call at a time, so a
/// waiting tool holds the ComfyUI tab's and the cards' calls, which fail past 15 s: 10 s keeps
/// them answering. A longer run is followed with `status`.
pub const WAIT_S: u64 = 10;

pub fn list() -> Value {
    json!([
        {
            "name": "generate",
            "description": "Makes images from a description in words, with ComfyUI, an image program on this computer. You send text and get text back: the id of each image, the file it was saved to, its size and its seed. You cannot see the images; the person sees them in the conversation. Only prompt is required. Making an image takes about 10 seconds; when it takes longer, the answer says the run is still going and gives its id: call comfyui__status with that id to get the result. comfyui__list_workflows lists other ways to make images and the inputs each takes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "minLength": 1, "maxLength": MAX_TEXT_INPUT, "description": format!("What the image shows, in plain words: the subject, the place, the light, the style, the framing. English works best. 1 to {MAX_TEXT_INPUT} characters.") },
                    "workflow": { "type": "string", "description": format!("Which workflow makes the image, by its id from comfyui__list_workflows. Leave it out for the default, {BUILTIN_ID}.") },
                    "width": { "type": "integer", "minimum": MIN_SIDE, "maximum": MAX_SIDE, "description": format!("Width in pixels, {MIN_SIDE} to {MAX_SIDE}, rounded to a multiple of 16. Default 1024. Wide: 1344 × 768; tall: 768 × 1344.") },
                    "height": { "type": "integer", "minimum": MIN_SIDE, "maximum": MAX_SIDE, "description": format!("Height in pixels, {MIN_SIDE} to {MAX_SIDE}, rounded to a multiple of 16. Default 1024.") },
                    "seed": { "type": "integer", "minimum": 0, "maximum": MAX_SEED, "description": "The same seed with the same prompt and size makes the same image again. Leave it out for a new one, unless comfyui__list_workflows gives the workflow a default seed: that one is used then." },
                    "count": { "type": "integer", "minimum": 1, "maximum": MAX_COUNT, "description": format!("How many images to make, 1 to {MAX_COUNT}, each with its own seed. Default 1.") },
                    "inputs": { "type": "object", "additionalProperties": { "type": ["string", "number", "boolean"] }, "description": "The workflow's other inputs, by the names comfyui__list_workflows gives: { \"background\": \"white\" }. Most workflows need none." }
                },
                "required": ["prompt"],
                "additionalProperties": false
            }
        },
        {
            "name": "list_workflows",
            "description": "Lists the workflows comfyui__generate can use: each one's id, what it is good for, and the inputs it takes with their defaults.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "status",
            "description": format!("Without run: whether ComfyUI is running on this computer, and how busy it is. With run, the id comfyui__generate gave (like r7k2m9qa): where that run is. If it is still going, this waits up to {WAIT_S} seconds for it to end, then answers with its files; call it again if it is still going."),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "run": { "type": "string", "description": "The run's id, as comfyui__generate gave it." },
                    "wait": { "type": "boolean", "description": format!("Wait up to {WAIT_S} seconds for the run to end. Default true.") }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "cancel",
            "description": "Stops images that comfyui__generate is still making for this conversation: the run you name, or every run of this conversation still going. Only those images stop; whatever else ComfyUI is doing goes on.",
            "inputSchema": {
                "type": "object",
                "properties": { "run": { "type": "string", "description": "The run's id, as comfyui__generate gave it. Leave it out to stop every run of this conversation." } },
                "additionalProperties": false
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_names_the_tools_in_order_with_closed_schemas() {
        let tools = list();
        let names: Vec<&str> = tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, NAMES);
        for t in tools.as_array().unwrap() {
            assert_eq!(t["inputSchema"]["additionalProperties"], false, "{}", t["name"]);
            assert!(t["description"].as_str().unwrap().len() > 40);
        }
        assert_eq!(tools[0]["inputSchema"]["required"], json!(["prompt"]));
    }
}
