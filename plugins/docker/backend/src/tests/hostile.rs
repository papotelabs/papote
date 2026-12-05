//! Hostile input: a name that reads as an option, a docker that fails or prints garbage, hostile files.

use serde_json::json;

use super::*;

#[test]
fn a_name_that_reads_as_an_option_never_reaches_docker() {
    let mut setup = Setup::new(&[("compose.yml", "services:\n  web:\n    image: nginx\n")]);
    let ps = ps_line("shop-web-1", "shop", "web", WS, "nginx", "exited");
    setup.on("docker ps", Ok((0, &ps, "")));
    for id in ["--all", "-f", "--help", "id-shop-web-1 --all", ""] {
        assert!(setup.call("start", json!({ "ids": [id] })).is_err(), "start {id:?}");
        assert!(setup.call("stop", json!({ "ids": ["id-shop-web-1", id] })).is_err(), "stop {id:?}");
        assert!(setup.call("logs", json!({ "id": id })).is_err(), "logs {id:?}");
    }
    for file in ["-f", "--project-directory=/", "../compose.yml", "compose.yml/../../x"] {
        assert!(setup.call("up", json!({ "file": file })).unwrap_err().contains("not one of this workspace's compose files"), "{file}");
    }
    let runs = setup.runs.lock().unwrap();
    assert!(runs.iter().all(|run| run.args.first().is_some_and(|verb| verb == "ps")), "only listings ran: {runs:?}");
}

#[test]
fn a_docker_that_fails_or_prints_garbage_is_an_answer() {
    for stdout in ["not json at all", "{\"id\":", "[1,2,3]", "\u{0}\u{1b}[31m", "{\"id\": 5}"] {
        let mut setup = Setup::new(&[]);
        setup.on("docker ps", Ok((0, stdout, "")));
        let answer = setup.call("containers", json!({})).unwrap();
        assert_eq!(answer["state"], "unavailable", "{stdout:?}");
    }
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((125, "", &"x".repeat(100_000))));
    assert_eq!(setup.call("containers", json!({})).unwrap()["state"], "unavailable");
}

#[test]
fn a_huge_container_list_is_read_and_sorted() {
    let mut setup = Setup::new(&[]);
    let lines: Vec<String> = (0..5000).map(|n| ps_line(&format!("c{n:05}"), "shop", "web", WS, "nginx", "running")).collect();
    let stdout = lines.join("\n");
    setup.on("docker ps", Ok((0, &stdout, "")));
    let answer = setup.call("containers", json!({})).unwrap();
    let containers = answer["containers"].as_array().unwrap();
    assert_eq!(containers.len(), 5000);
    assert_eq!(containers[0]["name"], "c00000");
}

#[test]
fn names_with_control_and_bidi_characters_are_kept_as_data() {
    let mut setup = Setup::new(&[]);
    let name = format!("web{}[2J{}gnp.exe\n--all", '\u{1b}', '\u{202e}');
    setup.on("docker ps", Ok((0, &ps_line(&name, "shop", "web", WS, "nginx", "running"), "")));
    let answer = setup.call("containers", json!({})).unwrap();
    assert_eq!(answer["containers"][0]["name"], name.as_str());
}

#[test]
fn hostile_compose_files_give_services_without_panicking() {
    let hostile = [
        "",
        "services:",
        "services:\n",
        "services:\n\t__proto__:\n\t\timage: x\n",
        "services:\n  __proto__:\n    image: evil\n  constructor:\n    build:\n",
        "services:\n  a: &x\n    image: b\n  b:\n    <<: *x\n",
        "services:\n  \"web\u{202e}\":\n    image: \"\n",
        "\u{feff}services:\n  a:\n    image: x\n",
        "services:\n    a:\n  b:\n image: x\n",
        ":::\n#\n---\n---\nservices: [a, b]\n",
    ];
    for text in hostile {
        let _ = files::read_services(text);
    }
    let services = files::read_services("services:\n  __proto__:\n    image: evil\n").unwrap();
    assert_eq!((services[0].name.as_str(), services[0].image.as_deref()), ("__proto__", Some("evil")));
}

#[test]
fn huge_compose_files_and_dockerfiles_are_read_in_linear_time() {
    let mut text = String::from("services:\n");
    for n in 0..20_000 {
        text.push_str(&format!("  s{n}:\n    image: img{n}\n"));
    }
    assert_eq!(files::read_services(&text).unwrap().len(), 20_000);
    let long_line = format!("services:\n  a:\n    image: {}\n", "\"'#".repeat(100_000));
    assert_eq!(files::read_services(&long_line).unwrap().len(), 1);
    let continued = "RUN a \\n".repeat(50_000);
    assert_eq!(files::read_dockerfile("Dockerfile".into(), &continued).instructions.len(), 1);
}

#[test]
fn a_file_too_large_or_a_tree_too_deep_is_a_problem_not_a_read() {
    let big = "x".repeat(5 << 20);
    let deep = format!("{}Dockerfile", "d/".repeat(30));
    let mut setup = Setup::new(&[
        ("big/Dockerfile", &big),
        (
            &deep, "FROM x
",
        ),
        (
            "Dockerfile",
            "FROM y
",
        ),
    ]);
    let answer = setup.call("files", json!({})).unwrap();
    assert_eq!(answer["dockerfiles"].as_array().unwrap().len(), 1);
    let problems = answer["problems"].to_string();
    assert!(problems.contains("too large") && problems.contains("too deep"), "{problems}");
}

#[test]
fn a_helper_image_that_is_a_flag_or_no_image_reference_never_reaches_docker() {
    for image in ["--privileged", "-v", "busybox --privileged", "Evil Image", "busybox;sh"] {
        let mut setup = connections_setup();
        setup.plugin.settings = json!({ "helperImage": image });
        let error = setup.call("scan", json!({ "project": "shop", "seconds": 0 })).unwrap_err();
        assert!(error.contains("not an image reference"), "{image}: {error}");
        let runs = setup.runs.lock().unwrap();
        assert!(runs.iter().all(|run| run.args.first().is_none_or(|verb| verb != "run")), "{image}: {runs:?}");
    }
    let mut setup = connections_setup();
    setup.plugin.settings = json!({ "helperImage": "registry.example.com:5000/tools/busybox:1.37" });
    setup.on("docker run", Ok((0, "  sl\n", "")));
    assert_eq!(setup.call("scan", json!({ "project": "shop", "seconds": 0 })).unwrap()["state"], "running");
    setup.plugin.tick();
    let runs = setup.runs.lock().unwrap();
    assert!(runs.iter().any(|run| run.args.iter().any(|a| a == "registry.example.com:5000/tools/busybox:1.37")));
}
