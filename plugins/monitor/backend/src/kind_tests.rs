use super::*;

fn seen<'a>(name: &'a str, cmd: &'a [String]) -> Seen<'a> {
    Seen {
        name,
        exe: None,
        cmd,
        is_self: false,
    }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_root_is_the_server_whatever_its_name() {
    assert_eq!(
        classify(&seen("papote-server.exe", &[]), None),
        Kind::Server
    );
    assert_eq!(classify(&seen("cargo.exe", &[]), None), Kind::Server);
}

#[test]
fn language_servers_by_name_and_by_script() {
    for name in [
        "rust-analyzer.exe",
        "rust-analyzer-proc-macro-srv.exe",
        "typescript-language-server",
        "gopls",
    ] {
        assert_eq!(
            classify(&seen(name, &[]), Some(Kind::Server)),
            Kind::Lsp,
            "{name}"
        );
    }
    let tsserver = args(&[
        "node",
        "--max-old-space-size=4096",
        r"C:\x\typescript\lib\tsserver.js",
    ]);
    assert_eq!(
        classify(&seen("node.exe", &tsserver), Some(Kind::Plugin)),
        Kind::Lsp
    );
}

#[test]
fn agent_sessions_by_name_and_by_package() {
    assert_eq!(
        classify(&seen("claude.exe", &[]), Some(Kind::Server)),
        Kind::Agent
    );
    let cmd = args(&[
        "node",
        r"C:\npm\node_modules\@anthropic-ai\claude-code\cli.js",
    ]);
    assert_eq!(
        classify(&seen("node.exe", &cmd), Some(Kind::Server)),
        Kind::Agent
    );
}

#[test]
fn plugin_processes() {
    assert_eq!(
        classify(&seen("papote-plugin-runner.exe", &[]), Some(Kind::Server)),
        Kind::Plugin
    );
    let me = Seen {
        is_self: true,
        ..seen("papote-plugin-monitor.exe", &[])
    };
    assert_eq!(classify(&me, Some(Kind::Server)), Kind::Plugin);
    let native = Seen {
        exe: Some(r"C:\Users\x\AppData\Roaming\app.papote\dev\plugin-dev\tool\9-1\tool.exe"),
        ..seen("tool.exe", &[])
    };
    assert_eq!(classify(&native, Some(Kind::Server)), Kind::Plugin);
}

#[test]
fn a_shell_of_the_server_is_a_terminal_and_its_children_follow_it() {
    assert_eq!(
        classify(&seen("pwsh.exe", &[]), Some(Kind::Server)),
        Kind::Terminal
    );
    let vite = args(&["node", "vite", "--port", "1420"]);
    assert_eq!(
        classify(&seen("node.exe", &vite), Some(Kind::Terminal)),
        Kind::Terminal
    );
}

#[test]
fn a_shell_run_by_an_agent_stays_the_agent_s() {
    assert_eq!(
        classify(&seen("bash.exe", &[]), Some(Kind::Agent)),
        Kind::Agent
    );
    assert_eq!(
        classify(&seen("cargo.exe", &[]), Some(Kind::Agent)),
        Kind::Agent
    );
}

#[test]
fn what_a_plugin_runs_is_the_plugin_s_unless_named() {
    assert_eq!(
        classify(&seen("git.exe", &[]), Some(Kind::Plugin)),
        Kind::Plugin
    );
    assert_eq!(
        classify(&seen("rust-analyzer.exe", &[]), Some(Kind::Plugin)),
        Kind::Lsp
    );
}

#[test]
fn console_hosts_and_unknown_children_of_the_server_are_other() {
    assert_eq!(
        classify(&seen("conhost.exe", &[]), Some(Kind::Terminal)),
        Kind::Other
    );
    assert_eq!(
        classify(&seen("helper.exe", &[]), Some(Kind::Server)),
        Kind::Other
    );
}

#[test]
fn kinds_round_trip_their_names() {
    for kind in Kind::ALL {
        assert_eq!(Kind::parse(kind.as_str()), Some(kind));
    }
    assert_eq!(Kind::parse("Server"), None);
}

#[test]
fn the_script_of_an_interpreter() {
    assert_eq!(
        script(&args(&["node", "--inspect", "/a/b/Vite.mjs", "x"])).as_deref(),
        Some("vite.mjs")
    );
    assert_eq!(script(&args(&["node"])), None);
}

/// The code of `-c`, `-e`, `--eval`, `-p` and `--print` may hold a token: never a script.
#[test]
fn the_code_an_interpreter_is_given_is_never_its_script() {
    let code = "import os; os.environ['TOKEN'] = 'ghp_abc/def'";
    for cmd in [
        vec!["python", "-c", code],
        vec!["python3", "-u", "-c", code],
        vec!["python", "-Sc", code],
        vec!["python", "-cprint('ghp_abc')"],
        vec!["python", "-c", "x.py", "/some/file.py"],
        vec!["node", "-e", "fetch('/a/b', {headers: 'ghp_abc'})"],
        vec!["node", "-pe", "process.env.KEY"],
        vec!["node", "-p", "'ghp_abc/def.js'"],
        vec!["node", "--eval", "x = 'ghp_abc/def.js'"],
        vec!["node", "--eval=x = 'ghp_abc/def.js'", "server.js"],
        vec!["node", "--print", "1+1"],
        vec!["deno", "eval", "-e", "x"],
    ] {
        assert_eq!(script(&args(&cmd)), None, "{cmd:?}");
    }
}

#[test]
fn only_a_value_that_looks_like_a_path_is_a_script() {
    for (cmd, want) in [
        (vec!["node", "server.js"], Some("server.js")),
        (
            vec!["node", "--require", "./hook.cjs", "main.js"],
            Some("hook.cjs"),
        ),
        (vec!["python", "App.PY", "--key", "abc"], Some("app.py")),
        (vec!["python", "-X", "dev", r"C:\x\run.py"], Some("run.py")),
        (vec!["deno", "run", "-A", "main.ts"], Some("main.ts")),
        (vec!["node", "ghp_abcdef0123456789"], None),
        (vec!["node", "--inspect", "ghp_abcdef0123456789", "x"], None),
        (vec!["node", "dist/cli"], Some("cli")),
    ] {
        assert_eq!(script(&args(&cmd)).as_deref(), want, "{cmd:?}");
    }
}

#[test]
fn the_module_of_dash_m_is_kept() {
    assert_eq!(
        script(&args(&["python", "-m", "Http.Server", "8000"])).as_deref(),
        Some("http.server")
    );
    assert_eq!(
        script(&args(&["python", "-u", "-m", "pyright"])).as_deref(),
        Some("pyright")
    );
    assert_eq!(script(&args(&["python", "-m"])), None);
}
