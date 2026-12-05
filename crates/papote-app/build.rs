//! Tauri's build step. The app's commands are declared here so the ACL knows them: each gets
//! an `allow-<command>` permission, which `capabilities/default.json` grants to the main
//! window only. Without this list every command would be callable from any window.
//!
//! `PAPOTE_RELEASE_URL`, read by `update_source` with `option_env!`, replaces the list of
//! release repositories of `crates/release-repositories.json` with its one address (a debug
//! build reads no list: only this override gives it a repository); a change of it
//! must rebuild the app. The list file itself is embedded with `include_str!`, which already
//! rebuilds on its change.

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
    "native_menu_ready",
    "native_menu_pick",
];

/// The Tauri resource (`bundle.resources` of tauri.conf.json): the offline export of the plugins
/// the release carries, made by `tools/release-plugins/build.mjs` (`beforeBuildCommand`) in
/// `<repo>/../papote-target/builtin-plugins`, in cargo's target folder beside the repository
/// (`build.target-dir` of .cargo/config.toml; `tools/release-common/tauri-build.mjs` refuses a
/// release build whose target folder is another). The server registers it as the built-in
/// source (a release build only).
const BUILTIN_PLUGINS: &str = "../../../papote-target/builtin-plugins";

fn main() {
    println!("cargo:rerun-if-env-changed=PAPOTE_RELEASE_URL");
    // Tauri refuses a resource that does not exist, and a debug or `cargo check` build never ran
    // the export: an empty folder stands in (a release build runs the script first).
    // A new export is a change of the folder, which bundles it again.
    println!("cargo:rerun-if-changed={BUILTIN_PLUGINS}");
    if let Err(e) = std::fs::create_dir_all(BUILTIN_PLUGINS) {
        panic!("cannot make the resource folder {BUILTIN_PLUGINS}: {e}");
    }
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .unwrap_or_else(|e| panic!("tauri build step failed: {e:#}"));
}
