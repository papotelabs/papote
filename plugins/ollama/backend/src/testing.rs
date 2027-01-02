//! The tests' stand-in for the world: answers by URL (the real network and the real Ollama are
//! never touched), a table of runs as the core keeps it (started, read, stopped, forgotten), a
//! clock the test moves, and the data folder in memory.

use crate::api::{PS_URL, TAGS_URL, VERSION_URL};
use crate::host::{Answer, Host};
use crate::plugin::Ollama;
use papote_plugin_sdk::Server;
use papote_plugin_support::testing::ask;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;

pub const VERSION: &str = r#"{ "version": "0.5.7" }"#;

/// As Ollama 0.5 answers `/api/tags`, two models.
pub const TAGS: &str = r#"{ "models": [
  { "name": "llama3.2:latest", "model": "llama3.2:latest", "modified_at": "2026-12-10T09:12:44.123456789+01:00",
    "size": 2019393189, "digest": "a80c4f17acd5",
    "details": { "parent_model": "", "format": "gguf", "family": "llama", "families": ["llama"],
                 "parameter_size": "3.2B", "quantization_level": "Q4_K_M" } },
  { "name": "nomic-embed-text:latest", "modified_at": "2026-11-02T18:00:00Z", "size": 274302450,
    "details": { "format": "gguf", "family": "nomic-bert", "parameter_size": "137M", "quantization_level": "F16" } }
] }"#;

/// As Ollama answers `/api/ps`, one model loaded.
pub const PS: &str = r#"{ "models": [
  { "name": "llama3.2:latest", "model": "llama3.2:latest", "size": 3825205248, "digest": "a80c4f17acd5",
    "details": { "parameter_size": "3.2B", "quantization_level": "Q4_K_M" },
    "expires_at": "2026-12-17T14:38:31.83753+01:00", "size_vram": 3825205248, "context_length": 4096 }
] }"#;

pub fn ok(body: &str) -> Answer {
    Ok((200, body.as_bytes().to_vec()))
}

pub struct Fake {
    /// GET answers by URL.
    pub gets: HashMap<String, Answer>,
    /// POST answers by URL, in turn; the last one stays.
    pub posts: HashMap<String, VecDeque<Answer>>,
    /// Every request, as `GET url` or `POST url body`.
    pub asked: Vec<String>,
    /// The totals each GET was given.
    pub totals: Vec<Duration>,
    /// The totals each POST was given, with its URL.
    pub post_totals: Vec<(String, Duration)>,
    /// How long a request to a URL takes, ms: the clock moves on by it.
    pub spend: HashMap<String, u64>,
    /// The core's table of runs, and each run's log.
    pub runs: Vec<Value>,
    pub logs: HashMap<String, String>,
    /// The runs started so far: an id is never given twice, as the core's are not.
    pub started: u64,
    /// Every `run.*` request.
    pub run_calls: Vec<(String, Value)>,
    /// `run.start` refused with this.
    pub start_refusal: Option<String>,
    /// `run.stop` refused with this.
    pub stop_refusal: Option<String>,
    /// `run.read` refused with this.
    pub read_refusal: Option<String>,
    /// `run.list` refused (a view that does not act for the person).
    pub list_refused: bool,
    /// A timer's tick is being served: the host refuses `run.start` and `run.stop`, as Papote's does.
    pub ticking: bool,
    pub now: u64,
    pub files: HashMap<String, String>,
}

impl Default for Fake {
    fn default() -> Self {
        let gets = HashMap::from([
            (VERSION_URL.to_owned(), ok(VERSION)),
            (TAGS_URL.to_owned(), ok(TAGS)),
            (PS_URL.to_owned(), ok(PS)),
        ]);
        Fake {
            gets,
            posts: HashMap::new(),
            asked: Vec::new(),
            totals: Vec::new(),
            post_totals: Vec::new(),
            spend: HashMap::new(),
            runs: Vec::new(),
            logs: HashMap::new(),
            started: 0,
            run_calls: Vec::new(),
            start_refusal: None,
            stop_refusal: None,
            read_refusal: None,
            list_refused: false,
            ticking: false,
            now: 1_000_000,
            files: HashMap::new(),
        }
    }
}

#[derive(Clone, Default)]
pub struct Shared(pub Rc<RefCell<Fake>>);

impl Shared {
    pub fn get(&self, url: &str, answer: Answer) -> &Self {
        self.0.borrow_mut().gets.insert(url.to_owned(), answer);
        self
    }

    pub fn post(&self, url: &str, answer: Answer) -> &Self {
        self.0
            .borrow_mut()
            .posts
            .entry(url.to_owned())
            .or_default()
            .push_back(answer);
        self
    }

    /// POST answers to `url` from now on: `answer` alone, whatever was queued.
    pub fn post_only(&self, url: &str, answer: Answer) -> &Self {
        self.0.borrow_mut().posts.remove(url);
        self.post(url, answer)
    }

    pub fn asked(&self) -> Vec<String> {
        self.0.borrow().asked.clone()
    }

    /// The `run.*` methods asked, in order.
    pub fn run_methods(&self) -> Vec<String> {
        self.0
            .borrow()
            .run_calls
            .iter()
            .map(|(m, _)| m.clone())
            .collect()
    }

    pub fn run(&self, id: &str) -> Option<Value> {
        self.0.borrow().runs.iter().find(|r| r["id"] == id).cloned()
    }

    /// Adds `text` to run `id`'s log.
    pub fn print(&self, id: &str, text: &str) {
        let mut fake = self.0.borrow_mut();
        fake.logs.entry(id.to_owned()).or_default().push_str(text);
        let len = fake.logs[id].len() as u64;
        if let Some(run) = fake.runs.iter_mut().find(|r| r["id"] == id) {
            run["logBytes"] = json!(len);
        }
    }

    /// Ends run `id` in `state` with `code`.
    pub fn end(&self, id: &str, state: &str, code: Option<i64>) {
        let mut fake = self.0.borrow_mut();
        if let Some(run) = fake.runs.iter_mut().find(|r| r["id"] == id) {
            run["state"] = json!(state);
            if let Some(code) = code {
                run["exitCode"] = json!(code);
            }
        }
    }

    /// Puts a live run of `script` in the table, as one started before the component was.
    pub fn live(&self, id: &str, script: &str, started_at: u64) {
        self.0.borrow_mut().runs.push(json!({ "id": id, "script": script, "state": "running", "logBytes": 0, "startedAt": started_at, "owner": { "kind": "person" } }));
    }

    pub fn later(&self, ms: u64) {
        self.0.borrow_mut().now += ms;
    }
}

impl Host for Shared {
    fn get(&mut self, url: &str, _accept: &str, _max: usize, total: Duration) -> Answer {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(format!("GET {url}"));
        fake.totals.push(total);
        fake.now += fake.spend.get(url).copied().unwrap_or(0);
        fake.gets
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err(format!("the test gives no answer for {url}")))
    }

    fn post(&mut self, url: &str, body: &Value, total: Duration) -> Answer {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(format!("POST {url} {body}"));
        fake.post_totals.push((url.to_owned(), total));
        fake.now += fake.spend.get(url).copied().unwrap_or(0);
        let queue = fake.posts.entry(url.to_owned()).or_default();
        let answer = if queue.len() > 1 {
            queue.pop_front()
        } else {
            queue.front().cloned()
        };
        answer.unwrap_or_else(|| Err(format!("the test gives no answer for {url}")))
    }

    fn run(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let mut fake = self.0.borrow_mut();
        fake.run_calls.push((method.to_owned(), params.clone()));
        let id = params["run"].as_str().unwrap_or_default().to_owned();
        match method {
            "run.start" | "run.stop" if fake.ticking => {
                Err(format!("{method}: a timer's tick acts for no one"))
            }
            "run.list" if fake.list_refused => {
                Err("run.list: this view does not act for the person".into())
            }
            "run.list" => Ok(json!({ "runs": fake.runs })),
            "run.start" => {
                if let Some(why) = fake.start_refusal.clone() {
                    return Err(why);
                }
                let script = params["script"].as_str().unwrap_or_default();
                if let Some(live) = crate::runs::live(&fake.runs, script) {
                    return Err(format!(
                        "run.start: {script} is already running, as {}",
                        live["id"].as_str().unwrap_or_default()
                    ));
                }
                fake.started += 1;
                let id = format!("r{}", fake.started);
                let record = json!({ "id": id, "script": params["script"], "state": "running", "logBytes": 0, "startedAt": fake.now, "owner": { "kind": "person" } });
                fake.runs.push(record.clone());
                Ok(record)
            }
            // The core waits for the run's end; one already ended is answered as it is.
            "run.stop" => {
                if let Some(why) = fake.stop_refusal.clone() {
                    return Err(why);
                }
                let run = fake
                    .runs
                    .iter_mut()
                    .find(|r| r["id"] == id.as_str())
                    .ok_or_else(|| format!("run.stop: no run {id}"))?;
                if crate::runs::is_live(run) {
                    run["state"] = json!("stopped");
                }
                Ok(run.clone())
            }
            "run.read" => {
                if let Some(why) = fake.read_refusal.clone() {
                    return Err(why);
                }
                let run = fake
                    .runs
                    .iter()
                    .find(|r| r["id"] == id.as_str())
                    .cloned()
                    .ok_or_else(|| format!("run.read: no run {id}"))?;
                let log = fake.logs.get(&id).cloned().unwrap_or_default();
                let from = (params["cursor"].as_u64().unwrap_or(0) as usize).min(log.len());
                let to =
                    (from + params["maxBytes"].as_u64().unwrap_or(65536) as usize).min(log.len());
                Ok(
                    json!({ "chunks": [{ "stream": "stderr", "text": &log[from..to] }], "cursor": to, "dropped": 0, "run": run }),
                )
            }
            "run.forget" => {
                let run = fake
                    .runs
                    .iter()
                    .find(|r| r["id"] == id.as_str())
                    .ok_or_else(|| format!("run.forget: no run {id}"))?;
                if crate::runs::is_live(run) {
                    return Err(format!(
                        "run.forget: the run {id} is still going: stop it first"
                    ));
                }
                fake.runs.retain(|r| r["id"] != id.as_str());
                fake.logs.remove(&id);
                Ok(json!({}))
            }
            _ => Err(format!("no {method}")),
        }
    }

    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now
    }

    fn read_file(&mut self, name: &str) -> Result<Option<String>, String> {
        Ok(self.0.borrow().files.get(name).cloned())
    }

    fn write_file(&mut self, name: &str, text: Option<&str>) -> Result<(), String> {
        let mut fake = self.0.borrow_mut();
        match text {
            Some(text) => fake.files.insert(name.to_owned(), text.to_owned()),
            None => fake.files.remove(name),
        };
        Ok(())
    }
}

/// The plugin over `host`, spoken to as Papote does.
pub struct Setup {
    pub server: Server<Ollama>,
    host: Shared,
}

impl Setup {
    pub fn new() -> Setup {
        Setup::with(Shared::default())
    }

    pub fn with(host: Shared) -> Setup {
        Setup {
            server: Server::new(Ollama::new(Box::new(host.clone()))),
            host,
        }
    }

    /// The answer to `method` with `params`: its `result`, or its `error`.
    pub fn ask(&mut self, method: &str, params: Value) -> Value {
        ask(&mut self.server, method, params)
    }

    pub fn result(&mut self, method: &str, params: Value) -> Value {
        let answer = self.ask(method, params);
        assert!(answer.get("error").is_none(), "{method}: {answer}");
        answer["result"].clone()
    }

    pub fn error(&mut self, method: &str, params: Value) -> String {
        let answer = self.ask(method, params);
        answer["error"]["message"]
            .as_str()
            .unwrap_or_else(|| panic!("{method} did not fail: {answer}"))
            .to_owned()
    }

    /// One tick of the follow timer, as the runner delivers it (no one to act for: no run is
    /// started or stopped): the notifications queued so far.
    pub fn tick(&mut self) -> Vec<Value> {
        let tick = json!({ "jsonrpc": "2.0", "method": "papote/timer", "params": { "id": crate::plugin::FOLLOW } });
        self.host.0.borrow_mut().ticking = true;
        let answer = self.server.handle(&tick.to_string());
        self.host.0.borrow_mut().ticking = false;
        assert_eq!(answer, None);
        self.sent()
    }

    /// The notifications the messages so far queued, taken; and the timer changes.
    pub fn sent(&mut self) -> Vec<Value> {
        parsed(self.server.outbox().take())
    }

    pub fn timers(&mut self) -> Vec<papote_plugin_sdk::TimerChange> {
        self.server.outbox().take_timers()
    }
}

fn parsed(lines: Vec<String>) -> Vec<Value> {
    lines
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

impl Setup {
    /// The activities the tray was told of, oldest first, as `(method, params)`.
    pub fn tray() -> Vec<(String, Value)> {
        papote_plugin_sdk::background::take_sent()
            .iter()
            .map(|m| serde_json::from_str::<Value>(m).unwrap())
            .map(|m| {
                (
                    m["method"].as_str().unwrap().to_owned(),
                    m["params"].clone(),
                )
            })
            .collect()
    }
}

/// The `view.event`s of `sent` named `name`, their data.
pub fn events(sent: &[Value], name: &str) -> Vec<Value> {
    sent.iter()
        .filter(|m| m["method"] == "view.event" && m["params"]["name"] == name)
        .map(|m| m["params"]["data"].clone())
        .collect()
}

/// The notifications of `sent` of method `method`, their params.
pub fn notes(sent: &[Value], method: &str) -> Vec<Value> {
    sent.iter()
        .filter(|m| m["method"] == method)
        .map(|m| m["params"].clone())
        .collect()
}
