//! The Agent workflows screen's handlers: the list with what each needs that ComfyUI lacks, and,
//! for the person alone, adding a workflow exported in API format, replacing its file, naming it,
//! turning it on or off, choosing its inputs, testing and removing it. The built-in workflow can
//! be turned off and tested, never changed or removed.

use crate::handlers::by_person;
use crate::import;
use crate::jobs::{By, Job, new_job_id};
use crate::plugin::{ComfyUi, INFO_MS, QUICK};
use crate::store::MAX_WORKFLOWS;
use crate::workflow::{Workflow, check_value};
use crate::{api, comfy};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// The prompt a Test sends.
pub const TEST_PROMPT: &str = "A red apple on a wooden table by a window, soft daylight, photo";
/// The most node classes one list asks ComfyUI about.
const MAX_CLASSES: usize = 16;
/// File names a loader's field may hold: what a missing model looks like.
const MODEL_EXT: [&str; 6] = [".safetensors", ".ckpt", ".pt", ".pth", ".gguf", ".bin"];

fn bad(e: String) -> RpcError {
    RpcError::invalid_params(e)
}

fn failed(e: String) -> RpcError {
    RpcError::failed(e)
}

impl ComfyUi {
    pub fn workflow_handler(&mut self, method: &str, params: &Value, _out: &mut Outbox) -> Result<Value, RpcError> {
        if method == "workflows.list" {
            Args::new(params).only(&[]).map_err(bad)?;
            return Ok(self.workflows_list());
        }
        if !by_person(params) {
            return Err(RpcError::failed("Only the person can change the agent workflows, from the ComfyUI tab."));
        }
        match method {
            "workflows.add" => self.workflow_add(params),
            "workflows.replace" => self.workflow_replace(params),
            "workflows.update" => self.workflow_update(params),
            "workflows.remove" => self.workflow_remove(params),
            "workflows.addInput" => self.workflow_edit(params, &["id", "name", "node", "field"], |wf, a| {
                import::add_input(wf, a.string("name")?, a.string("node")?, a.string("field")?)
            }),
            "workflows.removeInput" => self.workflow_edit(params, &["id", "name"], |wf, a| import::remove_input(wf, a.string("name")?)),
            "workflows.literals" => {
                let args = Args::new(params);
                args.only(&["id"]).map_err(bad)?;
                let wf = self.find(args.string("id").map_err(bad)?)?;
                Ok(json!({ "literals": import::literals(wf) }))
            }
            "workflows.test" => self.workflow_test(params),
            other => Err(RpcError::new(-32601, format!("unknown method {other}"))),
        }
    }

    fn find(&self, id: &str) -> Result<&Workflow, RpcError> {
        self.workflow(id).ok_or_else(|| RpcError::failed(format!("There is no workflow {}.", api::cut(id, 40))))
    }

    fn find_mut(&mut self, id: &str, change: bool) -> Result<&mut Workflow, RpcError> {
        let wf = self.workflows.iter_mut().find(|w| w.id == id).ok_or_else(|| RpcError::failed(format!("There is no workflow {}.", api::cut(id, 40))))?;
        if change && wf.builtin {
            return Err(RpcError::failed("The built-in workflow cannot be changed: turn it off and add your own."));
        }
        Ok(wf)
    }

    /// Each workflow as the screen draws it, with what it needs that ComfyUI lacks (unknown, `null`, when ComfyUI does not answer).
    fn workflows_list(&mut self) -> Value {
        let up = comfy::stats(self.host.as_mut()).is_ok();
        // Kept while ComfyUI answers, for a minute at most: another installation may answer now.
        let now = self.host.now_ms();
        if !up || now.saturating_sub(self.info_at) > INFO_MS {
            self.object_info.clear();
        }
        if self.object_info.is_empty() {
            self.info_at = now;
        }
        let all = self.workflows.clone();
        let list: Vec<Value> = all
            .iter()
            .map(|wf| {
                let problems = if up { json!(self.problems(wf)) } else { Value::Null };
                let inputs: Vec<Value> = wf.inputs.iter().map(|i| json!({ "name": i.name, "node": i.node, "field": i.field, "kind": i.kind.as_str(), "default": i.default, "nodeClass": wf.class_of(&i.node) })).collect();
                json!({ "id": wf.id, "name": wf.name, "description": wf.description, "enabled": wf.enabled, "builtin": wf.builtin,
                    "source": wf.source, "addedAt": wf.added_at, "steps": wf.steps, "lastTest": wf.last_test,
                    "kept": wf.kept(), "forModel": wf.for_model(), "inputs": inputs, "problems": problems })
            })
            .collect();
        json!({ "workflows": list, "max": MAX_WORKFLOWS, "comfyUp": up })
    }

    /// `/api/object_info/<class>`, kept while ComfyUI answers.
    fn info(&mut self, class: &str) -> Option<Value> {
        if let Some(v) = self.object_info.get(class) {
            return Some(v.clone());
        }
        let url = format!("{}/api/object_info/{}", api::BASE, api::encode(class));
        let Ok((200, body)) = self.host.get(&url, api::MAX_BODY, QUICK) else { return None };
        let v: Value = serde_json::from_slice(&body).ok()?;
        self.object_info.insert(class.to_owned(), v.clone());
        Some(v)
    }

    /// What workflow `wf` needs that ComfyUI does not have: a node class, or a model file a loader names.
    fn problems(&mut self, wf: &Workflow) -> Vec<String> {
        let mut out = Vec::new();
        let mut classes: Vec<(String, Value)> =
            wf.graph.as_object().into_iter().flatten().map(|(_, n)| (n["class_type"].as_str().unwrap_or("").to_owned(), n["inputs"].clone())).collect();
        classes.sort_by(|a, b| a.0.cmp(&b.0));
        let mut asked = 0;
        let mut seen = std::collections::HashSet::new();
        for (class, inputs) in classes {
            let files: Vec<(String, String)> = inputs
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| v.as_str().filter(|s| MODEL_EXT.iter().any(|e| s.to_lowercase().ends_with(e))).map(|s| (k.clone(), s.to_owned())))
                .collect();
            if seen.contains(&class) && files.is_empty() {
                continue;
            }
            if !self.object_info.contains_key(&class) {
                if asked >= MAX_CLASSES {
                    break;
                }
                asked += 1;
            }
            seen.insert(class.clone());
            let Some(info) = self.info(&class) else { continue };
            let Some(node) = info.get(&class) else {
                out.push(format!("The node {} is not installed in ComfyUI.", api::cut(&class, 60)));
                continue;
            };
            for (field, file) in files {
                let spec = node["input"]["required"].get(&field).or_else(|| node["input"]["optional"].get(&field));
                let Some(choices) = spec.and_then(|s| s[0].as_array()) else { continue };
                if !choices.iter().any(|c| c.as_str() == Some(file.as_str())) {
                    out.push(format!("The model {} ({class}) is not in ComfyUI's models folder.", api::cut(&file, 80)));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Saves the workflows as changed from `before`: when they cannot be saved, they are put back
    /// as they were, so the same change can be tried again.
    fn save_list(&mut self, before: Vec<Workflow>) -> Result<Value, RpcError> {
        if let Err(e) = self.save_workflows() {
            self.workflows = before;
            return Err(failed(e));
        }
        Ok(self.workflows_list())
    }

    fn workflow_add(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["text", "id", "name", "description", "source"]).map_err(bad)?;
        if self.workflows.len() >= MAX_WORKFLOWS {
            return Err(failed(format!("There are {MAX_WORKFLOWS} workflows already: remove one first.")));
        }
        let id = args.string("id").map_err(bad)?.trim();
        if self.workflow(id).is_some() {
            return Err(failed(format!("A workflow has the id {id} already: choose another.")));
        }
        let now = self.host.now_ms();
        let wf = import::from_file(
            args.string("text").map_err(bad)?,
            id,
            args.string("name").map_err(bad)?.trim(),
            args.opt_string("description").map_err(bad)?.unwrap_or("").trim(),
            args.opt_string("source").map_err(bad)?,
            now,
        )
        .map_err(failed)?;
        let before = self.workflows.clone();
        self.workflows.push(wf);
        self.save_list(before)
    }

    /// A new file for workflow `id`: its name, description, switch and the inputs still found are kept.
    fn workflow_replace(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["id", "text", "source"]).map_err(bad)?;
        let id = args.string("id").map_err(bad)?;
        let now = self.host.now_ms();
        let old = self.find_mut(id, true)?.clone();
        let mut wf = import::from_file(args.string("text").map_err(bad)?, &old.id, &old.name, &old.description, args.opt_string("source").map_err(bad)?, now)
            .map_err(failed)?;
        wf.enabled = old.enabled;
        let mut dropped = Vec::new();
        for i in &old.inputs {
            if wf.input(&i.name).is_some() {
                continue;
            }
            if import::add_input(&mut wf, &i.name, &i.node, &i.field).is_err() {
                dropped.push(i.name.clone());
            }
        }
        let before = self.workflows.clone();
        *self.find_mut(id, true)? = wf;
        let mut list = self.save_list(before)?;
        list["dropped"] = json!(dropped);
        Ok(list)
    }

    fn workflow_update(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["id", "name", "description", "enabled", "defaults"]).map_err(bad)?;
        let id = args.string("id").map_err(bad)?;
        let changes_more = ["name", "description", "defaults"].iter().any(|k| args.get(k).is_some());
        let mut wf = self.find_mut(id, changes_more)?.clone();
        if let Some(on) = args.opt_bool("enabled").map_err(bad)? {
            wf.enabled = on;
        }
        if let Some(name) = args.opt_string("name").map_err(bad)? {
            wf.name = name.trim().to_owned();
        }
        if let Some(d) = args.opt_string("description").map_err(bad)? {
            wf.description = d.trim().to_owned();
        }
        if let Some(defaults) = args.get("defaults") {
            let defaults = defaults.as_object().ok_or_else(|| bad("defaults is an object of input names and values".into()))?;
            for (name, value) in defaults {
                let i = wf
                    .inputs
                    .iter_mut()
                    .find(|i| &i.name == name && i.name != "prompt")
                    .ok_or_else(|| bad(format!("The workflow has no input {}.", api::cut(name, 40))))?;
                i.default = if value.is_null() && i.name == "seed" { Value::Null } else { check_value(i, value).map_err(bad)? };
            }
        }
        import::check_meta(&wf).map_err(bad)?;
        let before = self.workflows.clone();
        *self.find_mut(id, false)? = wf;
        self.save_list(before)
    }

    fn workflow_remove(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["id"]).map_err(bad)?;
        let id = args.string("id").map_err(bad)?.to_owned();
        self.find_mut(&id, true)?;
        let before = self.workflows.clone();
        self.workflows.retain(|w| w.id != id);
        self.save_list(before)
    }

    fn workflow_edit(&mut self, params: &Value, known: &[&str], edit: impl FnOnce(&mut Workflow, &Args<'_>) -> Result<(), String>) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(known).map_err(bad)?;
        let id = args.string("id").map_err(bad)?;
        let mut wf = self.find_mut(id, true)?.clone();
        edit(&mut wf, &args).map_err(failed)?;
        let before = self.workflows.clone();
        *self.find_mut(id, true)? = wf;
        self.save_list(before)
    }

    /// Makes one image with the workflow's defaults and [`TEST_PROMPT`]; its outcome is kept on the workflow.
    fn workflow_test(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["id"]).map_err(bad)?;
        let wf = self.find(args.string("id").map_err(bad)?)?.clone();
        // The workflow's defaults, its seed included when the person fixed one.
        let image = self.new_image(wf.input("seed").is_some(), wf.fixed_seed());
        let default = |k: &str| wf.input(k).and_then(|i| i.default.as_u64());
        let job = Job {
            id: new_job_id(self.host.random()),
            created: self.host.now_ms(),
            by: By::Person,
            workflow: wf.id.clone(),
            workflow_name: wf.name.clone(),
            prompt: TEST_PROMPT.into(),
            width: default("width"),
            height: default("height"),
            steps: wf.steps,
            values: serde_json::Map::new(),
            images: vec![image],
            test: true,
            revision: Some(wf.revision()),
        };
        // A run the plugin could not keep is refused before ComfyUI is asked.
        crate::store::admit(&mut self.jobs, &job).map_err(failed)?;
        if comfy::stats(self.host.as_mut()).is_err() {
            return Err(failed("ComfyUI is not running: start it first.".into()));
        }
        let j = self.add_job(job).map_err(failed)?;
        self.submit(j, 0);
        let now = self.host.now_ms();
        self.record_test(j, now);
        self.save_jobs();
        Ok(self.summary(j, now))
    }
}

#[cfg(test)]
#[path = "workflow_handlers_tests.rs"]
mod tests;
