//! A native plugin's `secret.read`: the runner's rules, and every read logged in Activity by
//! the host, never the value.

use super::*;
use async_trait::async_trait;
use papote_core::plugin::secrets::SecretSource;
use std::sync::Mutex;

const VALUE: &str = "ghp_NATIVE_VALUE";

/// Holds `githubToken` of `keeper`; `locked` reads as a locked store.
struct OneSecret;

#[async_trait]
impl SecretSource for OneSecret {
    async fn read(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, SecretReadError> {
        if id == "locked" {
            return Err(SecretReadError::Locked);
        }
        Ok((plugin.as_str() == "keeper" && id == "githubToken").then(|| VALUE.to_owned()))
    }
}

struct World {
    access: NativeSecrets,
    logged: Arc<Mutex<Vec<Activity>>>,
}

fn world(declared: &[&str]) -> Result<World, String> {
    let logged: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let declared: Vec<String> = declared.iter().map(|s| (*s).to_owned()).collect();
    let sink = logged.clone();
    let access = NativeSecrets {
        secrets: Secrets(Arc::new(OneSecret)),
        ws: WorkspaceSlug::parse("dev").map_err(|e| e.to_string())?,
        plugin: PluginId::parse("keeper")?,
        declared: Arc::new(move || declared.clone()),
        locked: LockedReads::default(),
        log: Arc::new(move |a| sink.lock().unwrap_or_else(|p| p.into_inner()).push(a)),
    };
    Ok(World { access, logged })
}

impl World {
    async fn read(&self, id: &str) -> Answer {
        native_read(self.access.clone(), json!({ "id": id })).await
    }

    fn logged(&self) -> Vec<(String, ActivityOutcome, Option<String>)> {
        let logged = self.logged.lock().unwrap_or_else(|p| p.into_inner());
        assert!(
            logged
                .iter()
                .all(|a| a.interface == ActivityInterface::Secrets)
        );
        assert!(logged.iter().all(|a| a.workspace.as_str() == "dev"));
        assert!(logged.iter().all(|a| a.plugin.to_string() == "keeper"));
        // A native plugin's refusal raises no card: its permissions are not enforced.
        assert!(logged.iter().all(|a| !a.not_granted));
        logged
            .iter()
            .map(|a| (a.target.clone(), a.outcome, a.reason.clone()))
            .collect()
    }
}

#[tokio::test]
async fn a_native_plugin_reads_its_granted_secret_and_the_read_is_logged() -> Result<(), String> {
    let w = world(&["githubToken"])?;
    assert_eq!(w.read("githubToken").await, Ok(json!({ "value": VALUE })));
    assert_eq!(
        w.logged(),
        vec![("githubToken".to_owned(), ActivityOutcome::Allowed, None)]
    );
    let logged = format!("{:?}", w.logged.lock().unwrap_or_else(|p| p.into_inner()));
    assert!(
        !logged.contains(VALUE),
        "the value is never logged: {logged}"
    );
    Ok(())
}

#[tokio::test]
async fn an_undeclared_secret_is_refused_as_a_runners_is() -> Result<(), String> {
    // Declared by no grant (another plugin's id, a case variant): refused before any read.
    let w = world(&["githubToken"])?;
    for id in ["other", "githubtoken"] {
        let answer = w.read(id).await;
        let expected = SecretRefusal::Undeclared(id.to_owned()).to_string();
        assert_eq!(answer, Err((REFUSED, expected)), "{id}");
    }
    let outcomes: Vec<_> = w.logged().into_iter().map(|(t, o, _)| (t, o)).collect();
    assert_eq!(
        outcomes,
        vec![
            ("other".to_owned(), ActivityOutcome::Refused),
            ("githubtoken".to_owned(), ActivityOutcome::Refused),
        ]
    );
    // The grant changes while it runs: the next read follows it.
    let none = world(&[])?;
    let answer = none.read("githubToken").await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("not declared")),
        "{answer:?}"
    );
    Ok(())
}

#[tokio::test]
async fn unset_and_locked_say_so_and_only_locked_is_counted() -> Result<(), String> {
    let w = world(&["unset", "locked"])?;
    let unset = w.read("unset").await;
    assert_eq!(
        unset,
        Err((REFUSED, SecretRefusal::NotSet("unset".into()).to_string()))
    );
    assert_eq!(w.access.locked.load(Ordering::SeqCst), 0);
    let locked = w.read("locked").await;
    assert_eq!(
        locked,
        Err((REFUSED, SecretRefusal::Locked("locked".into()).to_string()))
    );
    // Counted, so the tool call that fails after it is marked `secretStoreLocked`.
    assert_eq!(w.access.locked.load(Ordering::SeqCst), 1);
    let outcomes: Vec<_> = w
        .logged()
        .into_iter()
        .map(|(t, o, r)| (t, o, r.is_some()))
        .collect();
    assert_eq!(
        outcomes,
        vec![
            ("unset".to_owned(), ActivityOutcome::Failed, true),
            ("locked".to_owned(), ActivityOutcome::Failed, true),
        ]
    );
    // No id: refused, nothing read nor logged.
    let bad = native_read(w.access.clone(), json!({})).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))), "{bad:?}");
    assert_eq!(w.logged().len(), 2);
    Ok(())
}
