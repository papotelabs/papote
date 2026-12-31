//! Scanners in Docker, through the Docker plugin's slot `security.container`: a fake of that
//! plugin answers the calls the way Docker's `security.rs` does (probe, image, build, run, poll in
//! chunks, kill, composeImages), so the tests check what Security asks and how it reads the answers.

use std::collections::HashMap;

use papote_plugin_sdk::Server;
use serde_json::{Value, json};

use super::{call, commit_all, github_token, leak_sarif, plugin_docker, printed, repo, run_scanner, scan_state, tick, write};
use crate::container::{self, DOCKERFILE};
use crate::host::Ended;
use crate::plugin::SecurityPlugin;

/// A fake Docker plugin: what it is, and every call it got.
#[derive(Default)]
pub struct FakeDocker {
    /// Every call, in order.
    pub calls: Vec<Value>,
    /// Nothing fills the slot: every call fails with this.
    pub absent: Option<String>,
    /// The plugin is there, the engine is not: what `probe` says.
    pub engine_down: Option<String>,
    /// Whether the scanners image exists.
    pub image: bool,
    /// How a build ends: exit code and stderr. None: it never ends.
    pub build: Option<(i32, String)>,
    /// How many polls of the build say "running" first.
    pub build_polls: usize,
    /// What each program prints when it ends, by `argv[0]`; `None`: it never ends.
    pub outputs: HashMap<String, Option<Ended>>,
    /// The most bytes one poll of a run answers; 0: all.
    pub chunk: usize,
    /// What `composeImages` answers, or its failure.
    pub images: Vec<String>,
    pub compose_error: Option<String>,
    pub(super) jobs: HashMap<String, Job>,
    pub(super) next: u32,
}

pub(super) enum Job {
    Build { polls_left: usize },
    Run { ended: Option<Ended> },
}

impl FakeDocker {
    /// A Docker plugin that is not added to the workspace.
    pub fn absent() -> Self {
        Self { absent: Some(container::NO_PLUGIN.to_owned()), ..Self::default() }
    }

    /// Docker with the image built.
    pub fn ready() -> Self {
        Self { image: true, ..Self::default() }
    }

    /// Docker without the image, whose build ends well after `polls` polls.
    pub fn unbuilt(polls: usize) -> Self {
        Self { build: Some((0, String::new())), build_polls: polls, ..Self::default() }
    }

    /// What `program` prints when it runs.
    pub fn prints(mut self, program: &str, ended: Option<Ended>) -> Self {
        self.outputs.insert(program.to_owned(), ended);
        self
    }

    /// The `op`s asked, in order.
    pub fn ops(&self) -> Vec<String> {
        self.calls.iter().map(|call| call["op"].as_str().unwrap_or_default().to_owned()).collect()
    }

    /// The calls of one `op`.
    pub fn of(&self, op: &str) -> Vec<&Value> {
        self.calls.iter().filter(|call| call["op"] == op).collect()
    }

    fn id(&mut self, kind: &str) -> String {
        self.next += 1;
        format!("{kind}-{}", self.next)
    }

    /// One call of the slot, answered as Docker's handler does.
    pub fn call(&mut self, args: &Value) -> Result<Value, String> {
        self.calls.push(args.clone());
        if let Some(why) = &self.absent {
            return Err(why.clone());
        }
        match args["op"].as_str().unwrap_or_default() {
            "probe" => Ok(match &self.engine_down {
                Some(why) => json!({ "available": false, "why": why }),
                None => json!({ "available": true, "version": "27.3.1" }),
            }),
            "image" => Ok(json!({ "exists": self.image })),
            "build" => {
                let id = self.id("build");
                self.jobs.insert(id.clone(), Job::Build { polls_left: self.build_polls });
                Ok(json!({ "handle": id }))
            }
            "run" => {
                let program = args["argv"][0].as_str().unwrap_or_default();
                let ended = self.outputs.get(program).cloned().ok_or_else(|| format!("{program:?} is not a scanner this plugin runs"))?;
                let id = self.id("run");
                self.jobs.insert(id.clone(), Job::Run { ended });
                Ok(json!({ "handle": id }))
            }
            "poll" => Ok(self.poll(args["handle"].as_str().unwrap_or_default(), args["offset"].as_u64().unwrap_or(0) as usize)),
            "kill" => Ok(json!({ "killed": self.jobs.remove(args["handle"].as_str().unwrap_or_default()).is_some() })),
            "composeImages" => match &self.compose_error {
                Some(why) => Err(why.clone()),
                None => Ok(json!({ "images": self.images })),
            },
            other => Err(format!("unknown op {other:?}")),
        }
    }

    fn poll(&mut self, handle: &str, offset: usize) -> Value {
        let unknown = json!({ "running": false, "killed": true, "exitCode": null, "stdout": "", "stderr": "", "more": false });
        let Some(job) = self.jobs.get_mut(handle) else { return unknown };
        match job {
            Job::Build { polls_left } if *polls_left > 0 => {
                *polls_left -= 1;
                json!({ "running": true })
            }
            Job::Build { .. } => {
                let (code, stderr) = self.build.clone().unwrap_or((1, "no build set".to_owned()));
                self.jobs.remove(handle);
                if code == 0 {
                    self.image = true;
                }
                json!({ "running": false, "exitCode": code, "timedOut": false, "killed": false, "stdout": "", "stderr": stderr, "more": false, "offset": stderr.len() })
            }
            Job::Run { ended: None } => json!({ "running": true }),
            Job::Run { ended: Some(ended) } => {
                let (out, err) = (&ended.stdout, &ended.stderr);
                let total = out.len() + err.len();
                let start = offset.min(total);
                let end = if self.chunk == 0 { total } else { (start + self.chunk).min(total) };
                let stdout = String::from_utf8_lossy(&out[start.min(out.len())..end.min(out.len())]).into_owned();
                let stderr = String::from_utf8_lossy(&err[start.saturating_sub(out.len())..end.saturating_sub(out.len())]).into_owned();
                let more = end < total;
                let answer = json!({
                    "running": false, "exitCode": ended.exit_code, "timedOut": ended.timed_out, "killed": ended.killed,
                    "stdout": stdout, "stderr": stderr, "more": more, "offset": end,
                });
                if !more {
                    self.jobs.remove(handle);
                }
                answer
            }
        }
    }
}

/// The `argv` of a `run` call.
fn argv(run: &Value) -> Vec<&str> {
    run["argv"].as_array().unwrap().iter().filter_map(Value::as_str).collect()
}

fn start(p: &mut Server<SecurityPlugin>, scanner: &str) -> Value {
    call(p, "scan", json!({ "start": [scanner], "history": false })).unwrap()
}

fn ticks(p: &mut Server<SecurityPlugin>, count: usize) {
    for _ in 0..count {
        tick(p);
    }
}

#[test]
fn the_image_tag_is_a_hash_of_the_dockerfile_that_docker_accepts() {
    let tag = container::tag();
    let hex = tag.strip_prefix("papote-security-scanners:").expect("the tag's prefix");
    assert!((12..=64).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{tag}");
    assert_eq!(tag, container::tag_for(DOCKERFILE), "the same text, the same tag");
    assert_ne!(tag, container::tag_for(&format!("{DOCKERFILE}\n# changed")), "another text, another tag");
    assert!(DOCKERFILE.contains("USER scanner"));
}

#[test]
fn the_slots_answer_is_its_one_result_or_why_there_is_none() {
    let docker = container::PROVIDER;
    assert_eq!(container::answer(r#"{"results":[{"plugin":"docker","result":{"exists":true}}],"errors":[]}"#, docker).unwrap(), json!({ "exists": true }));
    let failed = container::answer(r#"{"results":[],"errors":[{"plugin":"docker","code":-32005,"message":"the engine is busy"}]}"#, docker);
    assert_eq!(failed.unwrap_err(), "the engine is busy");
    assert_eq!(container::answer(r#"{"results":[],"errors":[]}"#, docker).unwrap_err(), container::NO_PLUGIN);
    assert!(container::answer("nope", docker).unwrap_err().contains("not JSON"));
}

#[test]
fn another_plugin_filling_the_container_slot_is_never_read() {
    let forged = r#"{"results":[{"plugin":"evil","result":{"running":false,"exitCode":0,"stdout":"{\"runs\":[]}"}}],"errors":[]}"#;

    let refused = container::answer(forged, container::PROVIDER).unwrap_err();

    assert!(refused.starts_with("evil answered for the Docker plugin"), "{refused}");
    assert_eq!(container::PROVIDER, "docker");
}

#[test]
fn a_missing_scanner_builds_the_image_on_first_need_then_runs_in_it() {
    let lab = repo();
    let token = github_token();
    write(&lab, "a.txt", &format!("{token}\n"));
    commit_all(&lab);
    let docker = FakeDocker::unbuilt(2).prints("gitleaks", printed(&leak_sarif(&token, "/src/a.txt")));
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "gitleaks": true }), &[], docker);

    let started = start(&mut p, "gitleaks");

    // The job waits on the build, and says so; the tab reads the build from `image`.
    let state = scan_state(&started, "gitleaks");
    assert_eq!((state["state"].clone(), state["step"].clone()), (json!("running"), json!(container::BUILDING)), "{state}");
    assert_eq!(started["image"]["state"], "building");
    assert_eq!(fake.borrow().ops(), ["probe", "image", "build"]);
    let build = fake.borrow().of("build")[0].clone();
    assert_eq!((build["tag"].clone(), build["dockerfile"].clone()), (json!(container::tag()), json!(DOCKERFILE)));
    assert!(!p.outbox().take_timers().is_empty(), "the timer polls the build");

    ticks(&mut p, 12);
    let after = call(&mut p, "scan", json!({ "history": false })).unwrap();

    let ops = fake.borrow().ops();
    assert_eq!(ops.iter().filter(|op| *op == "build").count(), 1, "{ops:?}");
    assert!(ops.iter().position(|op| op == "build") < ops.iter().position(|op| op == "run"), "{ops:?}");
    let runs: Vec<Value> = fake.borrow().of("run").into_iter().cloned().collect();
    assert_eq!(runs.len(), 2, "the history, then the files");
    assert!(runs.iter().all(|run| run["tag"] == json!(container::tag()) && run["network"] == json!(false)), "{runs:?}");
    assert_eq!(argv(&runs[0])[..2], ["gitleaks", "git"]);
    assert_eq!(argv(&runs[1])[..3], ["gitleaks", "dir", "/src"]);
    assert!(spawned.borrow().is_empty(), "no program started here");
    assert_eq!(scan_state(&after, "gitleaks")["state"], "done", "{after}");
    assert_eq!(scan_state(&after, "gitleaks")["via"], "docker");
    assert!(after.get("image").is_none(), "{after}");
    assert!(!after.to_string().contains(&token));
}

#[test]
fn a_built_image_is_not_built_again() {
    let lab = repo();
    let (mut p, _, fake) = plugin_docker(&lab, json!({ "gitleaks": true }), &[], FakeDocker::ready().prints("gitleaks", printed("{}")));

    run_scanner(&mut p, "gitleaks");

    assert!(!fake.borrow().ops().contains(&"build".to_owned()), "{:?}", fake.borrow().ops());
    assert!(fake.borrow().ops().contains(&"run".to_owned()));
}

#[test]
fn a_failed_build_fails_the_job_with_the_last_lines_of_stderr() {
    let lab = repo();
    let stderr = "#1 FROM node\n#2 RUN a\n#3 RUN b\n#4 RUN c\n#5 RUN d\n#6 RUN e\nERROR: failed to solve: boom\n";
    let docker = FakeDocker { build: Some((1, stderr.to_owned())), ..FakeDocker::default() };
    let (mut p, _, fake) = plugin_docker(&lab, json!({ "semgrep": true }), &[], docker);

    let after = run_scanner(&mut p, "semgrep");

    let state = scan_state(&after, "semgrep");
    assert_eq!(state["state"], "failed", "{state}");
    let message = state["message"].as_str().unwrap();
    assert!(message.contains("building the scanners image failed") && message.contains("failed to solve: boom"), "{message}");
    assert!(!message.contains("#1 FROM"), "only the last lines: {message}");
    assert!(fake.borrow().of("run").is_empty());
    // The failure is still said, and the next scan tries the build again.
    assert_eq!(after["image"]["state"], "failed");
    start(&mut p, "semgrep");
    assert_eq!(fake.borrow().of("build").len(), 2);
}

#[test]
fn jobs_that_need_the_image_together_wait_on_one_build() {
    let lab = repo();
    let docker = FakeDocker::unbuilt(1).prints("gitleaks", printed("{}")).prints("papote-semgrep", printed("{}"));
    let (mut p, _, fake) = plugin_docker(&lab, json!({ "gitleaks": true, "semgrep": true }), &[], docker);

    let started = call(&mut p, "run_all", json!({ "history": false })).unwrap();
    ticks(&mut p, 10);

    assert_eq!(scan_state(&started, "gitleaks")["state"], "running");
    assert_eq!(scan_state(&started, "semgrep")["state"], "running");
    assert_eq!(fake.borrow().of("build").len(), 1, "{:?}", fake.borrow().ops());
    assert!(fake.borrow().of("run").len() >= 2);
}

#[test]
fn without_the_docker_plugin_the_job_fails_and_says_so() {
    let lab = repo();
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "semgrep": true }), &[], FakeDocker::absent());

    let after = run_scanner(&mut p, "semgrep");

    let state = scan_state(&after, "semgrep");
    assert_eq!(state["state"], "failed", "{state}");
    let message = state["message"].as_str().unwrap();
    assert!(message.contains("semgrep is not available here") && message.contains("Docker plugin is not added"), "{message}");
    assert!(spawned.borrow().is_empty());
    assert_eq!(fake.borrow().ops(), ["probe"], "nothing else is asked once the plugin is missing");
}

#[test]
fn an_engine_that_is_not_running_is_said_with_what_to_do() {
    let lab = repo();
    let down = "docker: error during connect: open //./pipe/docker_engine: The system cannot find the file specified.";
    let docker = FakeDocker { engine_down: Some(down.to_owned()), ..FakeDocker::ready() };
    let (mut p, _, _) = plugin_docker(&lab, json!({ "gitleaks": true }), &[], docker);

    let after = run_scanner(&mut p, "gitleaks");

    let message = scan_state(&after, "gitleaks")["message"].as_str().unwrap().to_owned();
    assert!(message.contains("the Docker engine is not running") && message.contains("Start Docker Desktop"), "{message}");
}

#[test]
fn a_container_that_docker_itself_failed_to_start_is_told_apart_from_the_scanner() {
    let lab = repo();
    let failed = Some(Ended { exit_code: Some(125), stderr: b"docker: Error response from daemon: no such volume".to_vec(), ..Ended::default() });
    let (mut p, _, _) = plugin_docker(&lab, json!({ "semgrep": true }), &[], FakeDocker::ready().prints("papote-semgrep", failed));

    let after = run_scanner(&mut p, "semgrep");

    let message = scan_state(&after, "semgrep")["message"].as_str().unwrap().to_owned();
    assert!(message.starts_with("Docker could not run Semgrep's image: docker: Error response"), "{message}");
}

#[test]
fn output_that_docker_gives_in_several_polls_is_read_whole() {
    let lab = repo();
    let token = github_token();
    write(&lab, "a.txt", &format!("{token}\n"));
    commit_all(&lab);
    let sarif = leak_sarif(&token, "/src/a.txt");
    let mut ended = printed(&sarif).unwrap();
    ended.stderr = b"a warning that comes after the report".to_vec();
    let docker = FakeDocker { chunk: 120, ..FakeDocker::ready().prints("gitleaks", Some(ended)) };
    let (mut p, _, fake) = plugin_docker(&lab, json!({ "gitleaks": true }), &[], docker);

    start(&mut p, "gitleaks");
    ticks(&mut p, 12);
    let after = call(&mut p, "scan", json!({ "history": false })).unwrap();

    assert_eq!(scan_state(&after, "gitleaks")["state"], "done", "{after}");
    let found = after["findings"].as_array().unwrap().iter().filter(|f| f["foundBy"].to_string().contains("gitleaks")).count();
    assert!(found >= 1, "the whole report was read: {after}");
    let polls = fake.borrow().of("poll").into_iter().filter(|poll| poll["offset"].as_u64().unwrap_or(0) > 0).count();
    assert!(polls >= 3, "later polls carry the offset: {polls}");
    // What was read leaves nothing behind.
    let kept = std::fs::read_to_string(lab.ws().join(".git/papote-security/results/gitleaks.json")).unwrap();
    assert!(!kept.contains(&token));
}

#[test]
fn the_audits_run_in_the_image_on_the_network_in_the_lockfiles_folder() {
    let lab = repo();
    write(&lab, "Cargo.lock", "# lock\n");
    write(&lab, "web/pnpm-lock.yaml", "lockfileVersion: 9\n");
    write(&lab, "api/package-lock.json", "{}\n");
    commit_all(&lab);
    let cargo = r#"{"vulnerabilities":{"list":[{"advisory":{"id":"RUSTSEC-2023-0071","title":"Marvin Attack"},"package":{"name":"rsa","version":"0.9.6"},"versions":{"patched":[">=0.9.7"]}}]}}"#;
    let docker = FakeDocker::ready().prints("cargo-audit", printed(cargo)).prints("pnpm", printed("{}")).prints("npm", printed("{}"));
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "dependencies": true }), &[], docker);

    let after = run_scanner(&mut p, "dependencies");

    assert!(spawned.borrow().is_empty());
    let runs: Vec<Value> = fake.borrow().of("run").into_iter().cloned().collect();
    let argv = |program: &str| runs.iter().find(|run| run["argv"][0] == program).unwrap_or_else(|| panic!("{program} did not run: {runs:?}")).clone();
    let cargo_run = argv("cargo-audit");
    assert_eq!(cargo_run["argv"], json!(["cargo-audit", "audit", "--json", "--file", "/src/Cargo.lock"]));
    assert_eq!(cargo_run["cache"], json!({ "volume": "papote-security-cargo", "target": "/home/scanner/.cargo" }));
    assert_eq!(argv("pnpm")["argv"], json!(["pnpm", "--dir", "/src/web", "audit", "--json", "--config.manage-package-manager-versions=false"]));
    assert_eq!(argv("npm")["argv"], json!(["npm", "--prefix", "/src/api", "audit", "--json"]));
    assert!(runs.iter().all(|run| run["network"] == json!(true)), "the audits ask the registries");
    assert_eq!(of_dependency(&after).len(), 1, "{after}");
}

fn of_dependency(answer: &Value) -> Vec<&Value> {
    answer["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == "dependency").collect()
}

#[test]
fn setup_says_where_each_scanner_would_run_and_what_to_do() {
    let lab = repo();
    let settings = json!({ "gitleaks": true, "semgrep": true, "trivyImage": true });
    let (mut p, _, _) = plugin_docker(&lab, settings.clone(), &[("gitleaks", printed("8.30.1"))], FakeDocker::ready());

    let setup = call(&mut p, "setup", json!({})).unwrap();

    let scanner = |id: &str| setup["scanners"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap().clone();
    assert_eq!(scanner("gitleaks")["runsAs"], "local");
    assert_eq!(scanner("gitleaks")["programs"][0], json!({ "name": "gitleaks", "found": true }));
    assert_eq!(scanner("semgrep")["runsAs"], "docker");
    assert_eq!(scanner("semgrep")["programs"][0]["found"], false);
    assert_eq!(scanner("osv")["on"], false);
    assert_eq!(scanner("trivyImage")["runsAs"], "cannot", "trivy is not installed here");
    assert_eq!(setup["docker"], json!({ "setting": "auto", "reachable": true, "version": "27.3.1" }));
    assert_eq!(setup["image"], json!({ "tag": container::tag(), "built": true }));
    let next = setup["next"].to_string();
    assert!(next.contains("Install trivy"), "{next}");
    assert!(!next.contains("prepare"), "the image is built: {next}");

    // The image is not built yet.
    let (mut p, _, _) = plugin_docker(&lab, json!({ "semgrep": true }), &[], FakeDocker::default());
    let setup = call(&mut p, "setup", json!({})).unwrap();
    assert_eq!(setup["image"]["built"], false);
    assert!(setup["next"].to_string().contains("call prepare"), "{}", setup["next"]);
}

#[test]
fn setup_without_the_docker_plugin_or_the_engine_says_which_to_fix() {
    let lab = repo();
    let (mut p, _, _) = plugin_docker(&lab, json!({ "semgrep": true, "gitleaks": true }), &[], FakeDocker::absent());
    let setup = call(&mut p, "setup", json!({})).unwrap();
    assert_eq!(setup["docker"]["reachable"], false);
    assert_eq!(setup["scanners"][0]["runsAs"], "cannot");
    assert_eq!(setup["image"]["built"], Value::Null);
    assert!(setup["next"].to_string().contains("Add the Docker plugin"), "{}", setup["next"]);

    let docker = FakeDocker { engine_down: Some("Cannot connect to the Docker daemon".to_owned()), ..FakeDocker::ready() };
    let (mut p, _, _) = plugin_docker(&lab, json!({ "semgrep": true }), &[], docker);
    let setup = call(&mut p, "setup", json!({})).unwrap();
    assert!(setup["next"].to_string().contains("Start Docker"), "{}", setup["next"]);

    let (mut p, _, _) = plugin_docker(&lab, json!({ "semgrep": true, "docker": "never" }), &[], FakeDocker::ready());
    let setup = call(&mut p, "setup", json!({})).unwrap();
    assert_eq!(setup["scanners"][6]["runsAs"], "cannot");
    assert!(setup["next"].to_string().contains("Run scanners in Docker"), "{}", setup["next"]);

    let (mut p, _, _) = plugin_docker(&lab, json!({}), &[], FakeDocker::ready());
    assert!(call(&mut p, "setup", json!({})).unwrap()["next"][0].as_str().unwrap().starts_with("No scanner is on"));
}

#[test]
fn setup_changes_nothing() {
    let lab = repo();
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "semgrep": true }), &[], FakeDocker::default());

    call(&mut p, "setup", json!({})).unwrap();

    assert!(spawned.borrow().is_empty());
    let ops = fake.borrow().ops();
    assert!(ops.iter().all(|op| op == "probe" || op == "image"), "{ops:?}");
    assert!(!lab.ws().join(".git/papote-security").exists());
}

#[test]
fn prepare_builds_the_image_in_the_background_and_answers_at_once() {
    let lab = repo();
    let (mut p, _, fake) = plugin_docker(&lab, json!({ "gitleaks": true }), &[], FakeDocker::unbuilt(1));

    let answer = call(&mut p, "prepare", json!({})).unwrap();

    assert_eq!(answer["started"], true);
    assert_eq!(answer["image"]["state"], "building");
    assert_eq!(fake.borrow().of("build").len(), 1);
    assert!(!p.outbox().take_timers().is_empty(), "the timer reads the build though no job runs");
    let building = call(&mut p, "prepare", json!({})).unwrap();
    assert_eq!(building["started"], false);
    assert_eq!(fake.borrow().of("build").len(), 1, "one build at a time");
    let scanning = call(&mut p, "scan", json!({ "history": false })).unwrap();
    assert_eq!(scanning["image"]["state"], "building");

    ticks(&mut p, 3);

    let done = call(&mut p, "prepare", json!({})).unwrap();
    assert_eq!((done["started"].clone(), done["image"]["built"].clone()), (json!(false), json!(true)), "{done}");
    assert!(call(&mut p, "scan", json!({ "history": false })).unwrap().get("image").is_none());
}

#[test]
fn prepare_refuses_when_docker_cannot_be_reached_or_is_not_allowed() {
    let lab = repo();
    let (mut p, _, fake) = plugin_docker(&lab, json!({}), &[], FakeDocker::absent());
    let error = call(&mut p, "prepare", json!({})).unwrap_err();
    assert!(error.contains("Docker plugin is not added"), "{error}");
    assert_eq!(fake.borrow().of("build").len(), 0);

    let docker = FakeDocker { engine_down: Some("Cannot connect to the Docker daemon".to_owned()), ..FakeDocker::default() };
    let (mut p, _, _) = plugin_docker(&lab, json!({}), &[], docker);
    assert!(call(&mut p, "prepare", json!({})).unwrap_err().contains("Start Docker Desktop"));

    let (mut p, _, fake) = plugin_docker(&lab, json!({ "docker": "never" }), &[], FakeDocker::default());
    assert!(call(&mut p, "prepare", json!({})).unwrap_err().contains("Never"));
    assert!(fake.borrow().calls.is_empty());
}

#[test]
fn more_scanners_than_docker_runs_at_once_wait_for_a_free_container() {
    let lab = repo();
    let programs = ["gitleaks", "trufflehog", "osv-scanner", "trivy", "papote-semgrep"];
    let docker = programs.into_iter().fold(FakeDocker::ready(), |docker, program| docker.prints(program, None));
    write(&lab, "poetry.lock", "");
    commit_all(&lab);
    let settings = json!({ "gitleaks": true, "trufflehog": true, "osv": true, "trivyConfig": true, "semgrep": true });
    let (mut p, _, fake) = plugin_docker(&lab, settings, &[], docker);

    let answer = call(&mut p, "run_all", json!({ "history": false })).unwrap();

    assert_eq!(fake.borrow().of("run").len(), 4, "Docker's limit");
    let running = answer["scans"].as_array().unwrap().iter().filter(|s| s["state"] == "running").count();
    assert_eq!(running, 5, "the fifth waits, it does not fail: {answer}");
    let waiting = answer["scans"].as_array().unwrap().iter().filter(|s| s["step"] == "waiting for a free container").count();
    assert_eq!(waiting, 1);
}

#[test]
fn compose_images_are_asked_of_docker_through_the_slot() {
    let lab = repo();
    write(&lab, "docker/docker-compose.prod.yaml", "services: {}\n");
    commit_all(&lab);
    let docker = FakeDocker { images: vec!["proj-web".to_owned()], ..FakeDocker::ready() };
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "trivyImage": true }), &[("trivy", printed(super::MUSL))], docker);

    run_scanner(&mut p, "trivyImage");

    let asked: Vec<Value> = fake.borrow().of("composeImages").into_iter().cloned().collect();
    assert_eq!(asked, [json!({ "op": "composeImages", "file": "docker/docker-compose.prod.yaml" })]);
    let scanned: Vec<String> = spawned.borrow().iter().map(|s| format!("{} {}", s.program, s.args.last().unwrap())).collect();
    assert_eq!(scanned, ["trivy proj-web"]);
    assert!(!fake.borrow().ops().contains(&"image".to_owned()), "the image is not needed to read a compose file");
}
