//! `claude.status` as the host answers it: a runner gets the source's answer, `refresh` passed
//! through; bad params are `-32602`, an unavailable source `-32001`, a native plugin `-32601`.

use super::*;
use async_trait::async_trait;
use papote_core::outside::PlanUsage;
use papote_core::plugin::anthropic_status::AnthropicStatus;
use papote_core::plugin::claude_status::{
    ClaudeCli, ClaudeStatus, ClaudeStatusSource, ClaudeStatusUnavailable,
};
use papote_core::provider_list::{ApiKeyFound, ClaudeCheck};
use papote_core::time::Timestamp;
use serde_json::json;
use std::sync::atomic::Ordering;

/// Answers a fixed status, `plan` set only after a refresh, and counts the refreshes.
#[derive(Default)]
struct Fixed {
    refreshes: AtomicU64,
    plan: Option<PlanUsage>,
}

#[async_trait]
impl ClaudeStatusSource for Fixed {
    async fn status(&self, refresh: bool) -> Result<ClaudeStatus, ClaudeStatusUnavailable> {
        if refresh {
            self.refreshes.fetch_add(1, Ordering::SeqCst);
        }
        Ok(ClaudeStatus {
            cli: ClaudeCli::from_check(&ClaudeCheck::not_found(), Some(Timestamp(7))),
            plan: self.plan.clone(),
        })
    }

    async fn anthropic_status(&self) -> Result<AnthropicStatus, ClaudeStatusUnavailable> {
        Ok(AnthropicStatus {
            api_key: ApiKeyFound::Env,
        })
    }
}

#[tokio::test]
async fn a_runner_gets_where_the_anthropic_key_is_never_the_key() -> Result<(), String> {
    let requests = runner_with(ClaudeSource(Arc::new(Fixed::default())))?;
    for params in [json!({}), Value::Null] {
        let answer = requests(ANTHROPIC_STATUS.into(), params).await;
        let answer = answer.map_err(|e| format!("{e:?}"))?;
        assert_eq!(answer, json!({ "apiKey": "env" }));
    }
    let bad = requests(ANTHROPIC_STATUS.into(), json!([1])).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))), "{bad:?}");
    // A host without the server's source refuses it.
    let none = runner_with(ClaudeSource::default())?;
    let answer = none(ANTHROPIC_STATUS.into(), json!({})).await;
    assert!(matches!(answer, Err((REFUSED, m)) if m.contains("Anthropic")));
    Ok(())
}

fn runner_with(claude: ClaudeSource) -> Result<PlainRequests, String> {
    Ok(plain_requests(runner(RunnerSources {
        secrets: Secrets::default(),
        claude,
        providers: Default::default(),
        browser: Default::default(),
        terminal: crate::requests_terminal::TerminalAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("claude")?,
        ),
        run: crate::requests_run::RunAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("claude")?,
        ),
        conversation: crate::requests_conversation::ConversationAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("claude")?,
        ),
        ws: WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
        plugin: PluginId::parse("claude")?,
        declared: Declared::default(),
        locked: LockedReads::default(),
        settings: Arc::new(|| Some(json!({}))),
        slots: Arc::new(|_, _| Box::pin(async { Ok(json!({})) })),
    })))
}

#[tokio::test]
async fn a_runner_gets_the_status_with_a_null_plan_before_any_turn() -> Result<(), String> {
    let source = Arc::new(Fixed::default());
    let requests = runner_with(ClaudeSource(source.clone()))?;
    let answer = requests(CLAUDE_STATUS.into(), json!({})).await;
    let answer = answer.map_err(|e| format!("{e:?}"))?;
    assert_eq!(answer["plan"], Value::Null);
    assert_eq!(answer["cli"]["found"], false);
    assert_eq!(answer["cli"]["detectedAt"], 7);
    assert_eq!(source.refreshes.load(Ordering::SeqCst), 0, "nothing runs");
    // No params at all reads as `{}`.
    assert!(requests(CLAUDE_STATUS.into(), Value::Null).await.is_ok());
    Ok(())
}

#[tokio::test]
async fn refresh_reaches_the_source_and_the_plan_is_answered_as_held() -> Result<(), String> {
    let plan = PlanUsage {
        status: "allowed".into(),
        limit_type: Some("five_hour".into()),
        resets_at: Some(1_763_748_600),
        five_hour: None,
        seven_day: None,
        seven_day_overage: None,
        models: None,
        using_overage: false,
        reported_at: Some(Timestamp(1_763_731_200_000)),
    };
    let source = Arc::new(Fixed {
        plan: Some(plan),
        ..Fixed::default()
    });
    let requests = runner_with(ClaudeSource(source.clone()))?;
    let answer = requests(CLAUDE_STATUS.into(), json!({ "refresh": true })).await;
    let answer = answer.map_err(|e| format!("{e:?}"))?;
    assert_eq!(source.refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(answer["plan"]["reportedAt"], 1_763_731_200_000_i64);
    assert_eq!(answer["plan"]["resetsAt"], 1_763_748_600);
    Ok(())
}

#[tokio::test]
async fn bad_params_and_an_unavailable_source_are_refused() -> Result<(), String> {
    let source = Arc::new(Fixed::default());
    let requests = runner_with(ClaudeSource(source.clone()))?;
    for bad in [json!({ "refresh": "yes" }), json!([1])] {
        let answer = requests(CLAUDE_STATUS.into(), bad.clone()).await;
        assert!(matches!(answer, Err((INVALID_PARAMS, _))), "{bad}");
    }
    assert_eq!(source.refreshes.load(Ordering::SeqCst), 0);
    // A host without the server's source (tests, an embedder): "not available".
    let requests = runner_with(ClaudeSource::default())?;
    let answer = requests(CLAUDE_STATUS.into(), json!({})).await;
    assert!(matches!(answer, Err((REFUSED, m)) if m.contains("Claude Code")));
    Ok(())
}

#[tokio::test]
async fn a_native_plugin_is_not_answered() -> Result<(), String> {
    let ws = WorkspaceSlug::parse("main").map_err(|e| e.to_string())?;
    let requests = plain_requests(native(
        Arc::new(|| Some(json!({}))),
        Arc::new(|_, _| Box::pin(async { Ok(json!({})) })),
        Arc::new(|| Box::pin(async { Ok(json!({})) })),
        NativeSecrets::none(ws.clone(), PluginId::parse("native")?),
        crate::requests_conversation::ConversationAccess::refusing(ws, PluginId::parse("native")?),
    ));
    let answer = requests(CLAUDE_STATUS.into(), json!({})).await;
    assert!(matches!(answer, Err((NO_METHOD, _))));
    let answer = requests(ANTHROPIC_STATUS.into(), json!({})).await;
    assert!(matches!(answer, Err((NO_METHOD, _))));
    // `secret.read` is answered a native plugin too: here it declares none.
    let read = requests(SECRET_READ.into(), json!({ "id": "token" })).await;
    assert!(
        matches!(&read, Err((REFUSED, m)) if m.contains("not declared")),
        "{read:?}"
    );
    Ok(())
}
