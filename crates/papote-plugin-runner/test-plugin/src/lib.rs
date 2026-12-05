//! A tiny plugin backend for the runner's integration tests: the `papote:plugin` world, a few
//! MCP tools, and plain `std::fs` (which wasi-libc maps onto the pre-opened directories).
//!
//! Tools: `count` (in-memory state, to see it lost after a timeout), `spin` (never returns, to
//! hit the epoch deadline), `read` and `write` (a file by its path inside the component),
//! `notify` (pushes, a forbidden line and a stray print), `env` (its environment), `alloc`
//! (a fallible allocation of `mib` MiB, to meet the memory cap), `big` and `big_notify` (an
//! answer or a notification of `bytes` bytes, to meet the line limit), `trap` (`unreachable`)
//! and `exit` (`wasi:cli/exit`). The broker's: `fetch` (a `wasi:http` GET of `url`, with an
//! `authorization` header when given), `run`, `stream`, `start` and `kill`
//! (`papote:plugin/process`: to completion, streamed, and a program kept and killed), `secret`
//! (`papote:plugin/secrets`), `settings` (`papote:plugin/settings`) and `slot`
//! (`papote:plugin/slots`, sends `params` as the `slot.call` params), `slot_list` (the
//! same, `slot.list` through `slots.contributions`) and `claude` (`papote:plugin/claude`,
//! sends `params` as the `claude.status` params), `browser` (`papote:plugin/browser`, sends
//! `params` as the params of the core request `method`; also a handler of the same name, as a
//! view calls it, answering the core's answer or `{ "error": … }`), `browser_shot`
//! (`browser.screenshot` with `params`, returned as the Browser plugin's `screenshot` tool
//! returns it: a text item and an MCP `image` item whose `_meta["papote/path"]` is the saved
//! file), `terminal` (`papote:plugin/terminal`, as `browser`, also a handler of the same
//! name), `timer_set` and `timer_clear` (`papote:plugin/timers`: `id` every `every_ms`; each tick, the notification `papote/timer`,
//! pushes the `view.event` `ticked` `{ id, n }`, `n` counting this instance's ticks).
//! Methods `bad/*` answer off the protocol (another id, not JSON,
//! a request, nothing), for the runner's answer check.

use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

wit_bindgen::generate!({ path: "../wit", world: "plugin" });

use exports::papote::plugin::rpc::Guest;
use papote::plugin::{browser, claude, host, process, secrets, settings, slots, terminal, timers};

static COUNT: AtomicU64 = AtomicU64::new(0);
static TICKS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// The programs `start` kept for `kill`; dropped with the instance, which kills them.
    static CHILDREN: std::cell::RefCell<Vec<process::Child>> = const { std::cell::RefCell::new(Vec::new()) };
}

struct Plugin;

impl Guest for Plugin {
    fn handle(message: String) -> Option<String> {
        let Ok(request) = serde_json::from_str::<Value>(&message) else {
            return Some(error(Value::Null, -32700, "parse error"));
        };
        let method = request["method"].as_str().unwrap_or_default();
        if method == "papote/timer" {
            let n = TICKS.fetch_add(1, Ordering::SeqCst) + 1;
            let event = json!({ "jsonrpc": "2.0", "method": "view.event",
                "params": { "name": "ticked", "data": { "id": request["params"]["id"], "n": n } } });
            host::notify(&event.to_string());
            return None;
        }
        let id = request.get("id").cloned()?;
        // Answers off the protocol, which the runner must not relay as they are.
        match method {
            "bad/other-id" => {
                return Some(json!({ "jsonrpc": "2.0", "id": 4242, "result": {} }).to_string());
            }
            "bad/not-json" => return Some("not json at all".into()),
            "bad/request" => {
                return Some(json!({ "jsonrpc": "2.0", "id": id, "method": "x" }).to_string());
            }
            "bad/notification" => {
                return Some(json!({ "jsonrpc": "2.0", "method": "status.changed" }).to_string());
            }
            "bad/neither" => return Some(json!({ "jsonrpc": "2.0", "id": id }).to_string()),
            "bad/array" => return Some(json!([{ "jsonrpc": "2.0", "id": id }]).to_string()),
            "bad/silent" => return None,
            "good/multiline" => {
                return Some(format!(
                    "{{\"jsonrpc\":\"2.0\",\n\"id\":{id},\"result\":{{}}}}"
                ));
            }
            _ => {}
        }
        let answer = match method {
            "initialize" => json!({
                "protocolVersion": "2025-06-18",
                "serverInfo": { "name": "test-plugin", "version": "0.0.0" },
                "capabilities": { "tools": {} },
            }),
            "tools/list" => {
                let tools: Vec<Value> = [
                    "count",
                    "spin",
                    "read",
                    "write",
                    "notify",
                    "env",
                    "alloc",
                    "big",
                    "big_notify",
                    "trap",
                    "exit",
                    "fetch",
                    "run",
                    "stream",
                    "start",
                    "kill",
                    "secret",
                    "settings",
                    "slot",
                    "slot_list",
                    "claude",
                    "browser",
                    "browser_shot",
                    "terminal",
                    "timer_set",
                    "timer_clear",
                ]
                .iter()
                .map(|n| json!({ "name": n, "inputSchema": { "type": "object" } }))
                .collect();
                json!({ "tools": tools })
            }
            "tools/call" => call(&request["params"]),
            "terminal" => match ask_terminal(&request["params"]) {
                Ok(answer) => serde_json::from_str(&answer).unwrap_or(Value::Null),
                Err(e) => json!({ "error": e }),
            },
            "browser" => match ask_browser(&request["params"]) {
                Ok(answer) => serde_json::from_str(&answer).unwrap_or(Value::Null),
                Err(e) => json!({ "error": e }),
            },
            _ => return Some(error(id, -32601, "method not found")),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": answer }).to_string())
    }
}

/// The core request `args.method` with `args.params` (`{}` when absent), through `import`.
fn ask(args: &Value, import: fn(&str, &str) -> Result<String, String>) -> Result<String, String> {
    let params = match &args["params"] {
        Value::Null => json!({}),
        p => p.clone(),
    };
    import(
        args["method"].as_str().unwrap_or_default(),
        &params.to_string(),
    )
}

/// A `browser.*` request, through `papote:plugin/browser`.
fn ask_browser(args: &Value) -> Result<String, String> {
    ask(args, browser::request)
}

/// A `terminal.*` request, through `papote:plugin/terminal`.
fn ask_terminal(args: &Value) -> Result<String, String> {
    ask(args, terminal::request)
}

fn error(id: Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

fn text(t: impl Into<String>, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "isError": is_error })
}

fn call(params: &Value) -> Value {
    let args = &params["arguments"];
    let path = args["path"].as_str().unwrap_or_default();
    match params["name"].as_str().unwrap_or_default() {
        "count" => text(
            (COUNT.fetch_add(1, Ordering::SeqCst) + 1).to_string(),
            false,
        ),
        "spin" => spin(),
        "read" => io_reply(std::fs::read_to_string(path)),
        "write" => io_reply(
            std::fs::write(path, args["text"].as_str().unwrap_or_default())
                .map(|()| "written".to_owned()),
        ),
        "notify" => {
            println!("a stray print that must not reach the channel");
            host::notify(r#"{"jsonrpc":"2.0","id":99,"result":{}}"#);
            host::notify(r#"{"jsonrpc":"2.0","method":"status.changed","params":{"item":"n"}}"#);
            text("notified", false)
        }
        "env" => text(
            format!(
                "{}|{}|{}",
                std::env::var("PAPOTE_PLUGIN").unwrap_or_default(),
                std::env::var("PAPOTE_WORKSPACE").unwrap_or_default(),
                std::env::vars().count()
            ),
            false,
        ),
        "alloc" => alloc(args),
        // A text of `bytes` bytes: an answer that may be over the host's line limit.
        "big" => text("x".repeat(bytes(args)), false),
        "big_notify" => big_notify(args),
        // A trap other than the epoch deadline (`unreachable`).
        "trap" => std::process::abort(),
        // `wasi:cli/exit`, which ends the instance.
        "exit" => std::process::exit(3),
        "fetch" => reply(fetch(
            args["url"].as_str().unwrap_or_default(),
            args["authorization"].as_str(),
        )),
        "run" => run(args),
        "stream" => stream(args),
        "start" => start(args),
        "kill" => kill(),
        "secret" => reply(secrets::read(args["id"].as_str().unwrap_or_default())),
        "settings" => reply(settings::get()),
        "slot" => reply(slots::call(&args["params"].to_string())),
        "slot_list" => reply(slots::contributions(&args["params"].to_string())),
        "claude" => reply(claude::status(&args["params"].to_string())),
        "browser" => reply(ask_browser(args)),
        "browser_shot" => shot(&args["params"]),
        "terminal" => reply(ask_terminal(args)),
        "timer_set" => {
            let every = u32::try_from(args["every_ms"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX);
            reply(
                timers::set(args["id"].as_str().unwrap_or_default(), every)
                    .map(|()| "set".to_owned()),
            )
        }
        "timer_clear" => {
            timers::clear(args["id"].as_str().unwrap_or_default());
            text("cleared", false)
        }
        other => text(format!("no tool {other}"), true),
    }
}

/// A host call's answer as a tool's: its text, or its error as an error.
fn reply(result: Result<String, String>) -> Value {
    match result {
        Ok(value) => text(value, false),
        Err(e) => text(e, true),
    }
}

/// A file call's answer: its text, or the error's kind and message as an error.
fn io_reply(result: std::io::Result<String>) -> Value {
    match result {
        Ok(t) => text(t, false),
        Err(e) => text(format!("{:?}: {e}", e.kind()), true),
    }
}

/// Never returns, to hit the epoch deadline.
fn spin() -> Value {
    let mut n: u64 = 0;
    loop {
        n = std::hint::black_box(n.wrapping_add(1));
    }
}

/// A fallible allocation of `mib` MiB: a refused `memory.grow` is an error here, not a trap.
fn alloc(args: &Value) -> Value {
    let mib = args["mib"].as_u64().unwrap_or(1);
    let bytes = usize::try_from(mib)
        .unwrap_or(usize::MAX)
        .saturating_mul(1 << 20);
    let mut block: Vec<u8> = Vec::new();
    match block.try_reserve_exact(bytes) {
        Ok(()) => {
            block.resize(bytes, 1);
            text(format!("allocated {}", block.len() >> 20), false)
        }
        Err(e) => text(format!("refused: {e}"), true),
    }
}

/// A notification whose params hold `bytes` bytes, then a small one.
fn big_notify(args: &Value) -> Value {
    let big = json!({ "jsonrpc": "2.0", "method": "status.changed",
        "params": { "item": "x".repeat(bytes(args)) } });
    host::notify(&big.to_string());
    host::notify(r#"{"jsonrpc":"2.0","method":"status.changed","params":{"item":"n"}}"#);
    text("notified", false)
}

/// Runs a program to its end: `<exit code>|<stdout>`.
fn run(args: &Value) -> Value {
    match process::run(&command(args), args["stdin"].as_str().map(|s| s.as_bytes())) {
        Ok(out) => text(
            format!(
                "{:?}|{}",
                out.exit_code,
                String::from_utf8_lossy(&out.stdout)
            ),
            false,
        ),
        Err(e) => text(format!("{e:?}"), true),
    }
}

/// Spawns, writes `stdin` (then closes it), reads stdout as it comes to its end, and waits:
/// `<chunks>|<running after the first chunk>|<exit code>|<stdout>`.
fn stream(args: &Value) -> Value {
    let child = match process::spawn(&command(args)) {
        Ok(child) => child,
        Err(e) => return text(format!("{e:?}"), true),
    };
    if let Some(input) = args["stdin"].as_str()
        && let Err(e) = child.write_stdin(input.as_bytes())
    {
        return text(e, true);
    }
    child.close_stdin();
    let (mut chunks, mut out, mut running) = (0, Vec::new(), None);
    while let Some(bytes) = child.read_stdout(65_536, 20_000) {
        if bytes.is_empty() {
            continue;
        }
        chunks += 1;
        out.extend(bytes);
        running.get_or_insert_with(|| child.status().is_none());
    }
    let status = child.wait();
    text(
        format!(
            "{chunks}|{}|{:?}|{}",
            running.unwrap_or(false),
            status.exit_code,
            String::from_utf8_lossy(&out)
        ),
        false,
    )
}

/// Spawns a program, reads its first output, and keeps it for `kill`.
fn start(args: &Value) -> Value {
    match process::spawn(&command(args)) {
        Ok(child) => {
            let first = child.read_stdout(1024, 20_000).unwrap_or_default();
            CHILDREN.with(|c| c.borrow_mut().push(child));
            text(String::from_utf8_lossy(&first), false)
        }
        Err(e) => text(format!("{e:?}"), true),
    }
}

/// Kills the program `start` kept, then reads its stdout to the end, which comes only once its
/// whole tree is gone: `<exit code>|<killed>|<rest of stdout>`.
fn kill() -> Value {
    let Some(child) = CHILDREN.with(|c| c.borrow_mut().pop()) else {
        return text("nothing started", true);
    };
    let status = child.kill();
    let mut rest = Vec::new();
    while let Some(bytes) = child.read_stdout(65_536, 20_000) {
        if bytes.is_empty() {
            return text("the output did not end after the kill", true);
        }
        rest.extend(bytes);
    }
    text(
        format!(
            "{:?}|{}|{}",
            status.exit_code,
            status.killed,
            String::from_utf8_lossy(&rest)
        ),
        false,
    )
}

/// A GET of `url` through `wasi:http`: `<status>|<body>`, or the error as the host gave it.
fn fetch(url: &str, authorization: Option<&str>) -> Result<String, String> {
    use wasip2::http::outgoing_handler;
    use wasip2::http::types::{Fields, Method, OutgoingRequest, Scheme};
    use wasip2::io::streams::StreamError;
    let (scheme, rest) = if let Some(r) = url.strip_prefix("https://") {
        (Scheme::Https, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (Scheme::Http, r)
    } else {
        return Err(format!("not a URL: {url}"));
    };
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let headers = Fields::new();
    if let Some(value) = authorization {
        headers
            .append("authorization", value.as_bytes())
            .map_err(|e| format!("{e:?}"))?;
    }
    let request = OutgoingRequest::new(headers);
    let set = request.set_scheme(Some(&scheme)).is_ok()
        && request.set_authority(Some(authority)).is_ok()
        && request.set_path_with_query(Some(path)).is_ok()
        && request.set_method(&Method::Get).is_ok();
    if !set {
        return Err("cannot build the request".into());
    }
    let future = outgoing_handler::handle(request, None).map_err(|e| format!("{e:?}"))?;
    future.subscribe().block();
    let response = future
        .get()
        .ok_or("no response")?
        .map_err(|()| "taken twice")?
        .map_err(|e| format!("{e:?}"))?;
    let status = response.status();
    let body = response.consume().map_err(|()| "no body")?;
    let stream = body.stream().map_err(|()| "no stream")?;
    let mut bytes = Vec::new();
    loop {
        match stream.blocking_read(4096) {
            Ok(chunk) => bytes.extend(chunk),
            Err(StreamError::Closed) => break,
            Err(e) => return Err(format!("{e:?}")),
        }
    }
    Ok(format!("{status}|{}", String::from_utf8_lossy(&bytes)))
}

fn bytes(args: &Value) -> usize {
    usize::try_from(args["bytes"].as_u64().unwrap_or(0)).unwrap_or(usize::MAX)
}

export!(Plugin);

/// The `command` of a tool's arguments: `program`, `args`, `cwd`, `env`, a 20 s timeout.
fn command(args: &Value) -> process::Request {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let env = args["env"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                .collect()
        })
        .unwrap_or_default();
    process::Request {
        program: args["program"].as_str().unwrap_or_default().to_owned(),
        args: strings(&args["args"]),
        cwd: args["cwd"].as_str().map(str::to_owned),
        env,
        timeout_ms: Some(args["timeout_ms"].as_u64().map_or(20_000, |t| t as u32)),
    }
}

/// `browser.screenshot` with `params`, relayed as the Browser plugin's `screenshot` tool does
/// (piece 8): a line of text, then the image as an MCP `image` item, `data` and `mimeType` as
/// the core gave them and the saved file as `_meta["papote/path"]`.
fn shot(params: &Value) -> Value {
    let params = match params {
        Value::Null => json!({}),
        p => p.clone(),
    };
    let answer = match browser::request("browser.screenshot", &params.to_string()) {
        Ok(answer) => answer,
        Err(e) => return text(e, true),
    };
    let shot: Value = serde_json::from_str(&answer).unwrap_or(Value::Null);
    let line = format!(
        "Screenshot of {} ({}×{} {}), saved at {}",
        shot["url"].as_str().unwrap_or_default(),
        shot["width"],
        shot["height"],
        shot["mimeType"].as_str().unwrap_or_default(),
        shot["path"].as_str().unwrap_or_default(),
    );
    json!({ "content": [
        { "type": "text", "text": line },
        { "type": "image", "data": shot["data"], "mimeType": shot["mimeType"],
          "_meta": { "papote/path": shot["path"] } },
    ], "isError": false })
}
