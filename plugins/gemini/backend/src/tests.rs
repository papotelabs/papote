//! The protocol against a stand-in host: the CLI's version, the sign-in read from `~/.gemini`
//! (no value of a secret ever in an answer), the status feed's parsing, a failure of one source
//! leaving the others' handlers answering, and what every CLI provider's plugin shares (the
//! status read, the settings: `papote-cli-provider-plugin`'s scenarios).

use crate::auth::{active_account, env_names, selected_method};
use crate::cli::version_of;
use crate::folder::Folder;
use crate::jsonc;
use crate::plugin::{Gemini, Host};
use crate::service_status::{FEED_URL, PAGE_URL, parse};
use papote_cli_provider_plugin::testing::{self, Net, Rig, ask};
use papote_plugin_sdk::programs::{ProgramState, Request, RunError, RunOutput};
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
    state: ProgramState,
    run: Result<RunOutput, RunError>,
    files: HashMap<&'static str, Vec<u8>>,
    read_error: Option<String>,
    runs: Vec<Request>,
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
            state: ProgramState::Ready,
            run: version_ok(),
            files,
            read_error: None,
            runs: Vec::new(),
        }
    }
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn program_state(&mut self, name: &str) -> ProgramState {
        assert_eq!(name, "gemini");
        self.0.borrow().state
    }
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
}

struct Setup {
    host: Shared,
    net: Net,
}

impl Setup {
    fn of(fake: Fake) -> Self {
        Setup {
            host: Shared(Rc::new(RefCell::new(fake))),
            ..Setup::ready()
        }
    }
}

impl Rig for Setup {
    type Plugin = Gemini;
    const URL: &'static str = FEED_URL;
    const HOST: &'static str = "status.cloud.google.com";

    fn page() -> Vec<u8> {
        feed().into_bytes()
    }
    fn with_net(net: Net) -> Self {
        Setup {
            host: Shared::default(),
            net,
        }
    }
    fn net(&self) -> &Net {
        &self.net
    }
    fn plugin(&self) -> Gemini {
        Gemini::new(Box::new(self.host.clone()), Box::new(self.net.clone()))
    }
}

#[test]
fn serves_the_protocol_every_cli_provider_serves() {
    testing::protocol::<Setup>("gemini");
}

#[test]
fn never_runs_a_gemini_that_is_not_granted_or_not_there() {
    for (state, word) in [
        (ProgramState::NotGranted, "notGranted"),
        (ProgramState::Missing, "missing"),
    ] {
        let setup = Setup::of(Fake {
            state,
            ..Fake::default()
        });
        let mut s = setup.started();
        for params in [json!({}), json!({ "refresh": true })] {
            let cli = ask(&mut s, "cli.inspect", params)["result"]["cli"].clone();
            assert_eq!(
                cli,
                json!({ "found": false, "state": word, "version": null, "problem": null, "detectedAt": 1_000_000 })
            );
        }
        assert!(setup.host.0.borrow().runs.is_empty(), "{word}: no run");
    }
}

#[test]
fn reads_the_version_once_and_again_on_refresh() {
    let setup = Setup::ready();
    let mut s = setup.started();
    let cli = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(
        cli["result"]["cli"],
        json!({ "found": true, "state": "ready", "version": "0.21.0", "problem": null, "detectedAt": 1_000_000 })
    );
    ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(
        setup.host.0.borrow().runs.len(),
        1,
        "kept while the state stays"
    );
    ask(&mut s, "cli.inspect", json!({ "refresh": true }));
    let runs = &setup.host.0.borrow().runs;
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
fn detects_again_when_the_programs_state_changes_and_once_while_it_stays() {
    let setup = Setup::of(Fake {
        state: ProgramState::Missing,
        ..Fake::default()
    });
    let mut s = setup.started();
    // (the state Papote reports, the answer's state, runs so far, when the answer was detected):
    // the clock moves on 1 ms before each call; an unchanged state answers the kept detection.
    let steps = [
        (ProgramState::Missing, "missing", 0, 1_000_001),
        (ProgramState::Blocked, "blocked", 0, 1_000_002),
        (ProgramState::Ready, "ready", 1, 1_000_003),
        (ProgramState::Ready, "ready", 1, 1_000_003),
        (ProgramState::NotGranted, "notGranted", 1, 1_000_005),
    ];
    for (state, word, runs, at) in steps {
        setup.host.0.borrow_mut().state = state;
        setup.net.advance(1);
        let cli = ask(&mut s, "cli.inspect", json!({}))["result"]["cli"].clone();
        assert_eq!(
            (
                &cli["state"],
                &cli["detectedAt"],
                setup.host.0.borrow().runs.len()
            ),
            (&json!(word), &json!(at), runs),
        );
    }
}

#[test]
fn says_not_found_and_why_the_version_could_not_be_read() {
    let cli = |run: Result<RunOutput, RunError>| {
        let setup = Setup::of(Fake {
            run,
            ..Fake::default()
        });
        ask(&mut setup.started(), "cli.inspect", json!({}))["result"]["cli"].clone()
    };
    let missing = cli(Err(RunError::ProgramMissing("gemini".into())));
    assert_eq!(
        (missing["found"].clone(), missing["problem"].clone()),
        (json!(false), Value::Null)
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
}

#[test]
fn reads_the_sign_in_from_the_clis_files() {
    let setup = Setup::ready();
    let auth = ask(&mut setup.started(), "auth.read", json!({}))["result"]["auth"].clone();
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
    let answer = ask(&mut Setup::of(fake).started(), "auth.read", json!({}));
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
    let setup = Setup::of(Fake {
        files: HashMap::new(),
        ..Fake::default()
    });
    let auth = ask(&mut setup.started(), "auth.read", json!({}))["result"]["auth"].clone();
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
    let setup = Setup::of(Fake {
        read_error: Some("~/.gemini/settings.json cannot be read (denied)".into()),
        ..Fake::default()
    });
    let mut s = setup.started();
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
    let setup = Setup::with_net(Net::new(
        FEED_URL,
        Err("refused by the Papote sandbox: status.cloud.google.com".into()),
    ));
    let mut s = setup.started();
    assert!(ask(&mut s, "status.read", json!({})).get("error").is_some());
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["cli"]["found"],
        true
    );
}

#[test]
fn takes_no_params_to_read_the_sign_in() {
    let mut s = Setup::ready().server();
    assert_eq!(
        ask(&mut s, "auth.read", json!({ "x": 1 }))["error"]["code"],
        -32602
    );
}
