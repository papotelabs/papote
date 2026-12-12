//! The broker's tests, and the broker the other modules' tests build on.

use super::*;
use crate::state::Lines;
use papote_core::plugin::sandbox::RunnerLimits;

/// A broker over `preopens`, its reports going to the returned buffer.
pub fn broker(preopens: Vec<Preopen>) -> (Arc<Broker>, crate::state::Captured) {
    broker_in(preopens, PathBuf::from("/app"))
}

/// As [`broker`], with its app data (and so its undo copies) in `app_data`.
pub fn broker_in(
    preopens: Vec<Preopen>,
    app_data: PathBuf,
) -> (Arc<Broker>, crate::state::Captured) {
    let (lines, captured) = Lines::captured();
    let config = StartConfig {
        plugin: PluginId::parse("demo").unwrap_or_else(|_| unreachable!()),
        workspace: WorkspaceSlug::parse("acme").unwrap_or_else(|_| unreachable!()),
        component: PathBuf::from("/c.wasm"),
        compiled_root: PathBuf::from("/app/compiled"),
        compiled_cache: PathBuf::from("/app/compiled/demo"),
        app_data,
        own_data: PathBuf::from("/app/data"),
        own_cache: PathBuf::from("/app/cache"),
        preopens,
        network: vec![],
        programs: vec![],
        secrets: vec!["token".into()],
        limits: RunnerLimits::default(),
        proxy: None,
        homes: vec![],
    };
    let broker = Broker::new(&config, Core::new(lines));
    // As the runner's start does: the folders there now are the ones opened.
    let opened: Vec<_> = config
        .preopens
        .iter()
        .filter_map(|p| crate::preopen::open(&p.host, &p.guest, p.access).ok())
        .collect();
    broker.pin(&opened);
    (broker, captured)
}

/// Makes `link` a junction to `target`, as the person may (`mklink /J` needs no privilege).
#[cfg(windows)]
pub(crate) async fn link_to(link: &Path, target: &Path) {
    let spec = papote_process::Spec::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target);
    let status = papote_process::spawn(&spec)
        .unwrap_or_else(|e| panic!("mklink: {e}"))
        .wait()
        .await
        .unwrap_or_else(|e| panic!("mklink: {e}"));
    assert!(status.success(), "mklink /J failed");
}

/// Makes `link` a symbolic link to `target`, as a component may inside a read-write root.
#[cfg(unix)]
pub(crate) async fn link_to(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap_or_else(|e| panic!("symlink: {e}"));
}

fn preopen(host: &str, guest: &str, access: Access) -> Preopen {
    Preopen {
        host: PathBuf::from(host),
        guest: guest.into(),
        access,
    }
}

/// The host path of `guest` by the text, as [`Broker::locate`] finds it.
pub(crate) fn host_path(b: &Broker, guest: &str, access: Access) -> Option<PathBuf> {
    b.locate(guest, access).map(|(_, path)| path)
}

#[test]
fn a_folder_named_in_the_component_maps_to_its_pre_open() {
    let (b, _) = broker(vec![
        preopen("/ws", "/workspace", Access::Read),
        preopen("/ws/out", "/workspace/out", Access::ReadWrite),
        preopen("/app/data", "/data", Access::ReadWrite),
    ]);
    assert_eq!(
        host_path(&b, "/workspace/src", Access::Read),
        Some(PathBuf::from("/ws/src"))
    );
    assert_eq!(
        host_path(&b, "/workspace/out/x", Access::ReadWrite),
        Some(PathBuf::from("/ws/out/x"))
    );
    assert_eq!(host_path(&b, "/workspace/src", Access::ReadWrite), None);
    assert_eq!(
        host_path(&b, "/data", Access::ReadWrite),
        Some(PathBuf::from("/app/data"))
    );
    for bad in [
        "/workspace/../etc",
        "/workspacex",
        "/etc",
        "/data/./x",
        "workspace",
    ] {
        assert_eq!(host_path(&b, bad, Access::Read), None, "{bad}");
    }
}

#[tokio::test]
async fn references_to_undeclared_or_foreign_secrets_are_refused_and_reported() {
    let (b, captured) = broker(vec![]);
    assert_eq!(b.resolve("plain").await, Ok("plain".to_owned()));
    assert!(b.resolve("secret:other/token").await.is_err());
    assert!(b.resolve("secret:demo/nope").await.is_err());
    assert!(b.secret("nope").await.is_err());
    let lines = captured.lines();
    assert_eq!(lines.len(), 3, "{lines:?}");
    for line in &lines {
        assert!(line.contains(r#""method":"activity""#), "{line}");
        assert!(line.contains(r#""outcome":"refused""#), "{line}");
        assert!(line.contains(r#""interface":"secrets""#), "{line}");
    }
    // Another plugin's secret is no grant's to give; an own undeclared one is.
    let not_granted: Vec<bool> = lines
        .iter()
        .map(|l| l.contains(r#""notGranted":true"#))
        .collect();
    assert_eq!(not_granted, [false, true, true]);
}

#[tokio::test]
async fn a_grant_update_applies_at_once_and_reports_say_when_a_tool_call_ran() {
    let (b, captured) = broker(vec![]);
    b.set_in_tool_call(true);
    assert!(b.secret("other").await.is_err());
    b.set_in_tool_call(false);
    b.set_live(LiveGrant {
        network: vec![],
        programs: vec![GrantedProgram {
            name: "git".into(),
            path: None,
        }],
        secrets: vec!["token".into(), "other".into()],
    });
    assert_eq!(b.programs()[0].name, "git");
    // Declared now: asked of the core (which this test does not answer), not refused.
    assert!(check_declared("other", &b.secrets()).is_ok());
    let lines = captured.lines();
    assert!(lines[0].contains(r#""inToolCall":true"#), "{}", lines[0]);
    assert!(lines[0].contains(r#""notGranted":true"#), "{}", lines[0]);
}
