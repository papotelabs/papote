//! The protocol against a stand-in host: the CLI's version, the sign-in read from `~/.gemini`
//! (no value of a secret ever in an answer), the status feed's parsing, the shared status read,
//! the settings, and a failure of one source leaving the others' handlers answering.

use crate::auth::{active_account, env_names, selected_method};
use crate::cli::{first_line, version_of};
use crate::folder::Folder;
use crate::jsonc;
use crate::plugin::{
    GET_TOTAL, Gemini, Host, REFRESH_DEFAULT, REFRESH_MAX, REFRESH_MIN, SHARE_MS, refresh_minutes,
};
use crate::service_status::{FEED_URL, PAGE_URL, parse};
use papote_plugin_sdk::Server;
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const CODE_ASSIST: &str = "deUeOEPYanfJ9w8cpyBJ";
const VERTEX: &str = "Z0FZJAMvEB4j3NbCJs6B";
const SECRET: &str = "AIzaSy-not-a-real-key-0123456789";

fn feed() -> String {
    json!([
        { "id": "a", "begin": "2026-12-17T08:00:00+00:00", "modified": "2026-12-17T09:00:00+00:00",
          "external_desc": "Gemini Code Assist users see elevated errors.", "severity": "medium",
          "status_impact": "SERVICE_DISRUPTION", "uri": "incidents/a",
          "most_recent_update": { "status": "SERVICE_OUTAGE", "text": "Newest" },
          "affected_products": [ { "title": "Gemini Code Assist", "id": CODE_ASSIST }, { "title": "Other", "id": "x" } ] },
        { "id": "b", "begin": "2026-12-01T08:00:00+00:00", "end": "2026-12-01T10:00:00+00:00",
          "external_desc": "Closed", "status_impact": "SERVICE_OUTAGE",
          "affected_products": [ { "id": VERTEX } ] },
        { "id": "c", "begin": "2026-12-17T07:00:00+00:00", "external_desc": "Unrelated product",
          "status_impact": "SERVICE_OUTAGE", "affected_products": [ { "id": "x" } ] }
    ])
    .to_string()
}

fn version_ok() -> Result<RunOutput, RunError> {
    Ok(RunOutput {
        exit_code: Some(0),
        stdout: b"0.21.0\n".to_vec(),
        ..RunOutput::default()
    })
}

struct Fake {
    run: Result<RunOutput, RunError>,
    files: HashMap<&'static str, Vec<u8>>,
    read_error: Option<String>,
    page: Result<(u16, Vec<u8>), String>,
    settings: Result<String, String>,
    now: u64,
    runs: Vec<Request>,
    fetched: usize,
}

impl Default for Fake {
    fn default() -> Self {
        let files = HashMap::from([
            (
                "settings.json",
                br#"{ // chosen by gemini
                  "security": { "auth": { "selectedType": "oauth-personal", }, }, }"#
                    .to_vec(),
            ),
            (
                "google_accounts.json",
                br#"{ "active": "me@example.com", "old": [] }"#.to_vec(),
            ),
            ("oauth_creds.json", b"{}".to_vec()),
        ]);
        Fake {
            run: version_ok(),
            files,
            read_error: None,
            page: Ok((200, feed().into_bytes())),
            settings: Ok("{}".into()),
            now: 1_000_000,
            runs: Vec::new(),
            fetched: 0,
        }
    }
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        let mut fake = self.0.borrow_mut();
        fake.runs.push(request.clone());
        fake.run.clone()
    }
    fn read(&mut self, name: &str, _max: u64) -> Result<Option<Vec<u8>>, String> {
        assert_ne!(name, "oauth_creds.json", "the cached sign-in is never read");
        let fake = self.0.borrow();
        if let Some(e) = &fake.read_error {
            return Err(e.clone());
        }
        Ok(fake.files.get(name).cloned())
    }
    fn is_file(&mut self, name: &str) -> Result<bool, String> {
        Ok(self.0.borrow().files.contains_key(name))
    }
    fn get(&mut self, url: &str, _max: usize) -> Result<(u16, Vec<u8>), String> {
        assert_eq!(url, FEED_URL);
        let mut fake = self.0.borrow_mut();
        fake.fetched += 1;
        fake.page.clone()
    }
    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now
    }
}

fn shared(fake: Fake) -> Shared {
    Shared(Rc::new(RefCell::new(fake)))
}

fn server(host: &Shared) -> Server<Gemini> {
    let settings = host.0.borrow().settings.clone();
    Server::new(Gemini::new(Box::new(host.clone()))).with_settings(move || settings.clone())
}

fn ask(server: &mut Server<Gemini>, method: &str, params: Value) -> Value {
    let message =
        json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
    let answer: Value = serde_json::from_str(&server.handle(&message).expect("an answer")).unwrap();
    assert_eq!(answer["id"], 7);
    assert!(
        answer.get("result").is_some() != answer.get("error").is_some(),
        "one of result and error: {answer}"
    );
    answer
}

fn started(host: &Shared) -> Server<Gemini> {
    let mut s = server(host);
    ask(
        &mut s,
        "initialize",
        json!({ "_meta": { "papote/settings": { "statusRefreshMinutes": 5 } } }),
    );
    s
}

#[test]
fn reads_the_version_once_and_again_on_look_again() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    let cli = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(
        cli["result"]["cli"],
        json!({ "found": true, "version": "0.21.0", "problem": null, "detectedAt": 1_000_000 })
    );
    ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(host.0.borrow().runs.len(), 1, "kept until Look again");
    ask(&mut s, "cli.inspect", json!({ "refresh": true }));
    let runs = &host.0.borrow().runs;
    assert_eq!(runs.len(), 2);
    assert_eq!(
        (runs[1].program.as_str(), runs[1].args.clone()),
        ("gemini", vec!["--version".to_owned()])
    );
    assert_eq!(runs[1].timeout_ms, Some(10_000));
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({ "refresh": "yes" }))["error"]["code"],
        -32602
    );
}

#[test]
fn says_not_found_and_why_the_version_could_not_be_read() {
    let cli = |run: Result<RunOutput, RunError>| {
        let host = shared(Fake {
            run,
            ..Fake::default()
        });
        ask(&mut started(&host), "cli.inspect", json!({}))["result"]["cli"].clone()
    };
    let missing = cli(Err(RunError::ProgramMissing("gemini".into())));
    assert_eq!(
        (missing["found"].clone(), missing["problem"].clone()),
        (json!(false), Value::Null)
    );
    let refused = cli(Err(RunError::NotGranted("gemini".into())));
    assert_eq!(refused["found"], false);
    assert!(
        refused["problem"]
            .as_str()
            .unwrap()
            .contains("not among the programs granted")
    );
    let failed = cli(Ok(RunOutput {
        exit_code: Some(1),
        stderr: b"\n'node' is not recognized as an internal or external command\r\n".to_vec(),
        ..RunOutput::default()
    }));
    assert_eq!(failed["found"], true);
    assert_eq!(
        failed["problem"],
        "gemini --version ended with exit code 1: 'node' is not recognized as an internal or external command"
    );
    let slow = cli(Ok(RunOutput {
        timed_out: true,
        ..RunOutput::default()
    }));
    assert_eq!(
        slow["problem"],
        "gemini --version did not answer within 10 s"
    );
    let mute = cli(Ok(RunOutput {
        exit_code: Some(0),
        stdout: b"hello".to_vec(),
        ..RunOutput::default()
    }));
    assert_eq!(mute["problem"], "gemini --version printed no version");
}

#[test]
fn finds_the_version_among_other_lines() {
    assert_eq!(
        version_of(b"Warning: x\nv0.22.0-preview.1\n").as_deref(),
        Some("0.22.0-preview.1")
    );
    assert_eq!(version_of(b"1\n"), None);
    assert_eq!(version_of(b"1.2.3; rm -rf"), None);
    assert_eq!(
        first_line(&"é".repeat(400).into_bytes())
            .unwrap()
            .chars()
            .count(),
        301
    );
    assert_eq!(first_line(b" \n\t\n"), None);
}

#[test]
fn reads_the_sign_in_from_the_clis_files() {
    let host = shared(Fake::default());
    let auth = ask(&mut started(&host), "auth.read", json!({}))["result"]["auth"].clone();
    assert_eq!(
        auth,
        json!({ "settingsFile": true, "selected": "oauth-personal", "settingsProblem": null,
                "googleSignIn": true, "account": "me@example.com", "envFile": null })
    );
}

#[test]
fn names_the_variables_of_env_and_never_their_values() {
    let mut fake = Fake::default();
    fake.files.insert(
        ".env",
        format!(
            "# keys\nexport GEMINI_API_KEY=\"{SECRET}\"\nGOOGLE_CLOUD_PROJECT=my-project # mine\nGOOGLE_GENAI_USE_VERTEXAI=false\nGOOGLE_GENAI_USE_GCA=True\nGOOGLE_API_KEY=\nOTHER=1\n"
        )
        .into_bytes(),
    );
    fake.files.insert(
        "settings.json",
        br#"{ "selectedAuthType": "gemini-api-key" }"#.to_vec(),
    );
    let host = shared(fake);
    let answer = ask(&mut started(&host), "auth.read", json!({}));
    let text = answer.to_string();
    assert!(
        !text.contains(SECRET) && !text.contains("my-project"),
        "{text}"
    );
    assert_eq!(answer["result"]["auth"]["selected"], "gemini-api-key");
    assert_eq!(
        answer["result"]["auth"]["envFile"],
        json!([
            "GEMINI_API_KEY",
            "GOOGLE_CLOUD_PROJECT",
            "GOOGLE_GENAI_USE_GCA"
        ])
    );
    assert_eq!(
        env_names(b"GEMINI_API_KEY=a\nGEMINI_API_KEY=\n"),
        Vec::<&str>::new()
    );
    assert_eq!(env_names(b"GEMINI_API_KEY='a b'"), ["GEMINI_API_KEY"]);
    assert_eq!(env_names(b"GEMINI_API_KEY=#nothing"), Vec::<&str>::new());
}

#[test]
fn no_folder_files_is_nothing_chosen_and_a_bad_settings_file_says_why() {
    let host = shared(Fake {
        files: HashMap::new(),
        ..Fake::default()
    });
    let auth = ask(&mut started(&host), "auth.read", json!({}))["result"]["auth"].clone();
    assert_eq!(
        auth,
        json!({ "settingsFile": false, "selected": null, "settingsProblem": null,
                "googleSignIn": false, "account": null, "envFile": null })
    );
    let bad = selected_method(b"{ nope").unwrap_err();
    assert!(
        bad.starts_with("settings.json is not valid JSON (") && bad.contains("line 1"),
        "{bad}"
    );
    assert_eq!(selected_method(b"").unwrap(), None);
    assert_eq!(selected_method("\u{feff}{}".as_bytes()).unwrap(), None);
    assert_eq!(
        selected_method(br#"{ "selectedAuthType": "<b>x</b>" }"#).unwrap(),
        None
    );
    assert!(selected_method(b"\xff").unwrap_err().contains("UTF-8"));
    assert_eq!(active_account(br#"{ "active": "not an address" }"#), None);
    assert_eq!(active_account(b"[]"), None);
}

#[test]
fn strips_comments_and_trailing_commas_but_not_inside_strings() {
    let text =
        "{ \"a\": \"http://x/*y*/\", /* c\n */ \"b\": [1, 2,], // end\n \"c\": \"\\\"//\", }";
    let v: Value = serde_json::from_str(&jsonc::strip(text)).unwrap();
    assert_eq!(v, json!({ "a": "http://x/*y*/", "b": [1, 2], "c": "\"//" }));
}

#[test]
fn a_failed_read_of_the_folder_leaves_the_rest_answering() {
    let host = shared(Fake {
        read_error: Some("~/.gemini/settings.json cannot be read (denied)".into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let auth = ask(&mut s, "auth.read", json!({}));
    assert_eq!(
        auth["error"]["message"],
        "~/.gemini/settings.json cannot be read (denied)"
    );
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["cli"]["version"],
        "0.21.0"
    );
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["result"]["status"]["indicator"],
        "major"
    );
}

#[test]
fn reads_a_real_folder_by_plain_names_only() {
    let root = std::env::temp_dir().join(format!("papote-gemini-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("settings.json"), "{}").unwrap();
    std::fs::write(root.join("big.json"), vec![b' '; 2048]).unwrap();
    let folder = Folder::new(&root);
    assert_eq!(
        folder.read("settings.json", 100).unwrap(),
        Some(b"{}".to_vec())
    );
    assert_eq!(folder.read("absent.json", 100).unwrap(), None);
    assert!(
        folder
            .read("big.json", 1024)
            .unwrap_err()
            .contains("larger than 1 KB")
    );
    assert!(folder.is_file("settings.json").unwrap());
    assert!(!folder.is_file("absent.json").unwrap());
    for bad in ["../x", "a/b", "a\\b", "..", "", "C:x"] {
        assert!(folder.read(bad, 100).is_err(), "{bad}");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn parses_the_open_incidents_of_the_watched_products() {
    let s = parse(feed().as_bytes()).unwrap();
    assert_eq!(s["indicator"], "major");
    assert_eq!(s["url"], PAGE_URL);
    assert_eq!(
        s["components"],
        json!([ { "name": "Gemini Code Assist", "status": "outage" },
                { "name": "Vertex Gemini API", "status": "operational" } ])
    );
    let incidents = s["incidents"].as_array().unwrap();
    assert_eq!(incidents.len(), 1, "closed and unrelated ones left out");
    assert_eq!(
        incidents[0],
        json!({ "name": "Gemini Code Assist users see elevated errors.", "status": "outage",
                "impact": "medium", "url": "https://status.cloud.google.com/incidents/a",
                "updatedAt": "2026-12-17T09:00:00+00:00", "latestUpdate": "Newest",
                "services": ["Gemini Code Assist"] })
    );
}

#[test]
fn a_quiet_feed_is_none_and_information_is_a_notice() {
    assert_eq!(parse(b"[]").unwrap()["indicator"], "none");
    let note = json!([ { "status_impact": "SERVICE_INFORMATION", "uri": "/evil", "external_desc": "n",
        "affected_products": [ { "id": VERTEX } ] } ]);
    let s = parse(note.to_string().as_bytes()).unwrap();
    assert_eq!(s["indicator"], "notice");
    assert_eq!(s["components"][1]["status"], "information");
    assert_eq!(s["incidents"][0]["url"], Value::Null);
    assert!(parse(b"<html>").unwrap_err().contains("no JSON"));
    assert!(parse(b"{}").unwrap_err().contains("not a list"));
}

#[test]
fn a_failed_status_feed_leaves_the_cli_answering() {
    let host = shared(Fake {
        page: Err("refused by the Papote sandbox: status.cloud.google.com".into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(
        status["error"]["message"],
        "refused by the Papote sandbox: status.cloud.google.com"
    );
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["cli"]["found"],
        true
    );
    host.0.borrow_mut().page = Ok((503, b"down".to_vec()));
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["error"]["message"],
        "status.cloud.google.com answered HTTP 503"
    );
}

#[test]
fn shares_a_recent_status_read_unless_asked_fresh() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["result"]["readAt"],
        1_000_000
    );
    host.0.borrow_mut().now += SHARE_MS - 1;
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["result"]["readAt"],
        1_000_000
    );
    assert_eq!(host.0.borrow().fetched, 1);
    ask(&mut s, "status.read", json!({ "fresh": true }));
    assert_eq!(host.0.borrow().fetched, 2);
    host.0.borrow_mut().now += SHARE_MS;
    ask(&mut s, "status.read", json!({}));
    assert_eq!(host.0.borrow().fetched, 3);
}

#[test]
fn the_total_budget_of_a_get_fits_in_the_handlers_limit() {
    assert!(GET_TOTAL < std::time::Duration::from_secs(15));
}

#[test]
fn reads_the_refresh_setting_and_tells_the_views_when_it_changes() {
    let key = "statusRefreshMinutes";
    assert_eq!(refresh_minutes(&json!({ key: 12 })), 12);
    assert_eq!(refresh_minutes(&json!({ key: REFRESH_MIN })), REFRESH_MIN);
    assert_eq!(refresh_minutes(&json!({ key: REFRESH_MAX })), REFRESH_MAX);
    assert_eq!(
        refresh_minutes(&json!({ key: REFRESH_MAX + 1 })),
        REFRESH_DEFAULT
    );
    assert_eq!(refresh_minutes(&json!({ key: "3" })), REFRESH_DEFAULT);
    let host = shared(Fake::default());
    let mut s = started(&host);
    assert!(s.outbox().messages().is_empty());
    let note = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": { key: 2 } } });
    assert_eq!(s.handle(&note.to_string()), None);
    assert_eq!(
        ask(&mut s, "settings.read", json!({}))["result"]["refreshMinutes"],
        2
    );
    let event: Value = serde_json::from_str(&s.outbox().messages()[0]).unwrap();
    assert_eq!(
        event["params"],
        json!({ "name": "settings", "data": { "refreshMinutes": 2 } })
    );
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    let mut s = server(&shared(Fake::default()));
    let init = ask(&mut s, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "gemini");
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert_eq!(
        ask(&mut s, "auth.read", json!({ "x": 1 }))["error"]["code"],
        -32602
    );
    assert!(s.handle("{").unwrap().contains("-32700"));
}
