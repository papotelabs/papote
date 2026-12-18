//! A native (power) plugin reads its declared secrets itself, with `secret.read`, at the call
//! that needs them (wiki: Secrets › How a plugin uses one): the runner's rules (declared by its
//! grant, a value set, the store open), every read logged in Activity by the host and never
//! the value, a locked store marking the call `secretStoreLocked` and telling the person; and
//! a running plugin is sent `secret.changed { id, set }` when the person sets or clears one.
//! The store is the core's in-memory one behind the real `SecretService`. Node must be on the
//! PATH: the plugin is the `secrets/keeper` fixture.

use papote_core::fakes::{FakeClock, RecordingSink};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::mcp::ToolOutcome;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::secrets::{SecretReadError, SecretSource};
use papote_core::secret_store::SecretText;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::secret_store::service::SecretService;
use papote_core::time::Timestamp;
use papote_plugin_host::sandbox::Secrets;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const VALUE: &str = "ghp_KEEPER_VALUE_NEVER_ELSEWHERE";

/// The service, bound once it exists: it reads the host's manifests, the host reads from it.
#[derive(Default)]
struct Late(OnceLock<Arc<SecretService>>);

#[async_trait::async_trait]
impl SecretSource for Late {
    async fn read(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, SecretReadError> {
        let service = self
            .0
            .get()
            .ok_or(SecretReadError::Unavailable("unbound".into()))?;
        service.read(workspace, plugin, id).await
    }
}

struct World {
    host: Host,
    service: Arc<SecretService>,
    /// The host's sink: Activity.
    activity: Arc<RecordingSink>,
    /// The service's sink: its notices.
    notices: Arc<RecordingSink>,
    _dir: tempfile::TempDir,
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn keeper() -> PluginId {
    PluginId::parse("keeper").unwrap()
}

fn world() -> World {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/secrets");
    let (catalog, warnings) = Catalog::load(&[fixtures]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let dir = tempfile::tempdir().unwrap();
    let late = Arc::new(Late::default());
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: dir.path().join("app"),
        home: None,
        proxy: None,
        secrets: Secrets(late.clone()),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let activity = Arc::new(RecordingSink::default());
    let host = Host::with_sandbox(
        catalog,
        activity.clone(),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    let notices = Arc::new(RecordingSink::default());
    let service = Arc::new(SecretService::new(
        Arc::new(MemorySecretStore::new(true)),
        Arc::new(host.clone()),
        notices.clone(),
        Arc::new(FakeClock::default()),
    ));
    let _ = late.0.set(service.clone());
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    World {
        host,
        service,
        activity,
        notices,
        _dir: dir,
    }
}

impl World {
    /// The tool `check` with `args`: its outcome, and the plugin's answer read from it.
    async fn check(&self, args: Value) -> (ToolOutcome, Value) {
        let (ws, keeper) = (ws(), keeper());
        let call = self.host.call_tool(&ws, &keeper, "check", &args);
        let outcome = tokio::time::timeout(Duration::from_secs(30), call)
            .await
            .expect("answered in time")
            .unwrap();
        let said: Value = serde_json::from_str(&outcome.content)
            .unwrap_or_else(|e| panic!("{e}: {}", outcome.content));
        (outcome, said)
    }

    /// The `secret.changed` params the plugin received, once there are at least `n`.
    async fn changes(&self, n: usize) -> Vec<Value> {
        let start = Instant::now();
        loop {
            let got = self
                .host
                .call_handler(&ws(), "keeper", "changes", json!({}))
                .await
                .unwrap();
            let changes = got["changes"].as_array().cloned().unwrap_or_default();
            if changes.len() >= n {
                return changes;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "{got}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The secret reads logged in Activity: target and outcome.
    fn reads(&self) -> Vec<(String, ActivityOutcome)> {
        let activities = self.activity.activities();
        let logged = format!("{activities:?}");
        assert!(
            !logged.contains(VALUE),
            "the value is never logged: {logged}"
        );
        activities
            .into_iter()
            .filter(|a| a.interface == ActivityInterface::Secrets)
            .inspect(|a| {
                assert_eq!(a.workspace, ws());
                assert_eq!(a.plugin.to_string(), "keeper");
            })
            .map(|a| (a.target, a.outcome))
            .collect()
    }

    async fn set(&self, id: &str, value: &str) {
        let value = SecretText::new(value);
        self.service.set("keeper", id, &value).await.unwrap();
    }
}

#[tokio::test]
async fn a_native_plugin_reads_its_declared_secret_at_call_time_and_each_read_is_logged() {
    let w = world();
    w.set("githubToken", VALUE).await;

    let (outcome, said) = w.check(json!({ "expect": VALUE })).await;
    assert_eq!(said, json!({ "got": true, "matches": true }), "{said}");
    assert!(!outcome.is_error && !outcome.secret_store_locked);

    // Declared, never set: the runner's "no value" words.
    let (outcome, said) = w.check(json!({ "id": "spare" })).await;
    assert!(outcome.is_error && !outcome.secret_store_locked);
    assert_eq!(said["code"], -32001, "{said}");
    let words = said["message"].as_str().unwrap();
    assert!(words.contains("has no value"), "{words}");

    // Not declared by its grant (another id, a case variant): the runner's "not declared".
    for id in ["other", "githubtoken"] {
        let (outcome, said) = w.check(json!({ "id": id })).await;
        assert!(outcome.is_error, "{id}");
        assert_eq!(said["code"], -32001, "{said}");
        let words = said["message"].as_str().unwrap();
        assert!(
            words.contains("not declared in permissions.secrets"),
            "{words}"
        );
    }

    assert_eq!(
        w.reads(),
        vec![
            ("githubToken".to_owned(), ActivityOutcome::Allowed),
            ("spare".to_owned(), ActivityOutcome::Failed),
            ("other".to_owned(), ActivityOutcome::Refused),
            ("githubtoken".to_owned(), ActivityOutcome::Refused),
        ]
    );
}

#[tokio::test]
async fn a_running_plugin_is_told_when_its_secret_is_set_and_cleared() {
    let w = world();
    // Started by the first ask; nothing received yet.
    assert_eq!(w.changes(0).await, Vec::<Value>::new());

    w.set("githubToken", VALUE).await;
    assert_eq!(
        w.changes(1).await,
        vec![json!({ "id": "githubToken", "set": true })]
    );
    let (_, said) = w.check(json!({ "expect": VALUE })).await;
    assert_eq!(
        said["matches"], true,
        "a read after the notice finds it: {said}"
    );

    w.service.clear("keeper", "githubToken").await.unwrap();
    let changes = w.changes(2).await;
    assert_eq!(changes[1], json!({ "id": "githubToken", "set": false }));
    let (outcome, said) = w.check(json!({})).await;
    assert!(outcome.is_error, "cleared: {said}");
    assert!(!format!("{changes:?}").contains(VALUE), "never the value");
}

#[tokio::test]
async fn a_locked_store_answers_locked_marks_the_call_and_tells_the_person() {
    let w = world();
    let password = SecretText::new("correct horse battery");
    w.service.set_password(None, &password).await.unwrap();
    w.set("githubToken", VALUE).await;
    w.service.lock().await.unwrap();

    let (outcome, said) = w.check(json!({})).await;
    assert!(outcome.is_error, "{said}");
    assert!(
        outcome.secret_store_locked,
        "the host marks the call: {said}"
    );
    assert_eq!(said["code"], -32001, "{said}");
    let words = said["message"].as_str().unwrap();
    assert!(
        words.contains("locked") && !words.contains("no value"),
        "{words}"
    );
    let notices = w.notices.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].secret_store_locked);
    assert_eq!(notices[0].workspace, ws());

    // Unlocked: read again, and the call is not marked.
    w.service.unlock(&password).await.unwrap();
    let (outcome, said) = w.check(json!({ "expect": VALUE })).await;
    assert_eq!(said["matches"], true, "{said}");
    assert!(!outcome.is_error && !outcome.secret_store_locked);
    assert_eq!(
        w.reads(),
        vec![
            ("githubToken".to_owned(), ActivityOutcome::Failed),
            ("githubToken".to_owned(), ActivityOutcome::Allowed),
        ]
    );
}
