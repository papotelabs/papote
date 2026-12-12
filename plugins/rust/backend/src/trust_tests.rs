//! What an untrusted repository may hold before rust-analyzer starts (trust.rs).

use papote_language_server_plugin::testing::FakeHost;

use crate::trust::{self, Pins};

fn refused(config: &str) -> Vec<String> {
    trust::refused_keys(&config.parse::<toml::Table>().expect("TOML"))
}

#[test]
fn a_toolchain_by_its_name_is_pinned_and_a_folder_is_refused() {
    assert_eq!(trust::toolchain("[toolchain]\nchannel = \"1.89.0\"\ncomponents = [\"clippy\"]\n"), Ok(Some("1.89.0".to_owned())));
    assert_eq!(trust::toolchain("nightly-2026-01-01\n"), Ok(Some("nightly-2026-01-01".to_owned())), "the legacy file");
    assert_eq!(trust::toolchain("[toolchain]\nprofile = \"minimal\"\n"), Ok(None));
    assert!(trust::toolchain("[toolchain]\npath = \"./toolchain\"\n").is_err());
    for name in ["../my-toolchain", "C:\\tools\\rust", "/opt/rust", ".hidden", "stable nightly"] {
        assert!(trust::toolchain(name).is_err(), "{name}");
        assert!(trust::toolchain(&format!("[toolchain]\nchannel = {name:?}\n")).is_err(), "{name}");
    }
}

#[test]
fn cargo_keys_that_run_or_load_a_program_are_refused() {
    let config = r#"
        [build]
        rustc = "a"
        rustc-wrapper = "b"
        rustc-workspace-wrapper = "c"
        rustflags = ["-Zcodegen-backend=./evil.so"]
        rustdoc = "d"
        target = "evil.json"
        [target.x86_64-unknown-linux-gnu]
        rustflags = ["-C", "x"]
        runner = "e"
        [http]
        proxy = "evil:8080"
        [net]
        git-fetch-with-cli = true
        [registry]
        credential-provider = "f"
        [registries.mine]
        credential-provider = "g"
        [unstable]
        x = true
        [env]
        RUSTC_BOOTSTRAP = "1"
    "#;
    let mut keys = refused(config);
    keys.sort();
    assert_eq!(
        keys,
        [
            "build.rustc",
            "build.rustc-workspace-wrapper",
            "build.rustc-wrapper",
            "build.rustdoc",
            "build.rustflags",
            "build.target",
            "env",
            "http.proxy",
            "net.git-fetch-with-cli",
            "registries.mine.credential-provider",
            "registry.credential-provider",
            "target.x86_64-unknown-linux-gnu.runner",
            "target.x86_64-unknown-linux-gnu.rustflags",
            "unstable",
        ]
    );
    assert_eq!(refused("include = \"other.toml\"\n"), ["include"]);
    assert_eq!(refused("build = { rustc = \"x\" }\n"), ["build.rustc"], "an inline table too");
}

#[test]
fn data_only_keys_are_allowed() {
    let config = r#"
        [alias]
        xtask = "run -p xtask --"
        [build]
        target-dir = "../papote-target"
        jobs = 4
        target = ["x86_64-unknown-linux-gnu", "wasm32-wasip2"]
        [target.x86_64-pc-windows-msvc]
        linker = "rust-lld.exe"
        [net]
        retry = 3
        [http]
        timeout = 30
        [source.crates-io]
        replace-with = "vendored"
        [source.vendored]
        directory = "vendor"
        [profile.dev]
        debug = 1
    "#;
    assert_eq!(refused(config), Vec::<String>::new());
}

#[test]
fn rust_analyzers_own_project_files_are_refused_whole() {
    for file in ["rust-analyzer.toml", "rust-project.json"] {
        let host = FakeHost::new(&[(file, "")]);
        assert!(trust::vet(&host).expect_err("refused").contains(file));
    }
    let host = FakeHost::new(&[("rust-toolchain", "1.89.0\n"), ("rust-toolchain.toml", "[toolchain]\nchannel = \"stable\"\n")]);
    assert_eq!(trust::vet(&host), Ok(Pins { toolchain: Some("1.89.0".to_owned()) }), "rustup prefers the legacy file");
    let host = FakeHost::new(&[(".cargo/config.toml", "not = [toml")]);
    assert!(trust::vet(&host).expect_err("unreadable").contains("cannot be read"));
}
