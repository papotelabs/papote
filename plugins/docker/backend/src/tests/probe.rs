//! The engine's answer kept while it cannot list the containers (`probe.rs`): shared by
//! Containers and Connections for a short while, asked again when it is over, on Read again, after
//! an engine start and when the `command` setting changes; and what is a state is no notice.

use papote_plugin_sdk::{Outbox, Plugin};
use serde_json::json;

use super::{Setup, ps_line};
use crate::host::RunError;
use crate::probe::KEEP_MS;

const STOPPED: &str = "Cannot connect to the Docker daemon at unix:///var/run/docker.sock.";

/// A setup whose engine is stopped, already asked once by Containers.
fn stopped() -> Setup {
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((1, "", STOPPED)));
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "unavailable");
    setup
}

fn asked(setup: &Setup) -> usize {
    setup.runs.lock().unwrap().len()
}

#[test]
fn an_engine_that_does_not_answer_is_not_asked_again_for_a_while_by_either_sub_tab() {
    let mut setup = stopped();
    *setup.clock.lock().unwrap() += KEEP_MS - 1;
    let again = setup.call("containers", json!({ "all": true })).unwrap();
    let connections = setup.call("connections", json!({})).unwrap();
    assert_eq!((again["state"].clone(), connections["state"].clone()), (json!("unavailable"), json!("unavailable")));
    assert_eq!(again["message"], connections["message"]);
    assert_eq!(asked(&setup), 1, "the kept answer, no program run");
}

#[test]
fn the_kept_answer_ends_and_a_list_that_works_is_never_kept() {
    let mut setup = stopped();
    // The engine was started meanwhile.
    setup.answers.lock().unwrap().clear();
    setup.on("docker ps", Ok((0, &ps_line("loose", "", "", "", "redis", "running"), "")));
    *setup.clock.lock().unwrap() += KEEP_MS;
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "available");
    assert_eq!(asked(&setup), 2);
    setup.call("containers", json!({})).unwrap();
    setup.call("connections", json!({})).unwrap();
    assert_eq!(asked(&setup), 4, "an engine that answers is asked every time");
}

#[test]
fn read_again_and_an_engine_start_ask_at_once() {
    let mut setup = stopped();
    assert_eq!(setup.call("containers", json!({ "fresh": true })).unwrap()["state"], "unavailable");
    assert_eq!(setup.call("connections", json!({ "fresh": true })).unwrap()["state"], "unavailable");
    assert_eq!(asked(&setup), 3);
    setup.call("containers", json!({})).unwrap();
    assert_eq!(asked(&setup), 3, "the forced read's answer is kept in its turn");

    setup.on("docker desktop", Ok((0, "", "")));
    setup.call("engineStart", json!({})).unwrap();
    setup.call("containers", json!({})).unwrap();
    assert_eq!(setup.runs.lock().unwrap().iter().filter(|run| run.args[0] == "ps").count(), 4);
}

#[test]
fn a_changed_command_setting_asks_the_new_program() {
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Err(RunError::ProgramMissing("not found".into())));
    setup.on("podman ps", Ok((0, "", "")));
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "missing");
    assert_eq!(setup.call("connections", json!({})).unwrap()["state"], "missing");
    assert_eq!(asked(&setup), 1);
    setup.plugin.settings = json!({ "command": "podman" });
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "available");
}

#[test]
fn docker_not_set_up_or_found_stopped_is_no_notice_but_an_engine_that_stops_answering_is() {
    let notices = |setup: &mut Setup| {
        let mut out = Outbox::default();
        Plugin::handle(&mut setup.plugin, "containers", &json!({ "fresh": true }), &mut out).unwrap();
        out.take().len()
    };
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Err(RunError::ProgramMissing("not found".into())));
    assert_eq!(notices(&mut setup), 0, "missing is a state the tab draws");

    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((1, "", STOPPED)));
    assert_eq!(notices(&mut setup), 0, "found stopped at the first look");

    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((0, "", "")));
    setup.on("docker ps", Ok((1, "", STOPPED)));
    assert_eq!(notices(&mut setup), 0);
    assert_eq!(notices(&mut setup), 1, "it answered, then did not");
    assert_eq!(notices(&mut setup), 0, "told once");
}
