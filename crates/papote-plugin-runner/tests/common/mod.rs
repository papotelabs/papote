//! The lab folder and a runner driven as the core drives it, shared by the runner's
//! integration tests.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::permissions::{FilePermissions, Permissions};
use papote_core::plugin::sandbox::{ResolvedPaths, StartConfig, StartInputs, start_config};
use papote_core::time::Timestamp;
use papote_process::{ChildStdin, Io, Spec, Supervised, spawn};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};

/// Longest wait for one line: the first start compiles the component (a debug build of
/// wasmtime is slow at it).
const LINE_WAIT: Duration = Duration::from_secs(120);

/// A folder laid out like a workspace and the plugin's folders, with a file outside them all.
pub struct Lab {
    dir: tempfile::TempDir,
}

impl Lab {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["ws/out", "home", "cache", "data", "compiled", "app"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        std::fs::write(dir.path().join("ws/a.txt"), "inside").unwrap();
        std::fs::write(dir.path().join("outside.txt"), "secret").unwrap();
        Self { dir }
    }

    pub fn path(&self, rest: &str) -> PathBuf {
        self.dir.path().join(rest)
    }

    /// The configuration for a plugin granted to read the workspace and write `ws/out`.
    pub fn config(&self) -> StartConfig {
        let grant = PluginGrant {
            plugin: PluginId::parse("demo").unwrap(),
            version: "1.0.0".into(),
            permissions: Permissions {
                files: FilePermissions {
                    read: vec!["${workspace}".into()],
                    write: vec!["${workspace}/out".into()],
                    cache: vec![],
                },
                ..Default::default()
            },
            program_paths: Default::default(),
            program_checks: Vec::new(),
            backend: papote_core::plugin::manifest::BackendKind::Wasm,
            component_sha256: None,
            pins_updates: true,
            added_at: Timestamp(1),
            allowed_tools: Default::default(),
            items: Default::default(),
            power: false,
        };
        let inputs = StartInputs {
            workspace: WorkspaceSlug::parse("acme").unwrap(),
            paths: ResolvedPaths {
                workspace: Some(self.path("ws")),
                home: Some(self.path("home")),
                cache: self.path("cache"),
                data: self.path("data"),
            },
            component: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/test-plugin.wasm"),
            compiled_root: self.path("compiled"),
            app_data: self.path("app"),
        };
        start_config(&grant, &inputs).unwrap()
    }
}

/// A running runner and what it wrote.
pub struct Runner {
    child: Supervised,
    stdin: ChildStdin,
    stdout: Lines<BufReader<papote_process::ChildStdout>>,
    stderr: Arc<Mutex<String>>,
    stderr_reader: tokio::task::JoinHandle<()>,
    /// Notifications seen while waiting for answers.
    pub notifications: Vec<Value>,
    /// The answer to the runner's own `secret.read` requests, as the core would give it:
    /// the value, or none to refuse.
    pub secret: Option<String>,
    /// The runner's other requests to the core (`settings.get`, `slot.call`), left
    /// unanswered, as a core that never answers would.
    pub unanswered: Vec<Value>,
    /// The answer to the runner's `grant.ask` (what a plugin reached that its grant does not
    /// list), as the core would give it; by default nobody can be asked.
    pub grant_answer: Value,
    /// The items the runner asked about, in order.
    pub grant_asks: Vec<String>,
    /// How long the core takes to answer a `grant.ask`: the person reading the card.
    pub grant_delay: Duration,
    /// The answers to the runner's `account.*` requests, by method, as the core would give
    /// them: `{ "result": … }` or `{ "error": … }`. A method absent is left unanswered.
    pub account_answers: Vec<(String, Value)>,
    /// The runner's `account.*` requests the core answered, in order.
    pub account_asks: Vec<Value>,
    next_id: u64,
}

impl Runner {
    pub async fn start(config: &StartConfig) -> Self {
        let spec = Spec::new(env!("CARGO_BIN_EXE_papote-plugin-runner"))
            .stdin(Io::Piped)
            .stdout(Io::Piped)
            .stderr(Io::Piped);
        let mut child = spawn(&spec).unwrap();
        let mut stdin = child.take_stdin().unwrap();
        let stdout = BufReader::new(child.take_stdout().unwrap()).lines();
        let mut err = child.take_stderr().unwrap();
        let stderr = Arc::new(Mutex::new(String::new()));
        let sink = stderr.clone();
        let stderr_reader = tokio::spawn(async move {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                sink.lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        });
        let line = serde_json::to_string(config).unwrap();
        stdin
            .write_all(format!("{line}\n").as_bytes())
            .await
            .unwrap();
        Self {
            child,
            stdin,
            stdout,
            stderr,
            stderr_reader,
            notifications: Vec::new(),
            secret: None,
            unanswered: Vec::new(),
            grant_answer: json!({ "answer": "unavailable" }),
            grant_asks: Vec::new(),
            grant_delay: Duration::ZERO,
            account_answers: Vec::new(),
            account_asks: Vec::new(),
            next_id: 1,
        }
    }

    /// Sends a request and waits for its answer, keeping the notifications seen meanwhile.
    pub async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.stdin
            .write_all(format!("{msg}\n").as_bytes())
            .await
            .unwrap();
        loop {
            let line = tokio::time::timeout(LINE_WAIT, self.stdout.next_line())
                .await
                .unwrap_or_else(|_| panic!("no answer to {method}; stderr: {}", self.log()))
                .unwrap()
                .unwrap_or_else(|| panic!("runner ended; stderr: {}", self.log()));
            let value: Value = serde_json::from_str(&line).unwrap();
            if value.get("id").is_none() {
                self.notifications.push(value);
                continue;
            }
            if value["method"] == "grant.ask" {
                if let Some(item) = value["params"]["params"]["item"].as_str() {
                    self.grant_asks.push(item.to_owned());
                }
                tokio::time::sleep(self.grant_delay).await;
                let answer = json!({ "jsonrpc": "2.0", "id": value["id"],
                    "result": self.grant_answer });
                self.stdin
                    .write_all(format!("{answer}\n").as_bytes())
                    .await
                    .unwrap();
                continue;
            }
            if value["method"] == "secret.read" {
                let answer = match &self.secret {
                    Some(v) => {
                        json!({ "jsonrpc": "2.0", "id": value["id"], "result": { "value": v } })
                    }
                    None => json!({ "jsonrpc": "2.0", "id": value["id"],
                        "error": { "code": -32001, "message": "no value" } }),
                };
                self.stdin
                    .write_all(
                        format!(
                            "{answer}
"
                        )
                        .as_bytes(),
                    )
                    .await
                    .unwrap();
                continue;
            }
            let method = value["method"].as_str().unwrap_or_default().to_owned();
            let answer = self.account_answers.iter().find(|(m, _)| *m == method);
            if let Some((_, answer)) = answer {
                let mut line = answer.clone();
                line["jsonrpc"] = json!("2.0");
                line["id"] = value["id"].clone();
                self.account_asks.push(value);
                self.send_raw(&line.to_string()).await;
                continue;
            }
            if value.get("method").is_some() {
                self.unanswered.push(value);
                continue;
            }
            assert_eq!(value["id"], id, "an answer to another request: {line}");
            return value;
        }
    }

    /// Sends a request and returns the next stdout line as written, whatever it is: for
    /// checking that nothing off the protocol reaches the core.
    pub async fn request_raw(&mut self, method: &str) -> String {
        let id = self.next_id;
        self.next_id += 1;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": {} });
        self.stdin
            .write_all(format!("{msg}\n").as_bytes())
            .await
            .unwrap();
        tokio::time::timeout(LINE_WAIT, self.stdout.next_line())
            .await
            .unwrap_or_else(|_| panic!("no answer to {method}; stderr: {}", self.log()))
            .unwrap()
            .unwrap_or_else(|| panic!("runner ended; stderr: {}", self.log()))
    }

    /// Writes `line` and a newline to the runner's stdin as it is: what a broken or hostile
    /// core could send.
    pub async fn send_raw(&mut self, line: &str) {
        self.stdin
            .write_all(format!("{line}\n").as_bytes())
            .await
            .unwrap();
    }

    /// The next stdout line, parsed: it must be JSON.
    pub async fn next_value(&mut self) -> Value {
        let line = tokio::time::timeout(LINE_WAIT, self.stdout.next_line())
            .await
            .unwrap_or_else(|_| panic!("no line; stderr: {}", self.log()))
            .unwrap()
            .unwrap_or_else(|| panic!("runner ended; stderr: {}", self.log()));
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON ({e}): {line}"))
    }

    /// Reads stdout for `wait` with no request under way, keeping each notification in
    /// [`Runner::notifications`]: what the plugin sends on its own clock. Returns how many came.
    pub async fn listen(&mut self, wait: Duration) -> usize {
        let end = tokio::time::Instant::now() + wait;
        let mut came = 0;
        while let Ok(line) = tokio::time::timeout_at(end, self.stdout.next_line()).await {
            let line = line
                .unwrap()
                .unwrap_or_else(|| panic!("runner ended; stderr: {}", self.log()));
            let value: Value = serde_json::from_str(&line).unwrap();
            assert!(value.get("id").is_none(), "not a notification: {line}");
            self.notifications.push(value);
            came += 1;
        }
        came
    }

    /// The id the next request gets.
    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Whether the log comes to hold `text` within a few seconds: stderr is read apart from
    /// stdout, so a line logged before an answer may arrive after it.
    pub async fn log_shows(&self, text: &str) -> bool {
        for _ in 0..100 {
            if self.log().contains(text) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }

    /// Waits for the runner to end on its own; its exit success and its log.
    pub async fn ended(mut self) -> (bool, String) {
        let status = tokio::time::timeout(LINE_WAIT, self.child.wait())
            .await
            .expect("the runner did not end")
            .unwrap();
        // stderr ends with the process: the reader has copied every byte once it returns.
        let reader = &mut self.stderr_reader;
        tokio::time::timeout(LINE_WAIT, reader)
            .await
            .expect("stderr did not close")
            .unwrap();
        (status.success(), self.log())
    }

    /// Calls a tool and returns its result (or the whole error answer).
    pub async fn tool(&mut self, name: &str, arguments: Value) -> Value {
        let answer = self
            .request(
                "tools/call",
                json!({ "name": name, "arguments": arguments }),
            )
            .await;
        answer.get("result").cloned().unwrap_or(answer)
    }

    pub fn log(&self) -> String {
        self.stderr.lock().unwrap().clone()
    }

    pub async fn stop(mut self) {
        drop(self.stdin);
        let ended = tokio::time::timeout(Duration::from_secs(10), self.child.wait()).await;
        assert!(ended.is_ok(), "the runner did not end when stdin closed");
    }

    /// Closes stdin and reads stdout to its end: the notifications sent before the runner
    /// ended (those kept by earlier requests are not repeated) and its exit success.
    pub async fn stop_with_notifications(mut self) -> (bool, Vec<Value>) {
        drop(self.stdin);
        let mut seen = Vec::new();
        while let Some(line) =
            tokio::time::timeout(Duration::from_secs(10), self.stdout.next_line())
                .await
                .expect("stdout did not close")
                .unwrap()
        {
            let value: Value = serde_json::from_str(&line).unwrap();
            if value.get("id").is_none() {
                seen.push(value);
            }
        }
        let status = tokio::time::timeout(Duration::from_secs(10), self.child.wait())
            .await
            .expect("the runner did not end when stdin closed")
            .unwrap();
        (status.success(), seen)
    }
}

pub fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap_or_default()
}

pub fn is_error(result: &Value) -> bool {
    result["isError"] == true
}
