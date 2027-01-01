//! What the model reads back: plain sentences, the facts first, then what to do next. The model
//! never sees an image, so a result says what was asked for and where it was saved, and tells it
//! to let the person judge.

use crate::jobs::{Image, Job, State};
use crate::tools::WAIT_S;

/// Said after every image made.
pub const BLIND: &str = "The person sees the image; you cannot. Say what was asked for, not what it shows, and let the person judge the result.";

fn size(job: &Job) -> String {
    match (job.width, job.height) {
        (Some(w), Some(h)) => format!("{w} × {h}"),
        _ => "the workflow's own size".into(),
    }
}

fn seconds(s: f64) -> String {
    let text = format!("{s:.1}");
    format!("{} s", text.trim_end_matches(".0"))
}

/// Where image `i` is now, in a few words.
pub fn where_is(i: &Image, now: u64) -> String {
    match i.state {
        State::Waiting => "waiting for ComfyUI to start, which can take a minute".into(),
        State::Queued => match i.ahead {
            Some(0) | None => "next in ComfyUI's queue".into(),
            Some(n) => format!("waiting in ComfyUI's queue, {n} ahead"),
        },
        State::Running => format!("being made for {}", seconds(now.saturating_sub(i.started.unwrap_or(now)) as f64 / 1000.0)),
        State::Done => "done".into(),
        State::Failed => format!("failed: {}", i.error.as_deref().unwrap_or("no reason given")),
        State::Cancelled => "cancelled".into(),
    }
}

/// What to do after a failure, from ComfyUI's words.
fn next_step(why: &str) -> &'static str {
    let w = why.to_lowercase();
    if w.contains("not in") || w.contains("value not in list") || w.contains("missing") || w.contains("not found") {
        "A model or a node this workflow needs is not installed in ComfyUI. Tell the person which one, or try another workflow from comfyui__list_workflows."
    } else if w.contains("out of memory") || w.contains("outofmemory") || w.contains("allocation") {
        "The graphics card ran out of memory. Try a smaller width and height, or one image at a time."
    } else if w.contains("stopped answering") || w.contains("restarted") {
        "Check with comfyui__status whether ComfyUI runs, then try again."
    } else {
        "Tell the person what ComfyUI said; they can look at it in the ComfyUI tab."
    }
}

/// The answer for a run that ended: one line per image, the prompt, and [`BLIND`].
pub fn ended(job: &Job, path_of: &dyn Fn(&Image) -> Option<String>) -> (String, bool) {
    let done: Vec<(usize, &Image)> = job.images.iter().enumerate().filter(|(_, i)| i.state == State::Done).collect();
    let mut lines = Vec::new();
    let total: f64 = done.iter().filter_map(|(_, i)| i.seconds()).fold(0.0, f64::max);
    if done.is_empty() {
        let failure = job.images.iter().find_map(|i| i.error.clone());
        return match failure {
            Some(why) => (format!("No image was made (run {}): {why}. {}", job.id, next_step(&why)), true),
            None => (format!("The run {} was cancelled: no image was made.", job.id), false),
        };
    }
    let count = if done.len() == 1 { "1 image".to_owned() } else { format!("{} images", done.len()) };
    let time = if total > 0.0 { format!(" in {}", seconds(total)) } else { String::new() };
    lines.push(format!("Made {count}{time} with {} ({}).", job.workflow_name, job.workflow));
    for (n, i) in job.images.iter().enumerate() {
        let id = job.image_id(n);
        match i.state {
            State::Done => {
                let file = path_of(i).unwrap_or_else(|| "ComfyUI's output folder".into());
                let seed = i.seed.map(|s| format!("; seed {s}")).unwrap_or_default();
                let steps = job.steps.map(|s| format!("; {s} steps")).unwrap_or_default();
                let took = i.seconds().map(|s| format!("; {}", seconds(s))).unwrap_or_default();
                lines.push(format!("Image {id}: saved to {file}; {}{seed}{steps}{took}.", size(job)));
            }
            _ => lines.push(format!("Image {id}: {}.", where_is(i, 0))),
        }
    }
    lines.push(format!("Prompt: \"{}\"", job.prompt));
    lines.push(BLIND.into());
    (lines.join("\n"), false)
}

/// The answer for a run still going.
pub fn going(job: &Job, now: u64) -> String {
    let state = job.images.iter().find(|i| !i.state.is_final()).map(|i| where_is(i, now)).unwrap_or_default();
    format!(
        "The run {id} is still going: {state}. The person sees its progress in the conversation. Call comfyui__status with run \"{id}\" to get the files when it ends; each call waits up to {WAIT_S} seconds.",
        id = job.id
    )
}

/// What ComfyUI answered: its version, and how many prompts run and wait in its queue (`None`
/// when the queue did not answer); an error when it is not running.
pub type ComfyState = Result<(Option<String>, Option<(usize, usize)>), String>;

/// The status of ComfyUI itself, for `status` without a run.
pub fn comfy_status(up: ComfyState, starting: bool, workflows: usize) -> String {
    match up {
        Ok((version, queue)) => {
            let v = version.map(|v| format!(" {v}")).unwrap_or_default();
            let busy = match queue {
                None => "Its queue could not be read, so whether it is busy is not known.".to_owned(),
                Some((0, 0)) => "It is idle.".to_owned(),
                Some((_, 0)) => "It is making an image; nothing waits.".to_owned(),
                Some((0, n)) => format!("{n} waiting in its queue."),
                Some((_, n)) => format!("It is making an image; {n} more wait in its queue."),
            };
            let on = if workflows == 1 { "1 workflow is".to_owned() } else { format!("{workflows} workflows are") };
            format!("ComfyUI{v} is running on this computer. {busy} {on} on for comfyui__generate (comfyui__list_workflows lists them).")
        }
        Err(_) if starting => "ComfyUI is starting on this computer; it answers in a minute or so. comfyui__generate queues its images until then.".into(),
        Err(_) => "ComfyUI is not running on this computer. comfyui__generate starts it when the person allows that in the ComfyUI tab; otherwise ask the person to start it there.".into(),
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
