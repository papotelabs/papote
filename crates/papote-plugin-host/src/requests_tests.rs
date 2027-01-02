//! A runner's settings, slot requests and secret reads, as [`super::runner`] answers them.

use super::*;
use async_trait::async_trait;
use papote_core::plugin::secrets::{SecretReadError, SecretSource};
use serde_json::json;
use std::sync::atomic::Ordering;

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
        Ok((plugin.as_str() == "github" && id == "token").then(|| "s3cret".to_owned()))
    }
}

#[tokio::test]
async fn a_runner_reads_only_its_declared_secrets_that_have_a_value() -> Result<(), String> {
    let declared: Declared = Arc::new(Mutex::new(vec!["unset".into()]));
    let locked = LockedReads::default();
    let requests = plain_requests(runner(RunnerSources {
        secrets: Secrets(Arc::new(OneSecret)),
        claude: ClaudeSource::default(),
        providers: ProviderSource::default(),
        browser: Default::default(),
        terminal: crate::requests_terminal::TerminalAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("github")?,
        ),
        run: crate::requests_run::RunAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("github")?,
        ),
        conversation: crate::requests_conversation::ConversationAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("github")?,
        ),
        ws: WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
        plugin: PluginId::parse("github")?,
        declared: declared.clone(),
        locked: locked.clone(),
        settings: Arc::new(|| Some(json!({ "maxReadKB": 256 }))),
        slots: Arc::new(|method, params| {
            let method = method.to_owned();
            Box::pin(async move { Ok(json!({ "asked": params, "method": method })) })
        }),
    }));
    // A slot call and a slot list go to the host's answerer, params as sent.
    assert_eq!(
        requests(SLOT_CALL.into(), json!({ "slot": "github.x" })).await,
        Ok(json!({ "asked": { "slot": "github.x" }, "method": "slot.call" }))
    );
    assert_eq!(
        requests(SLOT_LIST.into(), json!({ "slot": "github.x" })).await,
        Ok(json!({ "asked": { "slot": "github.x" }, "method": "slot.list" }))
    );
    assert_eq!(
        requests(SETTINGS_GET.into(), json!({})).await,
        Ok(json!({ "maxReadKB": 256 }))
    );
    let refused = requests(SECRET_READ.into(), json!({ "id": "token" })).await;
    assert!(matches!(&refused, Err((REFUSED, m)) if m.contains("not declared")));
    // Allowed while it runs: the next read is answered.
    declared
        .lock()
        .map_err(|e| e.to_string())?
        .push("token".into());
    let ask = |method: &str, id: &str| requests(method.into(), json!({ "id": id }));
    assert_eq!(
        ask(SECRET_READ, "token").await,
        Ok(json!({ "value": "s3cret" }))
    );
    let undeclared = ask(SECRET_READ, "other").await;
    assert!(matches!(&undeclared, Err((REFUSED, m)) if m.contains("not declared")));
    let unset = ask(SECRET_READ, "unset").await;
    assert!(matches!(&unset, Err((REFUSED, m)) if m.contains("no value")));
    // A locked store says so, not "no value".
    declared
        .lock()
        .map_err(|e| e.to_string())?
        .push("locked".into());
    let answer = ask(SECRET_READ, "locked").await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("locked") && !m.contains("no value"))
    );
    // Counted, so a tool call that fails after it is marked; the other refusals are not.
    assert_eq!(locked.load(Ordering::SeqCst), 1);
    assert!(matches!(ask("files.read", "x").await, Err((NO_METHOD, _))));
    // Who owns Papote's processes is a power plugin's question, never a runner's.
    let owners = requests(PROCESSES_OWNERS.into(), json!({})).await;
    assert!(matches!(owners, Err((NO_METHOD, _))), "{owners:?}");
    let bad = requests(SECRET_READ.into(), json!({})).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))));
    Ok(())
}
