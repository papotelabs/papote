//! Native tests: the pure readers, and the view's calls against a fake engine that answers by
//! the program's first arguments.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::configured::{self, Source};
use crate::containers::{self, Listing};
use crate::files;
use crate::host::{Ended, Host, Run, RunError, RunOutput};
use crate::logs;
use crate::plugin::DockerPlugin;
use crate::sockets::{self, Target};

const WS: &str = "C:\\Projects\\Shop";

type Started = Arc<Mutex<Vec<(Run, Vec<u8>)>>>;
type Answers = Arc<Mutex<BTreeMap<String, VecDeque<Result<(i32, String, String), RunError>>>>>;

/// Answers a run by `program first-arg`, in order; records every run.
struct Fake {
    root: PathBuf,
    answers: Answers,
    runs: Arc<Mutex<Vec<Run>>>,
    spawned: BTreeMap<u64, Run>,
    next: u64,
    docker_host: Arc<Mutex<Option<String>>>,
    /// Background programs killed and not yet polled.
    dead: Vec<u64>,
    /// Every program started in the background, with the input given it.
    started: Started,
    /// While set, a background program does not end.
    hold: Arc<Mutex<bool>>,
    /// The output a background program ends with, when set (else the engine's answers).
    ending: Arc<Mutex<Option<Ended>>>,
}

impl Fake {
    fn answer(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        self.runs.lock().unwrap().push(run.clone());
        let key = format!("{} {}", run.program, run.args.first().cloned().unwrap_or_default());
        let mut answers = self.answers.lock().unwrap();
        let queue = answers.get_mut(&key).unwrap_or_else(|| panic!("no answer for {key}"));
        let answer = if queue.len() > 1 { queue.pop_front().unwrap() } else { queue.front().unwrap().clone() };
        answer.map(|(code, stdout, stderr)| RunOutput {
            exit_code: Some(code),
            stdout: stdout.replace("${workspace}", &WS.replace('\\', "\\\\")).into_bytes(),
            stderr: stderr.into_bytes(),
            ..RunOutput::default()
        })
    }
}

impl Host for Fake {
    fn docker_host(&self) -> Option<String> {
        self.docker_host.lock().unwrap().clone()
    }
    fn set_docker_host(&mut self, host: Option<String>) {
        *self.docker_host.lock().unwrap() = host;
    }
    fn run(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        self.answer(run)
    }
    fn root(&self) -> PathBuf {
        self.root.clone()
    }
    fn spawn(&mut self, run: &Run) -> Result<u64, RunError> {
        self.spawn_with_stdin(run, &[])
    }
    fn spawn_with_stdin(&mut self, run: &Run, stdin: &[u8]) -> Result<u64, RunError> {
        self.next += 1;
        self.started.lock().unwrap().push((run.clone(), stdin.to_vec()));
        self.spawned.insert(self.next, run.clone());
        Ok(self.next)
    }
    fn output(&mut self, _: u64) -> (Vec<u8>, Vec<u8>) {
        (Vec::new(), Vec::new())
    }
    fn poll(&mut self, handle: u64) -> Option<Ended> {
        if let Some(at) = self.dead.iter().position(|dead| *dead == handle) {
            self.dead.remove(at);
            return Some(Ended { killed: true, ..Ended::default() });
        }
        if *self.hold.lock().unwrap() && self.spawned.contains_key(&handle) {
            return None;
        }
        if let Some(ended) = self.ending.lock().unwrap().clone() {
            self.spawned.remove(&handle)?;
            return Some(ended);
        }
        let run = self.spawned.remove(&handle)?;
        let output = self.answer(&run).ok()?;
        Some(Ended { exit_code: output.exit_code, stdout: output.stdout, stderr: output.stderr, ..Ended::default() })
    }
    fn kill(&mut self, handle: u64) {
        if self.spawned.remove(&handle).is_some() {
            self.dead.push(handle);
        }
    }
}

struct Setup {
    plugin: DockerPlugin,
    answers: Answers,
    runs: Arc<Mutex<Vec<Run>>>,
    docker_host: Arc<Mutex<Option<String>>>,
    started: Started,
    hold: Arc<Mutex<bool>>,
    ending: Arc<Mutex<Option<Ended>>>,
    _dir: TempDir,
}

impl Setup {
    fn new(files: &[(&str, &str)]) -> Setup {
        let dir = TempDir::new();
        for (path, text) in files {
            dir.write(path, text);
        }
        let answers: Answers = Arc::default();
        let runs: Arc<Mutex<Vec<Run>>> = Arc::default();
        let docker_host: Arc<Mutex<Option<String>>> = Arc::default();
        let started: Started = Arc::default();
        let hold: Arc<Mutex<bool>> = Arc::default();
        let ending: Arc<Mutex<Option<Ended>>> = Arc::default();
        let fake = Fake {
            root: dir.0.clone(),
            answers: answers.clone(),
            runs: runs.clone(),
            spawned: BTreeMap::new(),
            next: 0,
            docker_host: docker_host.clone(),
            dead: Vec::new(),
            started: started.clone(),
            hold: hold.clone(),
            ending: ending.clone(),
        };
        Setup { plugin: DockerPlugin::new(Box::new(fake)), answers, runs, docker_host, started, hold, ending, _dir: dir }
    }

    fn on(&self, key: &str, answer: Result<(i32, &str, &str), RunError>) {
        let answer = answer.map(|(code, out, err)| (code, out.to_owned(), err.to_owned()));
        self.answers.lock().unwrap().entry(key.to_owned()).or_default().push_back(answer);
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.plugin.call(method, &params)
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("papote-docker-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }
    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A `docker ps` line, `${workspace}` left for the fake to fill as the runner would.
fn ps_line(name: &str, project: &str, service: &str, working_dir: &str, image: &str, state: &str) -> String {
    json!({ "id": format!("id-{name}"), "name": name, "image": image, "state": state, "status": "Up 2 hours (healthy)",
        "ports": "", "composeProject": project, "service": service, "workingDir": working_dir,
        "configFiles": if working_dir.is_empty() { String::new() } else { format!("{working_dir}\\compose.yml") },
        "workspace": "${workspace}" })
    .to_string()
}

#[test]
fn files_are_recognised_by_name() {
    for name in ["Dockerfile", "Dockerfile.dev", "server.Dockerfile"] {
        assert_eq!(files::kind(name), Some(files::Kind::Dockerfile), "{name}");
    }
    for name in ["compose.yaml", "docker-compose.override.yml"] {
        assert_eq!(files::kind(name), Some(files::Kind::Compose), "{name}");
    }
    assert_eq!(files::kind("Dockerfile.web.dockerignore"), None);
    assert_eq!(files::kind("config.yml"), None);
}

#[test]
fn a_dockerfile_gives_its_stages_ports_and_joined_instructions() {
    let file = files::read_dockerfile(
        "Dockerfile".into(),
        "FROM rust:1.88 AS build\nrun cargo build \\\n  # release\n  --release\nFROM --platform=x debian\nEXPOSE 8080 53/udp\n",
    );
    assert_eq!(file.stages.len(), 2);
    assert_eq!(file.stages[0].name.as_deref(), Some("build"));
    assert_eq!(file.stages[1].image, "debian");
    assert_eq!(file.exposes, ["8080", "53/udp"]);
    assert_eq!(
        (file.instructions[1].line, file.instructions[1].keyword.as_str(), file.instructions[1].arguments.as_str()),
        (2, "RUN", "cargo build --release")
    );
}

#[test]
fn a_compose_file_gives_its_services() {
    let services = files::read_services("services:\n  server:\n    build:\n      context: ..\n      dockerfile: s.Dockerfile\n    environment:\n      image: no\n  web:\n    image: \"nginx:1.27\" # pinned\nvolumes:\n  data:\n").unwrap();
    assert_eq!(services.len(), 2);
    assert_eq!((services[0].build.as_deref(), services[0].dockerfile.as_deref(), services[0].image.as_deref()), (Some(".."), Some("s.Dockerfile"), None));
    assert_eq!((services[1].line, services[1].image.as_deref()), (8, Some("nginx:1.27")));
    assert_eq!(files::read_services("include:\n  - x.yml\n"), None);
}

#[test]
fn the_files_call_skips_hidden_and_dependency_folders() {
    let mut setup = Setup::new(&[
        ("Dockerfile", "FROM alpine\n"),
        ("docker/compose.yml", "services:\n  app:\n    image: alpine\n"),
        ("node_modules/p/Dockerfile", "FROM x\n"),
        (".git/Dockerfile", "FROM x\n"),
        ("compose.yaml", "name: x\n"),
    ]);
    let answer = setup.call("files", json!({})).unwrap();
    assert_eq!(answer["dockerfiles"].as_array().unwrap().len(), 1);
    assert_eq!(answer["composeFiles"][1]["path"], "docker/compose.yml");
    assert_eq!(answer["problems"], json!(["compose.yaml has no services"]));
}

#[test]
fn containers_belong_by_compose_folder_or_by_image() {
    let stdout = [
        ps_line("shop-web-1", "shop", "web", "c:/projects/shop/docker", "nginx", "running"),
        ps_line("admin-web-1", "admin", "web", "C:\\Projects\\Shop-admin", "nginx", "running"),
        ps_line("loose", "", "", "", "docker.io/library/redis", "running"),
        ps_line("other", "", "", "", "postgres", "running"),
    ]
    .join("\n")
    .replace("${workspace}", &WS.replace('\\', "\\\\"));
    let (found, workspace) = containers::parse(&stdout, &["redis:latest".into()], Listing::Project).unwrap();
    let names: Vec<_> = found.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["loose", "shop-web-1"]);
    assert_eq!(workspace.as_deref(), Some(WS));
    let (all, _) = containers::parse(&stdout, &[], Listing::Machine).unwrap();
    assert_eq!(all.len(), 4);
    assert!(all[0].in_project && !all[3].in_project);
}

#[test]
fn image_keys_health_and_paths() {
    assert_eq!(containers::image_key("docker.io/library/redis").as_deref(), Some("redis:latest"));
    assert_eq!(containers::image_key("registry:5000/team/app").as_deref(), Some("registry:5000/team/app:latest"));
    assert_eq!(containers::image_key("x/y:${TAG}"), None);
    assert_eq!(containers::health("Up 2 hours (unhealthy)").as_deref(), Some("unhealthy"));
    assert_eq!(containers::health("Up 1 second (health: starting)").as_deref(), Some("starting"));
    assert_eq!(containers::in_component(WS, "c:\\projects\\shop\\Docker").as_deref(), Some("/workspace/Docker"));
    assert_eq!(containers::in_component("/home/me/shop", "/home/me/Shop"), None);
    assert_eq!(containers::in_component("/home/me/shop", "/home/me/shop").as_deref(), Some("/workspace"));
}

#[test]
fn a_missing_program_and_a_stopped_engine_are_answers_not_errors() {
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Err(RunError::ProgramMissing("not found".into())));
    let answer = setup.call("containers", json!({})).unwrap();
    assert_eq!(answer["state"], "missing");
    assert!(answer["message"].as_str().unwrap().contains("docker was not found"));

    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((1, "", "error during connect: open //./pipe/docker_engine: The system cannot find the file specified.")));
    let answer = setup.call("containers", json!({})).unwrap();
    assert_eq!(answer["state"], "unavailable");
    assert!(answer["message"].as_str().unwrap().contains("Start Docker Desktop"));
}

#[test]
fn the_command_setting_runs_docker_or_podman_only() {
    let mut setup = Setup::new(&[]);
    setup.plugin.settings = json!({ "command": " podman " });
    setup.on("podman ps", Ok((0, "", "")));
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "available");
    setup.plugin.settings = json!({ "command": "C:\\bin\\docker.exe" });
    let answer = setup.call("containers", json!({})).unwrap();
    assert_eq!(answer["state"], "missing");
    assert!(answer["message"].as_str().unwrap().contains("only docker or podman"));
}

#[test]
fn only_the_workspaces_containers_are_started_or_read() {
    let mut setup = Setup::new(&[]);
    let ps = ps_line("shop-web-1", "shop", "web", "C:\\Projects\\Shop", "nginx", "exited");
    setup.on("docker ps", Ok((0, &ps, "")));
    setup.on("docker start", Ok((0, "", "")));
    assert!(setup.call("start", json!({ "ids": ["elsewhere"] })).unwrap_err().contains("not one of this workspace's"));
    assert!(setup.call("logs", json!({ "id": "elsewhere" })).unwrap_err().contains("not one of this workspace's"));
    assert_eq!(setup.call("start", json!({ "ids": ["id-shop-web-1"] })).unwrap()["state"], "available");
    assert!(setup.runs.lock().unwrap().iter().any(|run| run.args == ["start", "id-shop-web-1"]));
    assert!(setup.call("start", json!({ "ids": [], "x": 1 })).is_err());

    setup.on("docker stop", Ok((0, "", "")));
    assert!(setup.call("stop", json!({ "ids": ["elsewhere"] })).unwrap_err().contains("not one of this workspace's"));
    assert_eq!(setup.call("stop", json!({ "ids": ["id-shop-web-1"] })).unwrap()["state"], "available");
    assert!(setup.runs.lock().unwrap().iter().any(|run| run.args == ["stop", "id-shop-web-1"]));
    assert!(setup.call("stop", json!({ "ids": [] })).unwrap_err().contains("to stop"));
}

#[test]
fn the_engine_starts_and_stops_through_docker_desktop_or_podman_machine() {
    let mut setup = Setup::new(&[]);
    setup.on("docker desktop", Ok((0, "", "")));
    assert!(setup.call("engineStart", json!({})).unwrap()["message"].as_str().unwrap().contains("starting"));
    assert!(setup.call("engineStop", json!({})).unwrap()["message"].as_str().unwrap().contains("stopping"));
    assert!(setup.call("engineStart", json!({ "x": 1 })).is_err());
    let runs = setup.runs.lock().unwrap().clone();
    assert_eq!(runs[0].args, ["desktop", "start", "--detach"]);
    assert_eq!(runs[1].args, ["desktop", "stop", "--detach"]);

    let mut setup = Setup::new(&[]);
    setup.on("docker desktop", Ok((1, "", "docker: 'desktop' is not a docker command.\nSee 'docker --help'")));
    assert!(setup.call("engineStart", json!({})).unwrap_err().contains("Docker Desktop 4.37"));

    let mut setup = Setup::new(&[]);
    setup.plugin.settings = json!({ "command": "podman" });
    setup.on("podman machine", Ok((125, "", "Error: unable to start \"podman-machine-default\": already running")));
    assert!(setup.call("engineStart", json!({})).unwrap()["message"].as_str().unwrap().contains("running"));
    assert_eq!(setup.runs.lock().unwrap()[0].args, ["machine", "start"]);
}

#[test]
fn docker_desktops_engine_is_asked_when_the_classic_pipe_is_not_there() {
    const CLASSIC: &str = "error during connect: in the default daemon configuration on Windows, the docker client must be run with elevated privileges to connect: Get \"http://%2F%2F.%2Fpipe%2Fdocker_engine/v1.47/containers/json\": open //./pipe/docker_engine: The system cannot find the file specified.";
    const DESKTOP_DOWN: &str = "error during connect: open //./pipe/dockerDesktopLinuxEngine: The system cannot find the file specified.";

    // Neither answers: the default is kept, and the person is told to start Docker Desktop.
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((1, "", CLASSIC)));
    setup.on("docker ps", Ok((1, "", DESKTOP_DOWN)));
    let answer = setup.call("containers", json!({})).unwrap();
    assert_eq!(answer["state"], "unavailable");
    assert!(answer["message"].as_str().unwrap().contains("Start Docker Desktop"));
    assert_eq!(*setup.docker_host.lock().unwrap(), None);

    // Docker Desktop answers: its pipe is kept for every later run.
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((1, "", CLASSIC)));
    setup.on("docker ps", Ok((0, "", "")));
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "available");
    assert_eq!(setup.docker_host.lock().unwrap().as_deref(), Some(crate::engine::DESKTOP_PIPE));
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "available");
    assert_eq!(setup.runs.lock().unwrap().len(), 3, "no second try once the engine is known");
}

#[test]
fn docker_desktops_linux_engine_pipe_says_the_engine_is_stopped() {
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((1, "", "error during connect: open //./pipe/dockerDesktopLinuxEngine: The system cannot find the file specified.")));
    assert!(setup.call("containers", json!({})).unwrap()["message"].as_str().unwrap().contains("Start Docker Desktop"));
}

#[test]
fn logs_merge_both_streams_in_time_order() {
    let lines = logs::merge("2026-11-29T10:00:00.5Z one\n2026-11-29T10:00:02Z three\n", "2026-11-29T10:00:01.25Z two\n", 2);
    let texts: Vec<_> = lines.iter().map(|line| (line.stream, line.text.as_str())).collect();
    assert_eq!(texts, [("stderr", "two"), ("stdout", "three")]);
}

#[test]
fn configured_links_keep_names_and_ports_never_values() {
    let config = r#"{"services":{
        "api":{"image":"api:1","environment":{"DB_HOST":"mongo","DB_NAME":"mongo","MONGO_URL":"mongodb://u:secret@mongo:27017/x","CACHE":"redis-1:7001","SELF_URL":"http://api-public:80"},"depends_on":{"mongo":{}}},
        "mongo":{"image":"mongo:8"},"redis-1":{},"api-public":{"networks":{"n":{"aliases":["favor"]}}},
        "web":{"environment":["API=http://favor:3000"]}}}"#;
    let parsed = configured::parse(config).unwrap();
    let env = |from: &str, to: &str| parsed.links.iter().find(|l| l.from == from && l.to == to && l.source == Source::Env).cloned();
    let mongo = env("api", "mongo").unwrap();
    assert_eq!((mongo.port, mongo.keys.clone()), (Some(27017), vec!["DB_HOST".to_owned(), "MONGO_URL".to_owned()]));
    assert_eq!(env("api", "redis-1").unwrap().port, Some(7001));
    assert_eq!(env("web", "api-public").unwrap().port, Some(3000));
    assert!(env("api", "api").is_none());
    assert!(parsed.links.iter().any(|l| l.source == Source::DependsOn && l.to == "mongo"));
    let text = serde_json::to_string(&parsed.links).unwrap();
    assert!(!text.contains("secret") && !text.contains("mongodb://"), "{text}");
    assert!(configured::parse("{}").is_err());
}

#[test]
fn socket_tables_give_links_to_listening_ports() {
    // api 172.18.0.2 → mongo 172.18.0.3:27017 (0x6989); mongo listens on it.
    let api = "  sl  local_address rem_address   st\n   0: 020012AC:A000 030012AC:6989 01 0\n   1: 020012AC:1F90 00000000:0000 0A 0\n";
    let mongo = "  sl  local_address rem_address   st\n   0: 00000000000000000000000000000000:6989 00000000000000000000000000000000:0000 0A 0\n   1: 0000000000000000FFFF0000030012AC:6989 0000000000000000FFFF0000020012AC:A000 01 0\n";
    let helper = format!("== 11\n{api}== 12\n{mongo}");
    let sections = sockets::split_by_pid(&helper);
    let targets = vec![
        Target { id: "a".into(), service: "api".into(), pid: 11, addresses: vec!["172.18.0.2".into()] },
        Target { id: "m".into(), service: "mongo".into(), pid: 12, addresses: vec!["172.18.0.3".into()] },
    ];
    let tables = BTreeMap::from([("a".to_owned(), sockets::parse_table(&sections[&11])), ("m".to_owned(), sockets::parse_table(&sections[&12]))]);
    let links: Vec<_> = sockets::links(&targets, &tables).into_iter().collect();
    // Mongo's answering socket is to api's ephemeral port, on which api does not listen.
    assert_eq!(links, [("api".to_owned(), "mongo".to_owned(), 27017)]);
}

fn connections_setup() -> Setup {
    let setup = Setup::new(&[("compose.yml", "services:\n  api:\n    image: api\n  mongo:\n    image: mongo\n")]);
    let ps = [
        ps_line("shop-api-1", "shop", "api", "C:\\Projects\\Shop", "api", "running"),
        ps_line("shop-mongo-1", "shop", "mongo", "C:\\Projects\\Shop", "mongo", "running"),
    ]
    .join("\n");
    setup.on("docker ps", Ok((0, &ps, "")));
    setup.on("docker compose", Ok((0, r#"{"services":{"api":{"image":"api","environment":{"DB":"mongodb://mongo:27017"}},"mongo":{"image":"mongo"}}}"#, "")));
    setup.on("docker inspect", Ok((0, "id-shop-api-1 11 172.18.0.2\nid-shop-mongo-1 12 172.18.0.3\n", "")));
    setup
}

#[test]
fn connections_read_the_configuration_where_compose_ran() {
    let mut setup = connections_setup();
    let answer = setup.call("connections", json!({})).unwrap();
    assert_eq!(answer["project"], "shop");
    assert_eq!(answer["services"].as_array().unwrap().len(), 2);
    assert_eq!(answer["links"][0]["source"], "env");
    let runs = setup.runs.lock().unwrap();
    let config = runs.iter().find(|run| run.args.first().is_some_and(|a| a == "compose")).unwrap();
    assert_eq!(config.cwd, "/workspace");
    assert_eq!(config.args, ["compose", "-p", "shop", "-f", "C:\\Projects\\Shop\\compose.yml", "config", "--format", "json"]);
}

#[test]
fn a_single_pass_scan_adds_observed_links_and_falls_back_to_netns() {
    let mut setup = connections_setup();
    // The helper with --pid=host is refused; then one run per target.
    setup.on("docker run", Ok((125, "", "docker: Error response from daemon: pid namespace refused.")));
    let api = "  sl\n   0: 020012AC:A000 030012AC:6989 01 0\n";
    let mongo = "  sl\n   0: 030012AC:6989 00000000:0000 0A 0\n";
    setup.on("docker run", Ok((0, api, "")));
    setup.on("docker run", Ok((0, mongo, "")));
    let started = setup.call("scan", json!({ "project": "shop", "seconds": 0 })).unwrap();
    assert_eq!(started["state"], "running");
    for _ in 0..4 {
        setup.plugin.tick();
    }
    let state = setup.call("scanState", json!({ "project": "shop" })).unwrap();
    assert_eq!(state["state"], "done", "{state}");
    assert_eq!(state["method"], "netns");
    assert_eq!(state["seen"], json!([{ "from": "api", "to": "mongo", "port": 27017, "passes": 1 }]));
    let answer = setup.call("connections", json!({ "project": "shop" })).unwrap();
    assert!(answer["links"].as_array().unwrap().iter().any(|l| l["source"] == "observed"));
    let runs = setup.runs.lock().unwrap();
    assert!(runs.iter().any(|run| run.args.iter().any(|a| a == "--pid=host") && run.args.iter().any(|a| a == "none")));
    assert!(runs.iter().any(|run| run.args.iter().any(|a| a == "container:id-shop-mongo-1")));
}

#[test]
fn compose_up_runs_in_the_background_on_a_workspace_compose_file_only() {
    let mut setup = Setup::new(&[("docker/compose.yml", "services:\n  app:\n    image: alpine\n")]);
    setup.on("docker compose", Ok((0, "", " Container app-1  Started\n")));
    assert!(setup.call("up", json!({ "file": "../elsewhere/compose.yml" })).is_err());
    let run = setup.call("up", json!({ "file": "docker/compose.yml" })).unwrap();
    assert_eq!(run["state"], "running");
    setup.plugin.tick();
    let runs = setup.call("upRuns", json!({})).unwrap();
    assert_eq!(runs[0]["state"], "done");
    assert!(runs[0]["output"].as_str().unwrap().contains("Started"));
    let spawned = setup.runs.lock().unwrap();
    assert_eq!(spawned[0].args, ["compose", "-f", "${workspace}/docker/compose.yml", "up", "--detach"]);
    assert_eq!(spawned[0].cwd, "/workspace/docker");
}

#[test]
fn an_unknown_call_is_no_method() {
    let mut setup = Setup::new(&[]);
    assert_eq!(setup.call("images", json!({})).unwrap_err(), "no-method:images");
}

mod hostile;
mod security;
