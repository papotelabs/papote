use super::*;

fn base(os: HostOs) -> ProgramEnv {
    ProgramEnv {
        os,
        program_dirs: vec![
            PathBuf::from("/usr/bin"),
            PathBuf::from("/opt/node/bin"),
            PathBuf::from("/usr/bin"),
        ],
        home: Some(PathBuf::from("/data/runs/1/home")),
        temp: PathBuf::from("/data/runs/1/tmp"),
        proxy: Some(ProxyAccess {
            address: "127.0.0.1:4000".into(),
            credential: "c0ffee".into(),
        }),
        system_root: Some(PathBuf::from("C:/Windows")),
        extra: vec![
            ("CARGO_HOME".into(), "/cache/cargo".into()),
            ("RUST_LOG".into(), "debug".into()),
        ],
    }
}

#[test]
fn the_environment_is_built_from_the_grant_only() {
    let vars = clean_environment(&base(HostOs::Unix));
    let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("PATH"), Some("/usr/bin:/opt/node/bin"));
    assert_eq!(get("HOME"), Some("/data/runs/1/home"));
    assert_eq!(get("USERPROFILE"), Some("/data/runs/1/home"));
    assert_eq!(get("TMPDIR"), Some("/data/runs/1/tmp"));
    assert_eq!(
        get("HTTPS_PROXY"),
        Some("http://papote:c0ffee@127.0.0.1:4000")
    );
    assert_eq!(get("http_proxy"), get("HTTP_PROXY"));
    assert_eq!(
        get("ALL_PROXY"),
        Some("socks5h://papote:c0ffee@127.0.0.1:4000")
    );
    assert_eq!(get("CARGO_HOME"), Some("/cache/cargo"));
    assert_eq!(get("RUST_LOG"), Some("debug"));
    assert_eq!(get("SystemRoot"), None, "Windows only");
    let names: Vec<&str> = vars.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names.len(), 14, "{names:?}");
}

#[test]
fn no_home_sets_neither_home_variable() {
    let mut env = base(HostOs::Unix);
    env.home = None;
    let vars = clean_environment(&env);
    let names: Vec<&str> = vars.iter().map(|(n, _)| n.as_str()).collect();
    assert!(
        !names.contains(&"HOME") && !names.contains(&"USERPROFILE"),
        "{names:?}"
    );
    assert!(names.contains(&"TMPDIR"));
}

#[test]
fn windows_gets_its_separator_and_system_root_and_no_lowercase_twins() {
    let mut env = base(HostOs::Windows);
    env.proxy = None;
    let vars = clean_environment(&env);
    let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("PATH"), Some("/usr/bin;/opt/node/bin"));
    assert_eq!(get("SystemRoot"), Some("C:/Windows"));
    assert_eq!(get("HTTPS_PROXY"), None, "no proxy, no variable");
    assert_eq!(get("https_proxy"), None);
}

#[test]
fn the_proxy_variables_are_the_same_for_programs_and_native_plugins() {
    let proxy = ProxyAccess {
        address: "127.0.0.1:4000".into(),
        credential: "c0ffee".into(),
    };
    let windows = proxy_variables(HostOs::Windows, &proxy);
    let names: Vec<&str> = windows.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY"]);
    let unix = proxy_variables(HostOs::Unix, &proxy);
    assert_eq!(unix.len(), 6);
    assert!(unix.contains(&(
        "all_proxy".into(),
        "socks5h://papote:c0ffee@127.0.0.1:4000".into()
    )));
}

#[test]
fn a_plugin_sets_any_variable_off_the_denylist() {
    for good in [
        "RUST_LOG",
        "_X",
        "XDG_CACHE_HOME",
        "LDFLAGS",
        "TOOL_CACHE",
        "LANG",
        // In the Git family, but they only make git do less: the Git plugin sets both.
        "GIT_TERMINAL_PROMPT",
        "git_optional_locks",
        "GIT_OPTIONAL_LOCKS",
        // The Git plugin's own credential helper reads it; git never does.
        "GIT_PLUGIN_TOKEN",
        "git_plugin_token",
    ] {
        assert!(check_name(good).is_ok(), "{good}");
    }
    for bad in [
        // Variables by which a granted program runs code of the plugin's choosing.
        "GIT_SSH_COMMAND",
        "GIT_CONFIG_PARAMETERS",
        "git_config_count",
        "GIT_CONFIG_GLOBAL",
        "GIT_EXEC_PATH",
        "GIT_TERMINAL_PROMPT_X",
        "GIT_ASKPASS",
        "PYTHONPATH",
        "PYTHONHOME",
        "JAVA_TOOL_OPTIONS",
        "_JAVA_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "DOTNET_STARTUP_HOOKS",
        "COMPlus_EnableDiagnostics",
        "CARGO_HOME",
        "CARGO_BUILD_RUSTC_WRAPPER",
        "RUSTFLAGS",
        "RUSTC_WRAPPER",
        "npm_config_cache",
        "NPM_CONFIG_SCRIPT_SHELL",
        "RUBYOPT",
        "RUBYLIB",
        "ENV",
        "env",
        "BASH_FUNC_x%%",
        "PROMPT_COMMAND",
        "MAKEFLAGS",
        "CLASSPATH",
        "EDITOR",
        "SSH_ASKPASS",
        "PATH",
        "Path",
        "https_proxy",
        "no_proxy",
        "Socks_Proxy",
        "SystemRoot",
        "SYSTEMROOT",
        "windir",
        "ComSpec",
        "PATHEXT",
        "HOME",
        "TMP",
        "temp",
        "TMPDIR",
        "USERPROFILE",
        "LD_PRELOAD",
        "ld_library_path",
        "DYLD_INSERT_LIBRARIES",
        "PAPOTE_PLUGIN",
        "papote_anything",
        "SSL_CERT_FILE",
        "ssl_cert_dir",
        "CURL_CA_BUNDLE",
        "REQUESTS_CA_BUNDLE",
        "NODE_EXTRA_CA_CERTS",
        "NODE_TLS_REJECT_UNAUTHORIZED",
        "GIT_SSL_NO_VERIFY",
        "GCONV_PATH",
        "node_options",
        "BASH_ENV",
        "PYTHONSTARTUP",
        "PERL5OPT",
        "SSLKEYLOGFILE",
        // A configuration, a toolchain or a package manager the plugin would pick.
        "XDG_CONFIG_HOME",
        "xdg_config_dirs",
        "RIPGREP_CONFIG_PATH",
        "RUSTUP_TOOLCHAIN",
        "rustup_home",
        "GOTOOLCHAIN",
        "CURL_HOME",
        "YARN_RC_FILENAME",
        "yarn_yarn_path",
        "COREPACK_HOME",
        "COREPACK_NPM_REGISTRY",
        "NPM_CONFIG_USERCONFIG",
        "MSBUILDDISABLENODEREUSE",
        "MSBuildSDKsPath",
        "1X",
        "A-B",
        "",
        "A=B",
    ] {
        assert!(check_name(bad).is_err(), "{bad}");
    }
}

#[test]
fn only_the_compiler_wrappers_turned_off_pass_among_rusts_variables() {
    // An empty wrapper only turns a wrapper off: the Rust plugin's untrusted start sets both.
    for name in ALLOWED_EMPTY {
        assert_eq!(check_variable(name, ""), Ok(()), "{name}");
        assert!(
            check_name(name).is_err(),
            "{name} stays denied by its name alone"
        );
    }
    assert_eq!(check_variable("RUST_LOG", "info"), Ok(()));
    for (name, value) in [
        // A wrapper that names a program, a path or anything but nothing.
        ("RUSTC_WRAPPER", "sccache"),
        ("RUSTC_WRAPPER", "./evil"),
        ("RUSTC_WRAPPER", "/cache/wrapper"),
        ("RUSTC_WRAPPER", "C:\\tools\\wrapper.exe"),
        ("RUSTC_WRAPPER", " "),
        ("RUSTC_WORKSPACE_WRAPPER", "sccache"),
        ("RUSTC_WORKSPACE_WRAPPER", "secret:rust/wrapper"),
        // Other casings, even empty.
        ("rustc_wrapper", ""),
        ("Rustc_Wrapper", ""),
        ("rustc_workspace_wrapper", ""),
        ("RUSTC_Workspace_Wrapper", ""),
        // A toolchain: by name rustup may download it, by path it runs the programs there.
        ("RUSTUP_TOOLCHAIN", "1.89.0"),
        ("RUSTUP_TOOLCHAIN", "stable"),
        ("RUSTUP_TOOLCHAIN", "/opt/rust"),
        ("RUSTUP_TOOLCHAIN", "C:\\rust\\toolchain"),
        ("RUSTUP_TOOLCHAIN", "../toolchain"),
        ("RUSTUP_TOOLCHAIN", ""),
        ("rustup_toolchain", "stable"),
        ("Rustup_Toolchain", ""),
        // The rest of the rustc and rustup families, empty or not.
        ("RUSTC", ""),
        ("RUSTC", "/cache/rustc"),
        ("RUSTC_BOOTSTRAP", "1"),
        ("RUSTC_LOG", ""),
        ("RUSTC_WRAPPERS", ""),
        ("RUSTC_WRAPPER_X", ""),
        ("RUSTFLAGS", ""),
        ("RUSTUP_HOME", ""),
        ("RUSTUP_DIST_SERVER", "https://example.org"),
        ("RUSTUP_AUTO_INSTALL", "0"),
        ("CARGO_BUILD_RUSTC_WRAPPER", ""),
        ("CARGO_BUILD_RUSTC", ""),
        // The empty value opens nothing else.
        ("PATH", ""),
        ("LD_PRELOAD", ""),
        ("GIT_SSH_COMMAND", ""),
    ] {
        assert!(check_variable(name, value).is_err(), "{name}={value:?}");
    }
}

#[test]
fn values_are_secrets_folders_or_literals() {
    assert_eq!(
        classify("secret:demo/token"),
        Ok(EnvValue::Secret("secret:demo/token"))
    );
    for folder in ["/cache/tool", "\\cache", "C:\\Users", "c:/x", "/"] {
        assert_eq!(classify(folder), Ok(EnvValue::Folder(folder)), "{folder}");
    }
    for literal in [
        "1",
        "debug",
        "https://example.org/x",
        "a/b",
        "",
        "secret",
        "-C",
    ] {
        assert_eq!(
            classify(literal),
            Ok(EnvValue::Literal(literal)),
            "{literal}"
        );
    }
    assert!(classify("a\0b").is_err());
}
