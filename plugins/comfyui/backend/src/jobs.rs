//! A run: one `generate` call (or a Test, or a variation from a card), its images, and how each
//! image moves on, read from ComfyUI's queue and history. ComfyUI's step progress comes only over
//! its WebSocket, which this plugin does not open: an image is told as waiting (with how many are
//! ahead), being made (since when) or ended, never with a step it did not read.

use crate::api::{Ended, FileRef, Queue, is_prompt_id};
use serde_json::{Map, Value, json};

/// How long a run may wait for ComfyUI to answer after it was started for it.
pub const START_WAIT_MS: u64 = 180_000;
/// How long a queued or running image may go unseen (not in the queue, no history) before it is
/// taken as lost: ComfyUI restarted, or someone cleared its history.
pub const LOST_MS: u64 = 20_000;
/// Why an image whose queueing went unanswered ended: ComfyUI may hold it, it never said.
pub const UNSURE: &str = "ComfyUI did not answer when this image was queued, and has not shown it since: it may still be made";

/// What ComfyUI's history says of a prompt not in its queue.
#[derive(Debug, Clone, PartialEq)]
pub enum Look {
    /// Not asked: the turn's time ran out first, or cut the request short. Nothing is learnt.
    Later,
    /// Asked with the whole time, and no answer that reads.
    Unread,
    /// It holds none.
    Absent,
    Ended(Ended),
}

/// [`Look`] for a prompt id.
pub type History<'a> = dyn FnMut(&str) -> Look + 'a;

/// Where one image is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Not queued yet: ComfyUI is starting.
    Waiting,
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Queued => "queued",
            State::Running => "running",
            State::Done => "done",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
        }
    }

    fn parse(s: &str) -> Option<State> {
        Some(match s {
            "waiting" => State::Waiting,
            "queued" => State::Queued,
            "running" => State::Running,
            "done" => State::Done,
            "failed" => State::Failed,
            "cancelled" => State::Cancelled,
            _ => return None,
        })
    }

    pub fn is_final(self) -> bool {
        matches!(self, State::Done | State::Failed | State::Cancelled)
    }
}

/// One image of a run: one prompt queued in ComfyUI under an id the plugin chose.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub prompt_id: String,
    pub seed: Option<u64>,
    pub state: State,
    /// How many prompts were ahead of it when last seen waiting in the queue.
    pub ahead: Option<u64>,
    pub queued_at: Option<u64>,
    pub started: Option<u64>,
    pub ended: Option<u64>,
    /// When it was last seen in the queue or the history.
    pub seen: Option<u64>,
    pub file: Option<FileRef>,
    pub error: Option<String>,
    /// When it was first sent to ComfyUI with no answer back: ComfyUI may hold it, so it is never
    /// sent again until its queue and history show it does not. `None` once ComfyUI answered.
    pub sent: Option<u64>,
    /// ComfyUI's output folder when the image was made: where its file is, whatever runs later.
    pub dir: Option<String>,
    /// A cancel was asked that ComfyUI could not confirm: never sent again, and cancelled once
    /// ComfyUI shows it holds it nowhere; made all the same if ComfyUI makes it.
    pub stop: bool,
}

impl Image {
    pub fn new(prompt_id: String, seed: Option<u64>) -> Image {
        Image {
            prompt_id,
            seed,
            state: State::Waiting,
            ahead: None,
            queued_at: None,
            started: None,
            ended: None,
            seen: None,
            file: None,
            error: None,
            sent: None,
            dir: None,
            stop: false,
        }
    }

    /// Takes how ComfyUI's history says it ended.
    pub fn take_ended(&mut self, ended: Ended, now: u64) {
        self.sent = None;
        match ended {
            Ended::Done { files, started, ended } => {
                self.started = started.or(self.started);
                self.ended = ended.or(Some(now));
                self.file = files.into_iter().next();
                let error = self.file.is_none().then(|| "ComfyUI finished but saved no image".to_owned());
                let state = if error.is_some() { State::Failed } else { State::Done };
                self.end(state, now, error);
            }
            Ended::Failed(why) => self.end(State::Failed, now, Some(why)),
            Ended::Cancelled => self.end(State::Cancelled, now, None),
        }
    }

    /// Seconds it took, from ComfyUI's start to its end, to a tenth.
    pub fn seconds(&self) -> Option<f64> {
        let (Some(a), Some(b)) = (self.started, self.ended) else { return None };
        Some((b.saturating_sub(a) as f64 / 100.0).round() / 10.0)
    }

    fn end(&mut self, state: State, now: u64, error: Option<String>) {
        self.state = state;
        self.ended.get_or_insert(now);
        self.error = error;
        self.ahead = None;
    }
}

/// Who asked for a run.
#[derive(Debug, Clone, PartialEq)]
pub enum By {
    Agent { conversation: Option<String>, title: Option<String> },
    Person,
}

/// One run.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub id: String,
    pub created: u64,
    pub by: By,
    pub workflow: String,
    pub workflow_name: String,
    pub prompt: String,
    pub width: Option<u64>,
    pub height: Option<u64>,
    pub steps: Option<u64>,
    /// The inputs as checked, the seed and the prompt apart: what is applied when an image is queued.
    pub values: Map<String, Value>,
    pub images: Vec<Image>,
    /// A Test of the workflow from the Agent workflows screen.
    pub test: bool,
    /// The workflow's [`crate::workflow::Workflow::revision`] when the run was made: a variation
    /// of a workflow changed since would not be the same settings.
    pub revision: Option<String>,
}

impl Job {
    pub fn is_final(&self) -> bool {
        self.images.iter().all(|i| i.state.is_final())
    }

    /// The image `n` (from 1) as the model names it: `<run>-<n>`.
    pub fn image_id(&self, n: usize) -> String {
        format!("{}-{}", self.id, n + 1)
    }

    pub fn to_stored(&self) -> Value {
        let (by, conversation, title) = match &self.by {
            By::Agent { conversation, title } => ("agent", conversation.clone(), title.clone()),
            By::Person => ("person", None, None),
        };
        json!({
            "id": self.id, "created": self.created, "by": by, "conversation": conversation, "title": title,
            "workflow": self.workflow, "workflowName": self.workflow_name, "prompt": self.prompt,
            "width": self.width, "height": self.height, "steps": self.steps, "values": self.values, "test": self.test, "revision": self.revision,
            "images": self.images.iter().map(|i| json!({
                "promptId": i.prompt_id, "seed": i.seed, "state": i.state.as_str(), "ahead": i.ahead, "queuedAt": i.queued_at,
                "started": i.started, "ended": i.ended, "seen": i.seen, "error": i.error.as_deref().map(|e| crate::api::cut(e, 900)),
                "sent": i.sent, "dir": i.dir, "stop": i.stop,
                "file": i.file.as_ref().map(|f| json!({ "filename": f.filename, "subfolder": f.subfolder, "type": f.kind })),
            })).collect::<Vec<_>>(),
        })
    }

    pub fn from_stored(v: &Value) -> Option<Job> {
        let s = |k: &str| v[k].as_str().map(str::to_owned);
        let mut images = Vec::new();
        for i in v["images"].as_array()?.iter().take(8) {
            let prompt_id = i["promptId"].as_str().filter(|p| is_prompt_id(p))?.to_owned();
            images.push(Image {
                prompt_id,
                seed: i["seed"].as_u64(),
                state: State::parse(i["state"].as_str()?)?,
                ahead: i["ahead"].as_u64(),
                queued_at: i["queuedAt"].as_u64(),
                started: i["started"].as_u64(),
                ended: i["ended"].as_u64(),
                seen: i["seen"].as_u64(),
                file: crate::api::file_ref(&i["file"]),
                error: i["error"].as_str().map(|e| crate::api::cut(e, 900)),
                sent: i["sent"].as_u64(),
                dir: i["dir"].as_str().filter(|d| d.len() <= 1024 && crate::api::plain_path(d) && crate::api::is_absolute(d)).map(str::to_owned),
                stop: i["stop"].as_bool().unwrap_or(false),
            });
        }
        let by = match v["by"].as_str() {
            Some("person") => By::Person,
            _ => By::Agent { conversation: s("conversation"), title: s("title") },
        };
        Some(Job {
            id: s("id").filter(|id| is_job_id(id))?,
            created: v["created"].as_u64()?,
            by,
            workflow: s("workflow")?,
            workflow_name: s("workflowName").unwrap_or_default(),
            prompt: s("prompt")?,
            width: v["width"].as_u64(),
            height: v["height"].as_u64(),
            steps: v["steps"].as_u64(),
            values: v["values"].as_object().cloned().unwrap_or_default(),
            images,
            test: v["test"].as_bool().unwrap_or(false),
            revision: s("revision").filter(|r| r.len() <= 32),
        })
    }

    /// Whether an agent of conversation `mine` asked for this run: what it may read or stop.
    pub fn is_of(&self, mine: Option<&str>) -> bool {
        matches!(&self.by, By::Agent { conversation: Some(c), .. } if Some(c.as_str()) == mine)
    }

    /// What a view draws of the run (the card, the tab's bar).
    pub fn summary(&self, now: u64) -> Value {
        let images: Vec<Value> = self
            .images
            .iter()
            .enumerate()
            .map(|(n, i)| {
                json!({ "id": self.image_id(n), "state": i.state.as_str(), "seed": i.seed, "ahead": i.ahead,
                    "startedAt": i.started, "seconds": i.seconds(), "error": i.error,
                    "file": i.file.as_ref().map(|f| json!({ "filename": f.filename, "subfolder": f.subfolder })) })
            })
            .collect();
        let title = match &self.by {
            By::Agent { title, .. } => title.clone(),
            By::Person => None,
        };
        json!({ "id": self.id, "created": self.created, "now": now, "byAgent": matches!(self.by, By::Agent { .. }), "title": title,
            "workflow": self.workflow, "workflowName": self.workflow_name, "prompt": self.prompt, "width": self.width,
            "height": self.height, "steps": self.steps, "test": self.test, "final": self.is_final(), "images": images })
    }

    /// Moves each queued or running image on from what ComfyUI says now: `queue` (none when
    /// ComfyUI did not answer) and `history` (the history entry of a prompt not in the queue).
    /// Answers whether anything changed.
    pub fn advance(&mut self, queue: Option<&Queue>, now: u64, history: &mut History<'_>) -> bool {
        let mut changed = false;
        for image in &mut self.images {
            if !matches!(image.state, State::Queued | State::Running) {
                continue;
            }
            let before = image.clone();
            match queue {
                None => {
                    if now.saturating_sub(image.seen.unwrap_or(now)) > LOST_MS {
                        image.end(State::Failed, now, Some("ComfyUI stopped answering while it made this image".into()));
                    }
                }
                Some(q) => {
                    if q.running.contains(&image.prompt_id) {
                        image.state = State::Running;
                        image.ahead = None;
                        image.started.get_or_insert(now);
                        image.seen = Some(now);
                        image.sent = None;
                    } else if let Some(at) = q.pending.iter().position(|id| *id == image.prompt_id) {
                        image.state = State::Queued;
                        image.ahead = Some((at + q.running.len()) as u64);
                        image.seen = Some(now);
                        image.sent = None;
                    } else {
                        let answer = history(&image.prompt_id);
                        let unseen = now.saturating_sub(image.seen.unwrap_or(now)) > LOST_MS;
                        let sent = image.sent.is_some();
                        match answer {
                            // Not asked: the image is looked at next turn, as it is now.
                            Look::Later => continue,
                            Look::Ended(ended) => image.take_ended(ended, now),
                            // Sent with no answer, and neither its queue nor its history holds it
                            // well after: ComfyUI never took it, so it may be sent again, unless
                            // it was cancelled meanwhile.
                            Look::Absent if sent && unseen && image.stop => {
                                image.sent = None;
                                image.end(State::Cancelled, now, None);
                            }
                            Look::Absent if sent && unseen => {
                                image.state = State::Waiting;
                                image.queued_at = None;
                                image.seen = None;
                                image.ahead = None;
                            }
                            _ if image.sent.is_some_and(|at| now.saturating_sub(at) > START_WAIT_MS) => {
                                let (state, why) = if image.stop { (State::Cancelled, None) } else { (State::Failed, Some(UNSURE.into())) };
                                image.sent = None;
                                image.end(state, now, why);
                            }
                            Look::Absent if !sent && unseen => {
                                image.end(State::Failed, now, Some("ComfyUI no longer knows this image: it may have restarted".into()));
                            }
                            Look::Unread if !sent && unseen => {
                                image.end(State::Failed, now, Some("ComfyUI stopped answering while it made this image".into()));
                            }
                            _ => {}
                        }
                    }
                }
            }
            // Being seen again is no change: only what a view draws is.
            let seen = image.seen;
            image.seen = before.seen;
            changed |= *image != before;
            image.seen = seen;
        }
        changed
    }
}

/// Whether `id` may name a run: `r` and 6 to 12 lowercase letters or digits.
pub fn is_job_id(id: &str) -> bool {
    id.len() >= 7 && id.len() <= 13 && id.starts_with('r') && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// A new run id from a random number.
pub fn new_job_id(random: u64) -> String {
    const ABC: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut out = String::from("r");
    for i in 0..7 {
        out.push(char::from(ABC[((random >> (i * 5)) & 31) as usize]));
    }
    out
}

/// A run and an image number from what a model sends: `r7k2m9q`, or `r7k2m9q-2` for its second image.
pub fn parse_run_ref(s: &str) -> Option<(String, Option<usize>)> {
    let s = s.trim();
    match s.split_once('-') {
        Some((run, n)) => {
            let n: usize = n.parse().ok().filter(|n| (1..=8).contains(n))?;
            is_job_id(run).then(|| (run.to_owned(), Some(n - 1)))
        }
        None => is_job_id(s).then(|| (s.to_owned(), None)),
    }
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
