//! Requests Monitor sends the core, and their answers. A native backend writes a JSON-RPC
//! request on stdout with an id of its own; the core answers on stdin, a line with that id and a
//! `result` or an `error` (`crates/papote-plugin-host/src/client.rs`). The thread that asks
//! waits for the answer, which the stdin loop hands over ([`CoreAsk::deliver`]).

use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// The prefix of Monitor's request ids, apart from the core's numeric ones.
const ID_PREFIX: &str = "monitor-";

/// The requests waiting for their answer.
#[derive(Debug, Default)]
pub struct CoreAsk {
    next: AtomicU64,
    waiting: Mutex<HashMap<String, Sender<Value>>>,
}

impl CoreAsk {
    fn waiting(&self) -> MutexGuard<'_, HashMap<String, Sender<Value>>> {
        self.waiting.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Asks the core `method` with `params`, writing the request with `send`, and waits up to
    /// `wait` for its answer: the `result`, or the error's text (`-32001: the core is stopping`).
    pub fn ask(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
        send: impl FnOnce(String) -> std::io::Result<()>,
    ) -> Result<Value, String> {
        let id = format!("{ID_PREFIX}{}", self.next.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = mpsc::channel();
        self.waiting().insert(id.clone(), tx);
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(why) = send(line.to_string()) {
            self.waiting().remove(&id);
            return Err(format!("cannot write the request: {why}"));
        }
        let answer = rx.recv_timeout(wait);
        self.waiting().remove(&id);
        let answer = answer.map_err(|_| format!("no answer within {} s", wait.as_secs()))?;
        if let Some(error) = answer.get("error") {
            let code = error["code"].as_i64().unwrap_or(0);
            let message = error["message"].as_str().unwrap_or("no message");
            return Err(format!("{code}: {message}"));
        }
        Ok(answer.get("result").cloned().unwrap_or(Value::Null))
    }

    /// Hands `line` to the request it answers; `true` when it was such an answer (the stdin loop
    /// then serves nothing of it). Cheap while nothing waits.
    pub fn deliver(&self, line: &str) -> bool {
        if !line.contains(ID_PREFIX) || self.waiting().is_empty() {
            return false;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        if msg.get("method").is_some() {
            return false;
        }
        let Some(id) = msg["id"].as_str() else {
            return false;
        };
        let Some(tx) = self.waiting().remove(id) else {
            return false;
        };
        // The asker may have given up meanwhile: the answer is dropped then.
        let _ = tx.send(msg);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Asks on another thread, answering with `reply` built from the request's id.
    fn ask_answered(reply: impl Fn(&str) -> Value + Send + 'static) -> Result<Value, String> {
        let core = Arc::new(CoreAsk::default());
        let answering = Arc::clone(&core);
        core.ask(
            METHOD_FOR_TEST,
            json!({}),
            Duration::from_secs(5),
            move |line| {
                let req: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(req["method"], METHOD_FOR_TEST);
                let id = req["id"].as_str().unwrap().to_string();
                std::thread::spawn(move || {
                    assert!(answering.deliver(&reply(&id).to_string()));
                });
                Ok(())
            },
        )
    }

    const METHOD_FOR_TEST: &str = "processes.owners";

    #[test]
    fn an_answer_reaches_the_asker() {
        let got =
            ask_answered(|id| json!({ "jsonrpc": "2.0", "id": id, "result": { "processes": [] } }));
        assert_eq!(got, Ok(json!({ "processes": [] })));
    }

    #[test]
    fn an_error_is_its_code_and_message() {
        let got = ask_answered(
            |id| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32001, "message": "the core is stopping" } }),
        );
        assert_eq!(got, Err("-32001: the core is stopping".into()));
    }

    #[test]
    fn no_answer_in_time_is_an_error() {
        let core = CoreAsk::default();
        let got = core.ask("x", json!({}), Duration::from_millis(10), |_| Ok(()));
        assert!(got.unwrap_err().starts_with("no answer"));
        assert!(core.waiting().is_empty());
    }

    #[test]
    fn a_request_of_the_core_is_not_an_answer() {
        let core = CoreAsk::default();
        core.waiting().insert("monitor-0".into(), mpsc::channel().0);
        let call = json!({ "jsonrpc": "2.0", "id": "monitor-0", "method": "tools/list" });
        assert!(!core.deliver(&call.to_string()));
        assert!(!core.deliver(r#"{"jsonrpc":"2.0","id":7,"result":{}}"#));
    }
}
