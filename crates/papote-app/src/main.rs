//! The Papote desktop app: one window showing the shell, and `papote-server` as its sidecar.
//!
//! At start the app makes a per-launch token, starts the sidecar with it on stdin, reads the
//! ready line, and gives `{ port, token }` to the shell through the `launch` command, reached
//! by `window.__PAPOTE_LAUNCH__()` (defined with the app's launch key by an initialization
//! script before the page's own scripts run, [`init_scripts`]). Started in safe mode
//! ([`safe_mode`]), the page is told to leave plugins' interface changes off. If the sidecar dies it is started again with a new token and port, which the
//! shell picks up on its next reconnect. Closing the app closes the sidecar's stdin, which
//! stops it; on Windows a Job object kills it even if the app crashes.
//!
//! While it starts, the boot screen follows it through the `boot-status` event and the
//! `boot_status`, `boot_retry` and `boot_open_logs` commands ([`boot_status`]); the server's
//! log and the start-up lines are kept in `papote.log` ([`log_file`]).
//!
//! The window opens as it was left, maximised or not, at its size and place ([`window_keeper`]).
//!
//! The Screenshot plugin's screen capture and system-wide keys are [`screenshot_commands`].
//!
//! Started by its dev script, a debug build runs in the dev loop ([`dev_loop`]): the shell can
//! ask it to exit to be rebuilt and relaunched (`dev_restart`), and the sidecar is told
//! (`--dev-loop`) so agents may ask the person for that restart.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod app_events;
mod app_logger;
mod atomic_write;
mod attention;
mod boot_commands;
mod boot_read;
mod boot_status;
mod capture_store;
mod check_limit;
#[cfg(windows)]
mod close_source;
mod dev_loop;
mod download_guard;
mod download_redirect;
mod error_chain;
mod experimental_flag;
mod flavour;
mod frame_protocol;
mod global_keys;
mod init_scripts;
mod log_file;
mod main_window;
#[cfg(test)]
mod mock_ipc;
mod notify_click;
mod notify_remove;
mod options;
mod policy;
#[cfg(windows)]
mod quiet_open;
mod release_mirrors;
mod remote;
mod remote_address;
mod remote_commands;
mod remote_csp;
#[cfg(test)]
mod remote_http_testing;
mod remote_key_file;
mod remote_keys;
mod remote_session;
#[cfg(test)]
mod remote_testing;
mod safe_mode;
mod screen_capture;
mod screenshot_commands;
mod sidecar;
mod spelling;
mod start_failure;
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
mod window_keeper;
mod window_memory;
#[cfg(windows)]
mod window_placement;

use anyhow::Context;
use boot_status::{BootFailure, Tracker};
use init_scripts::LaunchKey;
use log_file::{LogFile, now_ms};
use std::sync::Arc;
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use updater::Updates;

/// The main window's label. `capabilities/default.json` grants the app's own commands (and the
/// few plugin permissions the shell uses) to it alone, and each command checks it again
/// ([`main_window`]).
pub(crate) const MAIN: &str = "main";

/// How long the exit waits for `papote.log` to reach the disk, so a stuck writer cannot hang
/// it.
const LOG_FLUSH: Duration = Duration::from_millis(500);

/// The WebView2's command line (Windows). Giving one replaces the one wry gives by default, so
/// that default comes first (its `--disable-features`: no mini menus, no SmartScreen); then the
/// autoplay policy, so the shell's notification sounds (Web Audio) play before the person's first
/// press or key in the window. Named here rather than left to wry's default, which may change.
#[cfg(windows)]
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
                            --autoplay-policy=no-user-gesture-required";

fn main() -> anyhow::Result<()> {
    // Before the sidecar or any other child starts: they inherit it, and a child failing to
    // start then exits with a code rather than raising a modal box on the person's screen.
    papote_process::quiet_error_boxes();
    let mut context = tauri::generate_context!();
    flavour::prepare(context.config_mut());
    // The window's connection policy allows only the backend in use: fixed before the app builds.
    // The remote backend setting is read here, once (its address only), and handed to the setup.
    let startup = remote_csp::apply(context.config_mut());
    let app = match builder(startup)
        .build(context)
        .context("building the Tauri app")
    {
        Ok(app) => app,
        Err(e) => {
            // No console in a release build: say it where the person looks.
            start_failure::show(&e);
            return Err(e);
        }
    };
    let mut exit_requested = false;
    app.run(move |app, event| app_events::on_event(app, event, &mut exit_requested));
    Ok(())
}

/// The app: its plugins, its state and its commands.
fn builder(startup: remote_csp::Startup) -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        // Must come first: a second launch is turned away before any other plugin or window
        // exists. It exits at once and this instance's window comes forward; the server holds
        // an exclusive lock on the data folder, so a second instance could only fail to boot.
        // Keyed on the identifier, which a dev build has of its own (`flavour`): an installed
        // Papote and a dev build run side by side, each still single.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            screenshot_commands::bring_to_front(app, "Papote was launched again");
        }))
        .plugin(tauri_plugin_dialog::init())
        // External links (the store page's Homepage, Repository, ...) open in the default
        // browser through the shell's `openUrl`; the capability limits it to https, and to
        // http on this machine (`localhost`, `127.0.0.1`, `[::1]`: a dev server's page). The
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
        // `plugin:notification|is_permission_granted` and shows them with the plugin's `notify`,
        // or with `notify_clickable` (`notify_click`) for one whose click opens its entry.
        .plugin(tauri_plugin_notification::init())
        // The render frames' loader page (Diagrams plugin): one static page with its own,
        // sandboxed policy, framed hidden by the shell to draw in a realm Tauri has not frozen.
        .register_uri_scheme_protocol(frame_protocol::SCHEME, |ctx, request| {
            let dev = main_window::dev_origin(ctx.app_handle().config());
            frame_protocol::respond(&request, dev.as_deref())
        })
        .manage(capture_store::Captures::default())
        .manage(global_keys::GlobalKeys::default())
        // The notification click whose focus waits for the shell's `notification_click_ack`.
        .manage(notify_click::PendingFocus::default())
        // Behind `shell_only`: a request from another origin than the main page's (a plugin's
        // render frame, were its isolation to fail) is refused before any command runs.
        .invoke_handler(main_window::shell_only(tauri::generate_handler![
            boot_commands::launch,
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
            spelling::spell_check,
            spelling::spell_add,
            flavour::app_flavour,
            notify_click::notify_clickable,
            notify_click::notification_click_ack,
            notify_remove::notification_remove,
            remote_commands::remote_backend_get,
            remote_commands::remote_backend_set,
            remote_commands::remote_backend_clear,
            remote_commands::remote_backend_restart,
            attention::request_attention,
        ]))
        .setup(move |app| {
            // The log first, so that a failed setup is in it.
            let logs = open_log(app);
            let log = logs.as_ref().ok().cloned();
            if let Err(e) = setup(app, logs, &startup) {
                if let Some(log) = log {
                    log.write(now_ms(), "app", &start_failure::message(&e));
                    log.flush(LOG_FLUSH);
                }
                return Err(e.into());
            }
            Ok(())
        })
}

/// Writes an app line to stderr and `papote.log`, so the log says why the app quit.
fn say<R: tauri::Runtime>(app: &tauri::AppHandle<R>, text: &str) {
    eprintln!("papote-app: {text}");
    if let Some(Ok(log)) = app.try_state::<boot_commands::Logs>().as_deref() {
        log.write(now_ms(), "app", &format!("papote-app: {text}"));
    }
}

/// Everything the app needs before its window opens; `logs` is `papote.log`, already open.
fn setup(
    app: &mut tauri::App,
    logs: boot_commands::Logs,
    startup: &remote_csp::Startup,
) -> anyhow::Result<()> {
    // Read first, while the key the person holds to ask for it is still down.
    let safe_mode = safe_mode::requested(
        std::env::args_os(),
        std::env::var_os(safe_mode::ENV).as_deref(),
        safe_mode::shift_held(),
    );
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
    let forced =
        papote_core::provider_pick::forced(std::env::var("PAPOTE_PROVIDER").ok().as_deref())?;
    match &logs {
        // The updater plugin logs through `log`; without a logger its lines vanish.
        Ok(file) => app_logger::install(file.clone()),
        Err(why) => eprintln!("papote-app: {why}"),
    }

    // The dev server's origin, allowed only in a debug build that loads the dev server.
    let dev_origin = main_window::dev_origin(app.config());

    // The remote backend setting, read once (before the app was built, for the window's policy):
    // the window is connected to it until the app restarts. No key is read here.
    let (remote, remote_notes) = remote_commands::RemoteState::start(&data_dir, startup);
    let remote = Arc::new(remote);
    let remote_in_use = remote.running != remote::Resolved::Local;

    let exe = std::env::current_exe().context("finding the app's executable")?;
    let program = match sidecar::server_beside(&exe) {
        Some(program) => program,
        // Never started with a remote backend: its absence is no failure.
        None if remote_in_use => std::path::PathBuf::new(),
        None => return Err(anyhow::anyhow!("finding papote-server")),
    };
    let starter = sidecar::SidecarStarter {
        program,
        data_dir: data_dir.clone(),
        dev_origin: dev_origin.clone(),
        // The sidecar detects and chooses the providers; only a force is passed on.
        forced,
        dev_loop: dev_loop.active(),
        log: logs.as_ref().ok().cloned(),
    };
    if dev_loop.active() {
        say(app.handle(), "running in the dev loop");
    }
    if safe_mode {
        say(
            app.handle(),
            "safe mode: plugins' interface changes are off",
        );
    }
    let launch_key = LaunchKey::generate().context("making the launch key")?;
    let scripts = init_scripts::scripts(safe_mode, &launch_key);
    app.manage(launch_key);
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
    if remote_in_use {
        // No sidecar: the boot screen has nothing to wait for, and `launch` answers (or says why
        // the setting is unusable) from the page.
        sidecar.hold_back();
        tracker.ready();
    }
    tauri::async_runtime::spawn(task);
    app.manage(remote.clone());

    let pubkey = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str());
    let sources = update_source::resolve(
        update_source::compiled_override(),
        update_source::compiled_installers_override(),
        update_source::compiled_list(),
        pubkey,
    );
    let (updates, warning) = Updates::new(
        app.package_info().version.to_string(),
        &data_dir,
        sources,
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
    // In the app's log, which a release build has (stderr it has not).
    for note in &remote_notes {
        say(app.handle(), note);
    }
    match &remote.running {
        remote::Resolved::Local => {}
        remote::Resolved::Remote { address, source } => say(
            app.handle(),
            &format!("using the remote backend {address} ({source:?} setting); no sidecar"),
        ),
        remote::Resolved::Broken(why) => say(
            app.handle(),
            &format!("the remote backend setting is unusable: {why}"),
        ),
    }

    // As the window was left: maximised or not, its size and place (`window_memory`).
    let opening = window_keeper::start(app, &data_dir);
    #[cfg(windows)]
    let in_front = quiet_open::foreground();
    let mut builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title(flavour::Flavour::current().title())
        .min_inner_size(window_memory::MIN_SIZE.0, window_memory::MIN_SIZE.1)
        // Opens behind the app the person is using; see `quiet_open` for Windows.
        .focused(false);
    builder = window_keeper::place(builder, &opening);
    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(BROWSER_ARGS);
    }
    // All main frame only (`initialization_script`, not `…_for_all_frames`); the freeze first.
    for script in &scripts {
        builder = builder.initialization_script(script);
    }
    // The window never shows another origin than the app's own (and the dev server's). On
    // Windows only: WebView2 asks this for the top frame alone. WebKitGTK and WKWebView ask it
    // for every frame's navigation without saying which frame it is (wry 0.57), so there the
    // guard would cancel each plugin frame, whose origin is never the app's own.
    #[cfg(windows)]
    {
        builder = builder
            .on_navigation(move |url| main_window::allows_navigation(url, dev_origin.as_deref()));
    }
    let window = builder
        // A reload or navigation: the new page registers its system-wide keys again.
        .on_page_load(|window, page| {
            if page.event() == PageLoadEvent::Started {
                screenshot_commands::page_load_started(window.app_handle());
            }
        })
        .build()
        .context("opening the window")?;
    window_keeper::settle(&window, &opening);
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
