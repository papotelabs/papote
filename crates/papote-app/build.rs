//! Tauri's build step. The app's commands are declared here so the ACL knows them: each gets
//! an `allow-<command>` permission, which `capabilities/default.json` grants to the main
//! window only. Without this list every command would be callable from any window.
//!
//! `PAPOTE_RELEASE_URL`, read by `update_source` with `option_env!`, replaces the list of
//! release repositories of `crates/release-repositories.json` with its one address (a debug
//! build reads no list: only this override gives it a repository); a change of it
//! must rebuild the app. The list file itself is embedded with `include_str!`, which already
//! rebuilds on its change. `PAPOTE_RELEASE_INSTALLERS_URL`, the installers prefix of a build
//! made with that override, must rebuild it too; both are vetted here, and a build setting the
//! prefix without the override, or a bad address, is refused ([`vet_release_overrides`]).
//!
//! A debug build (the dev flavour, `Flavour::Dev` in src/flavour.rs) gets its own exe icon,
//! [`DEV_ICON`], so the taskbar tells it from the installed Papote: Windows and
//! `window_icon` read the window's icons from the exe's icon resource.

const COMMANDS: &[&str] = &[
    "launch",
    "boot_status",
    "boot_retry",
    "boot_open_logs",
    "update_status",
    "update_check",
    "update_download",
    "update_cancel",
    "update_install",
    "update_settings_get",
    "update_settings_set",
    "capture_screen",
    "take_capture",
    "global_key_set",
    "dev_loop_status",
    "dev_restart",
    "dev_open_build_log",
    "spell_check",
    "spell_add",
    "app_flavour",
    "notify_clickable",
    "notification_click_ack",
    "notification_remove",
    "remote_backend_get",
    "remote_backend_set",
    "remote_backend_clear",
    "remote_backend_restart",
    "request_attention",
];

/// The Tauri resource (`bundle.resources` of tauri.conf.json): the offline export of the plugins
/// the release carries, made by `tools/release-plugins/build.mjs` (`beforeBuildCommand`) in
/// `<repo>/../papote-target/builtin-plugins`, in cargo's target folder beside the repository
/// (`build.target-dir` of .cargo/config.toml; `tools/release-common/tauri-build.mjs` refuses a
/// release build whose target folder is another). The server registers it as the built-in
/// source (a release build only).
const BUILTIN_PLUGINS: &str = "../../../papote-target/builtin-plugins";

/// The built browser shell (`bundle.resources` of tauri.conf.json, installed as `shell/`): served
/// to a phone by the sidecar's phone access listener. A debug or `cargo check` build has not
/// built it, and Tauri refuses a missing resource: an empty folder stands in, which has no
/// `index.html`, so the server answers `available: false` there.
const SHELL_DIST: &str = "../../shell/dist";

/// The dev build's icon (the installed one with a corner badge), drawn by
/// `icons/make-dev-icon.mjs`. A release embeds tauri.conf.json's `icons/icon.ico`.
const DEV_ICON: &str = "icons/icon-dev.ico";

/// Refuses to build with release overrides the app would refuse at run time: an installers
/// prefix without `PAPOTE_RELEASE_URL`, or a bad address in either, would otherwise ship a
/// build that never updates. The same rule as the app's, from `papote_core`. Neither set (or
/// both blank): nothing to vet, the list is read.
fn vet_release_overrides() {
    let read = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    let repository = read("PAPOTE_RELEASE_URL");
    let installers = read("PAPOTE_RELEASE_INSTALLERS_URL");
    if repository.is_none() && installers.is_none() {
        return;
    }
    if let Err(e) = papote_core::release_repositories::sources(
        repository.as_deref(),
        installers.as_deref(),
        None,
    ) {
        panic!("refusing to build with these release overrides: {e}");
    }
}

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

fn main() {
    // Another checkout's run of this script, in a shared target folder, is not this one's.
    println!("cargo:rerun-if-env-changed=PAPOTE_CHECKOUT");
    println!("cargo:rerun-if-env-changed=PAPOTE_RELEASE_URL");
    println!("cargo:rerun-if-env-changed=PAPOTE_RELEASE_INSTALLERS_URL");
    vet_release_overrides();
    // Tauri refuses a resource that does not exist, and a debug or `cargo check` build never ran
    // the export: an empty folder stands in (a release build runs the script first).
    // A new export is a change of the folder, which bundles it again.
    println!("cargo:rerun-if-changed={BUILTIN_PLUGINS}");
    if let Err(e) = std::fs::create_dir_all(BUILTIN_PLUGINS) {
        panic!("cannot make the resource folder {BUILTIN_PLUGINS}: {e}");
    }
    println!("cargo:rerun-if-changed={SHELL_DIST}");
    if let Err(e) = std::fs::create_dir_all(SHELL_DIST) {
        panic!("cannot make the resource folder {SHELL_DIST}: {e}");
    }
    let mut attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    // `PROFILE` is "debug" for the dev profile, whose debug_assertions make the dev flavour.
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        println!("cargo:rerun-if-changed={DEV_ICON}");
        // Absolute: the resource script that embeds it is compiled in OUT_DIR.
        let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(DEV_ICON);
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new().window_icon_path(icon));
    }
    tauri_build::try_build(attributes).unwrap_or_else(|e| panic!("tauri build step failed: {e:#}"));
}
