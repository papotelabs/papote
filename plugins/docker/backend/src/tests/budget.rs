//! Calls that answer within their budget: the engine and container actions run in the
//! background, every program a call runs is cut to the time left (the Docker Desktop retry
//! included), the workspace is not walked at every poll, and background programs are reaped.

use serde_json::json;

use super::*;
use crate::files_cache::CHECK_MS;
use crate::plugin::{HANDLER_BUDGET_MS, SLOT_BUDGET_MS};
use crate::runner::{Child, Children, Status};

const CLASSIC: &str = "error during connect: open //./pipe/docker_engine: The system cannot find the file specified.";

/// The clock's reading after `method` ran with every program taking its whole timeout.
fn worst_case(setup: &mut Setup, method: &str, params: Value) -> u64 {
    *setup.slow.lock().unwrap() = true;
    let before = *setup.clock.lock().unwrap();
    let _ = setup.call(method, params);
    *setup.clock.lock().unwrap() - before
}

#[test]
fn every_call_ends_within_its_budget_even_when_each_program_times_out() {
    let mut setup = connections_setup();
    setup.on("docker logs", Ok((0, "", "")));
    // The classic pipe first: each handler-path run would be asked twice.
    for key in ["docker ps", "docker compose", "docker inspect", "docker logs"] {
        setup.answers.lock().unwrap().get_mut(key).expect("answered").push_front(Ok((1, String::new(), CLASSIC.to_owned())));
    }
    for (method, params) in [
        ("containers", json!({})),
        ("connections", json!({ "project": "shop" })),
        ("logs", json!({ "id": "id-shop-api-1" })),
        ("scan", json!({ "project": "shop", "seconds": 0 })),
        ("start", json!({ "ids": ["id-shop-api-1"] })),
        ("stop", json!({ "ids": ["id-shop-api-1"] })),
        ("engineStart", json!({})),
    ] {
        setup.plugin.jobs = Default::default();
        *setup.docker_host.lock().unwrap() = None;
        let spent = worst_case(&mut setup, method, params);
        assert!(spent <= HANDLER_BUDGET_MS, "{method} took {spent} ms");
    }
    setup.on("docker version", Ok((0, "27.0", "")));
    let probe = json!({ "workspace": WS, "slot": "security.container", "args": { "op": "probe" } });
    assert!(worst_case(&mut setup, "security_container", probe) <= SLOT_BUDGET_MS);
}

#[test]
fn starting_or_stopping_containers_or_the_engine_answers_at_once_and_runs_in_the_background() {
    let mut setup = Setup::new(&[]);
    *setup.hold.lock().unwrap() = true;
    setup.on("docker ps", Ok((0, &ps_line("shop-web-1", "shop", "web", "C:\\Projects\\Shop", "nginx", "running"), "")));
    let action = setup.call("stop", json!({ "ids": ["id-shop-web-1"] })).unwrap();
    assert_eq!(
        action,
        json!({ "kind": "stop", "ids": ["id-shop-web-1"], "state": "running", "startedAt": action["startedAt"], "endedAt": null, "message": "Stopping 1 container…", "noticed": false })
    );
    assert!(!setup.runs.lock().unwrap().iter().any(|run| run.args[0] == "stop"), "not waited for");
    assert!(setup.plugin.jobs.is_running());
    assert!(setup.call("start", json!({ "ids": ["id-shop-web-1"] })).unwrap_err().contains("still stopping"));
    // One engine action at a time: asked again, the running one answers.
    let first = setup.call("engineStart", json!({})).unwrap();
    assert_eq!(setup.call("engineStart", json!({})).unwrap(), first);
    assert_eq!(setup.started.lock().unwrap().iter().filter(|(run, _)| run.args[0] == "desktop").count(), 1);
}

#[test]
fn a_background_action_asks_docker_desktops_engine_when_the_classic_pipe_is_not_there() {
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((0, &ps_line("shop-web-1", "shop", "web", "C:\\Projects\\Shop", "nginx", "exited"), "")));
    setup.on("docker start", Ok((1, "", CLASSIC)));
    setup.on("docker start", Ok((0, "", "")));
    setup.call("start", json!({ "ids": ["id-shop-web-1"] })).unwrap();
    setup.plugin.tick();
    assert_eq!(setup.call("actions", json!({})).unwrap()[0]["state"], "running", "asked again");
    assert_eq!(setup.docker_host.lock().unwrap().as_deref(), Some(crate::engine::DESKTOP_PIPE));
    setup.plugin.tick();
    let done = setup.call("actions", json!({})).unwrap();
    assert_eq!((done[0]["state"].clone(), done[0]["message"].clone()), (json!("done"), json!("1 container started.")));
}

#[test]
fn the_engine_starts_and_stops_through_docker_desktop_or_podman_machine() {
    let message = |setup: &mut Setup| setup.call("actions", json!({})).unwrap()[0]["message"].as_str().unwrap().to_owned();
    let mut setup = Setup::new(&[]);
    setup.on("docker desktop", Ok((0, "", "")));
    assert_eq!(setup.call("engineStart", json!({})).unwrap()["message"], "Starting Docker Desktop…");
    setup.plugin.tick();
    assert!(message(&mut setup).contains("starting"));
    setup.call("engineStop", json!({})).unwrap();
    setup.plugin.tick();
    assert!(message(&mut setup).contains("stopping"));
    assert!(setup.call("engineStart", json!({ "x": 1 })).is_err());
    let runs = setup.runs.lock().unwrap().clone();
    assert_eq!(runs[0].args, ["desktop", "start", "--detach"]);
    assert_eq!(runs[1].args, ["desktop", "stop", "--detach"]);

    let mut setup = Setup::new(&[]);
    setup.on("docker desktop", Ok((1, "", "docker: 'desktop' is not a docker command.\nSee 'docker --help'")));
    setup.call("engineStart", json!({})).unwrap();
    setup.plugin.tick();
    assert_eq!(setup.call("actions", json!({})).unwrap()[0]["state"], "failed");
    assert!(message(&mut setup).contains("Docker Desktop 4.37"));

    let mut setup = Setup::new(&[]);
    setup.plugin.settings = json!({ "command": "podman" });
    setup.on("podman machine", Ok((125, "", "Error: unable to start \"podman-machine-default\": already running")));
    setup.call("engineStart", json!({})).unwrap();
    setup.plugin.tick();
    assert!(message(&mut setup).contains("running"));
    assert_eq!(setup.runs.lock().unwrap()[0].args, ["machine", "start"]);
}

#[test]
fn the_workspace_is_walked_again_only_when_its_files_changed() {
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((0, &ps_line("loose", "", "", "", "redis", "running"), "")));
    let names = |setup: &mut Setup| -> usize { setup.call("containers", json!({})).unwrap()["containers"].as_array().unwrap().len() };
    assert_eq!(names(&mut setup), 0);
    setup.dir.write("compose.yml", "services:\n  cache:\n    image: redis\n");
    // Polls take the kept walk: the new compose file is not seen yet.
    assert_eq!(names(&mut setup), 0);
    assert_eq!(setup.plugin.files.walks, 1);
    // Files reads the workspace again.
    assert_eq!(setup.call("files", json!({})).unwrap()["composeFiles"][0]["path"], "compose.yml");
    assert_eq!(names(&mut setup), 1);
    assert_eq!(setup.plugin.files.walks, 2);
    // Nothing changed: the stamps, checked after a while, keep the walk.
    *setup.clock.lock().unwrap() += CHECK_MS;
    names(&mut setup);
    assert_eq!(setup.plugin.files.walks, 2);
    // A file removed changes its folder: walked again once checked.
    std::fs::remove_file(setup.dir.0.join("compose.yml")).unwrap();
    assert_eq!(names(&mut setup), 1, "not checked yet");
    *setup.clock.lock().unwrap() += CHECK_MS;
    assert_eq!(names(&mut setup), 0);
    assert_eq!(setup.plugin.files.walks, 3);
}

#[test]
fn compose_labels_outside_the_workspace_never_reach_compose_config() {
    let line = |files: &str| {
        json!({ "id": "id-x", "name": "x", "image": "api", "state": "running", "status": "Up", "ports": "", "composeProject": "shop",
            "service": "api", "workingDir": WS, "configFiles": files, "workspace": WS })
        .to_string()
    };
    for files in [format!("{WS}\\compose.yml,C:\\Users\\me\\other\\compose.yml"), format!("{WS}\\..\\elsewhere\\compose.yml")] {
        let (found, _) = containers::parse(&line(&files), &[], Listing::Project).unwrap();
        assert!(found.is_empty(), "{files}");
    }
    assert!(!containers::is_within(&containers::normalise(WS), "C:\\Projects\\Shop\\..\\Other"));
    assert!(containers::is_within(&containers::normalise(WS), "C:\\Projects\\Other\\..\\Shop\\.\\docker"));

    // Inside the workspace but not one of its compose files (a label naming any file there).
    let mut setup = Setup::new(&[("compose.yml", "services:\n  api:\n    image: api\n")]);
    setup.on("docker ps", Ok((0, &line(&format!("{WS}\\secrets.txt")), "")));
    let answer = setup.call("connections", json!({})).unwrap();
    assert!(answer["notes"][0].as_str().unwrap().contains("not one of this workspace's compose files"), "{answer}");
    assert!(!setup.runs.lock().unwrap().iter().any(|run| run.args[0] == "compose"));
}

struct FakeChild {
    out: std::cell::RefCell<Vec<Vec<u8>>>,
    killed: std::rc::Rc<std::cell::Cell<bool>>,
}

impl Child for FakeChild {
    fn read_stdout(&self, _: u32) -> Option<Vec<u8>> {
        self.out.borrow_mut().pop()
    }
    fn read_stderr(&self, _: u32) -> Option<Vec<u8>> {
        None
    }
    fn status(&self) -> Option<Status> {
        None
    }
    fn kill(&self) {
        self.killed.set(true);
    }
}

#[test]
fn a_killed_program_is_forgotten_and_output_copies_only_its_tail() {
    let killed = std::rc::Rc::new(std::cell::Cell::new(false));
    let mut children = Children::default();
    let big = vec![b'x'; 100_000];
    let a = children.add(FakeChild { out: vec![b"end".to_vec(), big].into(), killed: killed.clone() });
    let b = children.add(FakeChild { out: Vec::new().into(), killed: std::rc::Rc::default() });
    let (stdout, stderr) = children.output(a, 16);
    assert_eq!((stdout.len(), stderr.len()), (16, 0));
    assert!(stdout.ends_with(b"end"));
    children.kill(a);
    assert!(killed.get());
    assert_eq!(children.len(), 1, "the killed one's entry and output are dropped");
    assert!(children.poll(a).unwrap().killed);
    assert!(children.poll(b).is_none());
}
