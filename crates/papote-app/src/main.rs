//! The Papote desktop app: one window showing the shell, and `papote-server` as its sidecar.
//!
//! At start the app makes a per-launch token, starts the sidecar with it on stdin, reads the
//! ready line, and gives `{ port, token }` to the shell through the `launch` command, reached
//! by `window.__PAPOTE_LAUNCH__()` (defined by an initialization script before the page's own
//! scripts run). If the sidecar dies it is started again with a new token and port, which the
//! shell picks up on its next reconnect. Closing the app closes the sidecar's stdin, which
//! stops it; on Windows a Job object kills it even if the app crashes.
//!
//! While it starts, the boot screen follows it through the `boot-status` event and the
//! `boot_status`, `boot_retry` and `boot_open_logs` commands ([`boot_status`]); the server's
//! log and the start-up lines are kept in `papote.log` ([`log_file`]).
//!
//! The Screenshot plugin's screen capture and system-wide keys are [`screenshot_commands`].
//!
//! Started by its dev script, a debug build runs in the dev loop ([`dev_loop`]): the shell can
//! ask it to exit to be rebuilt and relaunched (`dev_restart`), and the sidecar is told
//! (`--dev-loop`) so agents may ask the person for that restart.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_logger;
mod boot_commands;
mod boot_read;
mod boot_status;
mod capture_store;
mod check_limit;
#[cfg(windows)]
mod close_source;
mod dev_loop;
mod download_guard;
mod error_chain;
mod experimental_flag;
mod flavour;
mod frame_protocol;
mod global_keys;
mod log_file;
#[cfg(test)]
mod mock_ipc;
mod native_menu;
mod options;
mod policy;
#[cfg(windows)]
mod quiet_open;
mod release_mirrors;
mod screen_capture;
mod screenshot_commands;
mod sidecar;
mod supervisor;
mod token;
mod update_commands;
mod update_offer;
mod update_settings;
mod update_source;
mod update_state;
mod updater;
#[cfg(windows)]
mod window_icon;

use anyhow::Context;
use boot_status::{BootFailure, Tracker};
use log_file::{LogFile, now_ms};
use std::sync::Arc;
use std::time::Duration;
use supervisor::{Handle, Launch};
use tauri::webview::PageLoadEvent;
use tauri::{Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use updater::Updates;

/// The window's label; the capability grants `launch` and https-only `open_url` to it alone.
pub(crate) const MAIN: &str = "main";

/// How long `launch` waits for a starting sidecar before answering with an error (the shell
/// then retries with its own backoff).
const LAUNCH_WAIT: Duration = Duration::from_secs(15);

/// How long the sidecar is given to stop, at exit and before an update installs.
pub(crate) const SIDECAR_GRACE: Duration = Duration::from_secs(3);

/// How long the exit waits for `papote.log` to reach the disk, so a stuck writer cannot hang
/// it.
const LOG_FLUSH: Duration = Duration::from_millis(500);

/// Freezes `Object.prototype` in the main frame, before any of the page's own scripts run: what
/// Tauri's `freezePrototype` did, but for the main frame only. Tauri's own setting (off in
/// `tauri.conf.json`) reaches every frame, and a plugin's render frame (`frame_protocol`) must
/// not be frozen: Mermaid assigns properties an object inherits from it (wiki: Diagrams plugin).
///
/// On Windows (and Android) WebView2 injects even "main frame only" scripts into sub-frames, so
/// the script checks it is the top window itself.
const FREEZE_SCRIPT: &str = "if (window.top === window) Object.freeze(Object.prototype);";

/// Defines the seam `shell/src/api/launch.ts` reads. Main frame only: frames (later, plugin
/// embeds) never see it. Non-writable, so page code cannot swap it for another function.
/// Checks it is the top window itself: on Windows a "main frame only" script reaches sub-frames
/// too, and a plugin's render frame must not get the seam.
const INIT_SCRIPT: &str = r#"if (window.top === window) Object.defineProperty(window, "__PAPOTE_LAUNCH__", {
  value: () => window.__TAURI_INTERNALS__.invoke("launch"),
  writable: false,
  configurable: false,
  enumerable: false,
});"#;

/// The sidecar's current port and token. Waits while it (re)starts; fails with a sentence for
/// the person when it could not be started.
#[tauri::command]
async fn launch(
    webview: tauri::Webview,
    sidecar: tauri::State<'_, Handle>,
) -> Result<Launch, String> {
    if webview.label() != MAIN {
        return Err("Only Papote's main window may ask for the backend.".into());
    }
    sidecar.launch(LAUNCH_WAIT).await
}

fn main() -> anyhow::Result<()> {
    let mut context = tauri::generate_context!();
    flavour::prepare(context.config_mut());
    let app = builder().build(context).context("building the Tauri app")?;
    let mut exit_requested = false;
    app.run(move |app, event| on_event(app, event, &mut exit_requested));
    Ok(())
}

/// The app: its plugins, its state and its commands.
fn builder() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        // Must come first: a second launch is turned away before any other plugin or window
        // exists. It exits at once and this instance's window comes forward; the server holds
        // an exclusive lock on the data folder, so a second instance could only fail to boot.
        // Keyed on the identifier, which a dev build has of its own (`flavour`): an installed
        // Papote and a dev build run side by side, each still single.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            screenshot_commands::bring_to_front(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        // External links (the store page's Homepage, Repository, ...) open in the default
        // browser through the shell's `openUrl`; the capability limits it to https. The
        // plugin's own click interceptor stays off: it would be injected into every frame,
        // and one explicit path is easier to audit.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        // Papote's own updates: the shell drives them through the update_* commands only;
        // none of the plugin's own JS commands is granted.
        .plugin(tauri_plugin_updater::Builder::new().build())
        // The system-wide keys of `global` commands (the Screenshot plugin's), registered and
        // released by `global_key_set` only; none of the plugin's own JS commands is granted.
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // Desktop notifications for the bell: the shell checks for it with
        // `plugin:notification|is_permission_granted` and uses the page's `Notification`, which
        // the plugin replaces with the system's own notifications.
        .plugin(tauri_plugin_notification::init())
        // The render frames' loader page (Diagrams plugin): one static page with its own,
        // sandboxed policy, framed hidden by the shell to draw in a realm Tauri has not frozen.
        .register_uri_scheme_protocol(frame_protocol::SCHEME, |_ctx, request| {
            frame_protocol::respond(&request)
        })
        .manage(capture_store::Captures::default())
        .manage(global_keys::GlobalKeys::default())
        .manage(native_menu::Ready::default())
        .invoke_handler(tauri::generate_handler![
            launch,
            boot_commands::boot_status,
            boot_commands::boot_retry,
            boot_commands::boot_open_logs,
            update_commands::update_status,
            update_commands::update_check,
            update_commands::update_download,
            update_commands::update_cancel,
            update_commands::update_install,
            update_commands::update_settings_get,
            update_commands::update_settings_set,
            screenshot_commands::capture_screen,
            screenshot_commands::take_capture,
            screenshot_commands::global_key_set,
            dev_loop::dev_loop_status,
            dev_loop::dev_restart,
            dev_loop::dev_open_build_log,
            native_menu::native_menu_ready,
            native_menu::native_menu_pick,
            flavour::app_flavour,
        ])
        .setup(|app| {
            setup(app)?;
            Ok(())
        })
}

/// The app's events that are logged or acted on: windows closing, the exit asked for, the exit.
fn on_event(app: &tauri::AppHandle, event: RunEvent, exit_requested: &mut bool) {
    match event {
        RunEvent::WindowEvent { label, event, .. } => on_window_event(app, &label, &event),
        RunEvent::ExitRequested { code, .. } => {
            *exit_requested = true;
            say(app, &exit_requested_line(code));
        }
        RunEvent::Exit => on_exit(app, *exit_requested),
        _ => {}
    }
}

/// The line logged when the exit is asked for, with its code or the reason it has none.
fn exit_requested_line(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("exit requested with code {code}"),
        None => "exit requested without a code (the last window closed)".to_owned(),
    }
}

fn on_window_event(app: &tauri::AppHandle, label: &str, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { .. } => say(
            app,
            &format!("window {label}: close requested{}", close_cause(label)),
        ),
        WindowEvent::Destroyed => say(app, &format!("window {label}: destroyed")),
        // The icons' sizes follow the DPI (another monitor, another scale).
        #[cfg(windows)]
        WindowEvent::ScaleFactorChanged { .. } => {
            if let Some(window) = app.get_webview_window(label)
                && let Err(e) = window_icon::apply(&window)
            {
                say(app, &format!("window {label}: setting its icons: {e:#}"));
            }
        }
        _ => {}
    }
}

/// The app exits: the sidecar is stopped, the log flushed, and under the on-quit policy a
/// downloaded update installs.
fn on_exit(app: &tauri::AppHandle, exit_requested: bool) {
    if !exit_requested {
        say(app, "exit without request (Windows session ending?)");
    }
    let sidecar = app.try_state::<Handle>().map(|s| s.inner().clone());
    if sidecar.is_some() {
        say(app, "stopping papote-server (app exiting)");
    }
    flush_log(app);
    if let Some(sidecar) = sidecar {
        tauri::async_runtime::block_on(sidecar.shutdown(SIDECAR_GRACE));
        flush_log(app);
    }
    // Under the on-quit policy a downloaded update installs now, the sidecar stopped.
    if let Some(updates) = app.try_state::<Updates>() {
        updates.install_on_quit();
    }
}

/// Writes an app line to stderr and `papote.log`, so the log says why the app quit.
fn say<R: tauri::Runtime>(app: &tauri::AppHandle<R>, text: &str) {
    eprintln!("papote-app: {text}");
    if let Some(Ok(log)) = app.try_state::<boot_commands::Logs>().as_deref() {
        log.write(now_ms(), "app", &format!("papote-app: {text}"));
    }
}

/// How the close of window `label` arrived, as ` (…)` after `close requested`: on Windows, for the
/// main window, what [`close_source`] saw; elsewhere nothing.
fn close_cause(label: &str) -> String {
    #[cfg(windows)]
    if label == MAIN {
        return format!(" ({})", close_source::take());
    }
    let _ = label;
    String::new()
}

/// Gets the lines said so far into `papote.log` before Windows may end the process.
fn flush_log(app: &tauri::AppHandle) {
    if let Some(Ok(log)) = app.try_state::<boot_commands::Logs>().as_deref() {
        log.flush(LOG_FLUSH);
    }
}

fn setup(app: &mut tauri::App) -> anyhow::Result<()> {
    let mut data_dir = flavour::release_folder(
        app.path()
            .app_data_dir()
            .context("finding the app data folder")?,
    );
    if cfg!(debug_assertions) {
        // Development builds keep their conversations apart from the installed app's.
        data_dir.push("dev");
    }

    let dev_loop = dev_loop::DevLoop::from_env(cfg!(debug_assertions), |name| {
        std::env::var_os(name).filter(|v| !v.is_empty())
    });
    let forced = options::provider_force(std::env::var("PAPOTE_PROVIDER").ok().as_deref())?;
    let logs = open_log(app);
    match &logs {
        // The updater plugin logs through `log`; without a logger its lines vanish.
        Ok(file) => app_logger::install(file.clone()),
        Err(why) => eprintln!("papote-app: {why}"),
    }

    // The dev server's origin, allowed only in a debug build that loads the dev server.
    let dev_origin = (cfg!(debug_assertions) && tauri::is_dev())
        .then(|| {
            app.config()
                .build
                .dev_url
                .as_ref()
                .map(|u| u.origin().ascii_serialization())
        })
        .flatten();

    let exe = std::env::current_exe().context("finding the app's executable")?;
    let program = sidecar::server_beside(&exe).context("finding papote-server")?;
    let starter = sidecar::SidecarStarter {
        program,
        data_dir: data_dir.clone(),
        dev_origin,
        // The sidecar detects and chooses the providers; only a force is passed on.
        forced,
        dev_loop: dev_loop.active(),
        log: logs.as_ref().ok().cloned(),
    };
    if dev_loop.active() {
        say(app.handle(), "running in the dev loop");
    }
    app.manage(dev_loop);

    let tracker = Arc::new(tracker(app.handle().clone(), &logs));
    let handle = app.handle().clone();
    let log_path = logs.as_ref().ok().map(|l| l.path().display().to_string());
    let shown_by = tracker.clone();
    let (sidecar, task) = supervisor::supervise(
        Arc::new(starter),
        policy::RestartPolicy::default(),
        tracker.clone(),
        move |failure| gave_up(&handle, &shown_by, failure, log_path.as_deref()),
    );
    tauri::async_runtime::spawn(task);

    let pubkey = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str());
    let repositories = update_source::resolve(
        update_source::compiled_override(),
        update_source::compiled_list(),
        pubkey,
    );
    let (updates, warning) = Updates::new(
        app.package_info().version.to_string(),
        &data_dir,
        repositories,
        sidecar.clone(),
        MAIN,
    );
    if let Some(warning) = warning {
        eprintln!("papote-app: {warning}; using the default update settings");
    }
    updates.schedule(app.handle().clone());
    app.manage(updates);
    app.manage(sidecar);
    app.manage(tracker);
    app.manage::<boot_commands::Logs>(logs);

    #[cfg(windows)]
    let in_front = quiet_open::foreground();
    let window = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title(flavour::Flavour::current().title())
        .inner_size(1280.0, 800.0)
        .min_inner_size(720.0, 480.0)
        .maximized(true)
        // Opens behind the app the person is using; see `quiet_open` for Windows.
        .focused(false)
        // Both main frame only (`initialization_script`, not `…_for_all_frames`); the freeze first.
        .initialization_script(FREEZE_SCRIPT)
        .initialization_script(INIT_SCRIPT)
        // A reload or navigation: the new page registers its system-wide keys again.
        .on_page_load(|window, page| {
            if page.event() == PageLoadEvent::Started {
                screenshot_commands::page_load_started(window.app_handle());
            }
        })
        .build()
        .context("opening the window")?;
    // The spelling suggestions of the shell's right-click menu; without them its menu still opens.
    if let Err(e) = native_menu::install(&window) {
        eprintln!("papote-app: the spelling suggestions' hook could not be put in place: {e:#}");
    }
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        quiet_open::give_back(in_front, windows::Win32::Foundation::HWND(hwnd.0));
    }
    #[cfg(windows)]
    if let Err(e) = window_icon::apply(&window) {
        eprintln!("papote-app: setting the window's icons: {e:#}");
    }
    // Diagnostics: the `close requested` line says how the close arrived.
    #[cfg(windows)]
    if let Err(e) = close_source::install(&window) {
        eprintln!("papote-app: the close hook could not be put in place: {e:#}");
    }
    #[cfg(not(windows))]
    let _ = window;
    Ok(())
}

/// Opens `papote.log` in the app's log folder (a `dev` subfolder in a debug build, as for
/// the data), or says why it could not.
fn open_log(app: &tauri::App) -> boot_commands::Logs {
    let mut dir = flavour::release_folder(
        app.path()
            .app_log_dir()
            .map_err(|e| format!("Papote's log folder could not be found ({e})."))?,
    );
    if cfg!(debug_assertions) {
        dir.push("dev");
    }
    let path = dir.join(log_file::FILE_NAME);
    LogFile::open(&path).map_err(|e| {
        format!(
            "Papote's log file {} could not be opened ({e}).",
            path.display()
        )
    })
}

/// The boot tracker: each status goes to the main window as a `boot-status` event, each log
/// line to `papote.log`.
fn tracker(app: tauri::AppHandle, logs: &boot_commands::Logs) -> Tracker {
    let log = logs.as_ref().ok().cloned();
    let log_file = log.as_ref().map(|l| l.path().display().to_string());
    Tracker::new(
        // Before the window exists there is no one to tell: the page reads `boot_status`.
        Box::new(move |status| {
            let _ = app.emit_to(MAIN, boot_status::EVENT, status);
        }),
        Box::new(move |line| {
            if let Some(log) = &log {
                log.write(line.at_ms, line.source.name(), &line.text);
            }
        }),
        now_ms,
        log_file,
    )
}

/// Tells of a give-up. The boot screen shows it, with Retry and Open logs, while it is up: for a
/// give-up before any start was ready, and for one the page reads when it loads (`boot_status`).
/// Once a start was ready the screen has handed over to the shell, whose connection banner would
/// only say it is reconnecting, with no Retry: there, and only there, a dialog says it plainly.
fn gave_up(app: &tauri::AppHandle, tracker: &Tracker, failure: &BootFailure, log: Option<&str>) {
    let reason = &failure.reason;
    eprintln!("papote-app: giving up on papote-server: {reason}");
    if !tracker.has_been_ready() {
        return;
    }
    let log = log.map(|p| format!(" Its log is {p}.")).unwrap_or_default();
    app.dialog()
        .message(format!(
            "Papote's backend stopped and could not be started again, so conversations cannot \
             be opened.\n\nPapote couldn't start: {reason}\n\nClose Papote and open it again. \
             If this happens again, the message above says what went wrong.{log}"
        ))
        .title("Papote stopped working")
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_line_says_its_code_or_why_there_is_none() {
        assert_eq!(exit_requested_line(Some(0)), "exit requested with code 0");
        assert_eq!(exit_requested_line(Some(-1)), "exit requested with code -1");
        assert_eq!(
            exit_requested_line(None),
            "exit requested without a code (the last window closed)"
        );
    }
}
