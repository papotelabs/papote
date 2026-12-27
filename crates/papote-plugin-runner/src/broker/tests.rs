//! The broker's tests, and the broker the other modules' tests build on.

use super::*;
use crate::state::Lines;
use papote_core::plugin::sandbox::{Access, RunnerLimits};

/// A broker over `preopens`, its reports going to the returned buffer.
pub fn broker(preopens: Vec<Preopen>) -> (Arc<Broker>, crate::state::Captured) {
    broker_in(preopens, PathBuf::from("/app"))
}

/// As [`broker`], with its app data (and so its undo copies) in `app_data`.
pub fn broker_in(
    preopens: Vec<Preopen>,
    app_data: PathBuf,
) -> (Arc<Broker>, crate::state::Captured) {
    broker_protecting(preopens, app_data, vec![])
}

/// As [`broker_in`], with `protected` the paths no write reaches.
pub fn broker_protecting(
    preopens: Vec<Preopen>,
    app_data: PathBuf,
    protected: Vec<PathBuf>,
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
        protected,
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

/// A broker (its secret `token` declared) whose core answers every `secret.read` with `value`,
/// as the host does for a secret the person set. The requests it answers are among the
/// captured lines, with the reports.
pub fn broker_with_secret(value: &'static str) -> (Arc<Broker>, crate::state::Captured) {
    use papote_core::plugin::secrets::SECRET_READ;
    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let (b, captured) = broker(vec![]);
    let (mut to_runner, from_core) = tokio::io::duplex(1 << 16);
    let passed_on = b.core.route(BufReader::new(from_core).lines(), |_| {});
    let asked = captured.clone();
    tokio::spawn(async move {
        // Kept, so the router does not end for want of a reader.
        let _passed_on = passed_on;
        let mut answered = 0;
        loop {
            let reads: Vec<Value> = asked
                .lines()
                .iter()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .filter(|message| message["method"] == SECRET_READ)
                .collect();
            for read in reads.iter().skip(answered) {
                let answer =
                    json!({ "jsonrpc": "2.0", "id": read["id"], "result": { "value": value } });
                if to_runner
                    .write_all(format!("{answer}\n").as_bytes())
                    .await
                    .is_err()
                {
                    return;
                }
            }
            answered = reads.len();
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    (b, captured)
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

#[test]
fn a_write_inside_papotes_own_files_has_no_place_but_a_read_and_the_rest_do() {
    let (b, _) = broker_protecting(
        vec![preopen("/ws", "/workspace", Access::ReadWrite)],
        PathBuf::from("/app"),
        vec![
            PathBuf::from("/ws/.papote/plugin"),
            PathBuf::from("/ws/.papote/instructions.md"),
            PathBuf::from("/ws/.papote/agents"),
        ],
    );
    for protected in [
        "/workspace/.papote/plugin",
        "/workspace/.papote/plugin/plugin.json",
        "/workspace/.papote/instructions.md",
        "/workspace/.papote/agents/writer.md",
    ] {
        assert_eq!(
            host_path(&b, protected, Access::ReadWrite),
            None,
            "{protected}"
        );
        assert!(
            host_path(&b, protected, Access::Read).is_some(),
            "{protected}"
        );
    }
    for free in [
        "/workspace",
        "/workspace/src/main.rs",
        "/workspace/.papote/work/x",
    ] {
        assert!(host_path(&b, free, Access::ReadWrite).is_some(), "{free}");
    }
    // Removing or moving a folder that holds them takes them along.
    assert!(b.write_blocked(Path::new("/ws/.papote"), true));
    assert!(!b.write_blocked(Path::new("/ws/.papote"), false));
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
async fn a_declared_secret_is_resolved_and_its_value_is_in_no_report() {
    const VALUE: &str = "s3cret-value";
    let (b, captured) = broker_with_secret(VALUE);
    assert_eq!(b.resolve("secret:demo/token").await, Ok(VALUE.to_owned()));
    // A scheme word is the request's to split off ([`crate::network`]): here it is no reference.
    let plain = "Bearer secret:demo/token";
    assert_eq!(b.resolve(plain).await, Ok(plain.to_owned()));
    let lines = captured.lines();
    assert!(lines.iter().all(|l| !l.contains(VALUE)), "{lines:?}");
    let reports: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains(r#""method":"activity""#))
        .collect();
    assert_eq!(reports.len(), 1, "{lines:?}");
    assert!(
        reports[0].contains(r#""interface":"secrets""#)
            && reports[0].contains(r#""outcome":"allowed""#),
        "{}",
        reports[0]
    );
}

#[tokio::test]
async fn a_grant_update_applies_at_once_and_reports_say_when_a_tool_call_ran() {
    let (b, captured) = broker(vec![]);
    b.set_in_tool_call(true);
    assert!(b.secret("other").await.is_err());
    b.set_in_tool_call(false);
    b.set_live(LiveGrant {
        network: vec![],
        programs: vec![GrantedProgram::new("git", None)],
        secrets: vec!["token".into(), "other".into()],
    });
    assert_eq!(b.programs()[0].name, "git");
    // Declared now: asked of the core (which this test does not answer), not refused.
    assert!(check_declared("other", &b.secrets()).is_ok());
    let lines = captured.lines();
    assert!(lines[0].contains(r#""inToolCall":true"#), "{}", lines[0]);
    assert!(lines[0].contains(r#""notGranted":true"#), "{}", lines[0]);
}
