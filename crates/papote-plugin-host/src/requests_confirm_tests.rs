use super::*;
use papote_core::ids::ConversationId;
use papote_core::plugin::confirm_ask::STOPPED;
use serde_json::json;

const A: &str = "c_01JD3X9A2K0000000000000000";
const TOOL_CALL: u64 = 3;
const VIEW: u64 = 5;

struct Setup {
    access: ConfirmAccess,
    desk: Arc<ConfirmDesk>,
    logged: Arc<Mutex<Vec<Activity>>>,
}

fn conv() -> ConversationId {
    ConversationId::parse(A).unwrap_or_else(|e| panic!("{e}"))
}

fn plugin() -> PluginId {
    PluginId::parse("deployer").unwrap_or_else(|e| panic!("{e}"))
}

fn setup() -> Setup {
    let desk = Arc::new(ConfirmDesk::default());
    let logged: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let (d, l) = (desk.clone(), logged.clone());
    let access = ConfirmAccess {
        desk: Arc::new(move || d.clone()),
        callers: Callers::default(),
        ws: WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}")),
        plugin: plugin(),
        plugin_name: "Deployer".into(),
        log: Arc::new(move |a| l.lock().unwrap_or_else(|p| p.into_inner()).push(a)),
        asking: Arc::default(),
    };
    Setup {
        access,
        desk,
        logged,
    }
}

fn ask_params() -> Value {
    json!({ "action": "Deploy main", "target": "acme/site", "details": "Runs deploy.yml." })
}

/// A native backend's `confirm.ask` serving `serving`.
async fn native(access: &ConfirmAccess, serving: u64, params: Value) -> crate::requests::Reply {
    let mut params = params;
    params["serving"] = json!(serving);
    let requests: Requests =
        Arc::new(|m, _| crate::requests::plain(async move { Err((NO_METHOD, format!("no {m}"))) }));
    let requests = with_confirms(requests, access.clone(), false);
    requests(CONFIRM_ASK.into(), params).await
}

#[tokio::test]
async fn outside_a_conversations_tool_call_nobody_is_asked() {
    let s = setup();
    let _view = s.access.callers.enter(VIEW, Caller::Person);
    for serving in [VIEW, 99] {
        let refused = native(&s.access, serving, ask_params()).await;
        let refused = refused.map_err(crate::requests::Refusal::pair);
        assert!(
            matches!(&refused, Err((REFUSED, m)) if m.starts_with("no conversation is calling")),
            "{refused:?}"
        );
    }
    let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner());
    assert_eq!(logged.len(), 2);
    assert_eq!(logged[0].interface, ActivityInterface::Confirm);
    assert_eq!(logged[0].target, "no conversation");
}

#[tokio::test]
async fn the_answer_comes_from_the_desk_and_the_call_is_held_meanwhile() {
    let s = setup();
    let _call = s
        .access
        .callers
        .enter(TOOL_CALL, Caller::Tool(conv(), None));
    let pump = s.desk.pump(&conv(), &plugin());
    let asking = {
        let mut params = ask_params();
        params["serving"] = json!(TOOL_CALL);
        let requests: Requests = Arc::new(|_, _| crate::requests::plain(async { Ok(Value::Null) }));
        with_confirms(requests, s.access.clone(), false)(CONFIRM_ASK.into(), params)
    };
    let engine = async {
        let taken = pump.next().await;
        assert_eq!(taken.question.conversation, conv());
        assert_eq!(taken.question.plugin_name, "Deployer");
        assert!(s.access.callers.is_held(TOOL_CALL), "the clock is paused");
        // A second ask of the same call is refused while the first waits.
        let again = native(&s.access, TOOL_CALL, ask_params())
            .await
            .map_err(|r| r.code);
        assert_eq!(again, Err(REFUSED));
        taken.answer(ConfirmAskAnswer {
            decision: ConfirmAskDecision::Confirmed,
            choice: None,
            options: None,
            reason: None,
            unattended: false,
        });
    };
    let (answer, ()) = tokio::join!(asking, engine);
    assert_eq!(answer.ok(), Some(json!({ "decision": "confirmed" })));
    assert!(!s.access.callers.is_held(TOOL_CALL), "the clock runs again");
    let reasons: Vec<_> = s
        .logged
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|a| {
            (
                a.target.clone(),
                a.outcome,
                a.reason.clone().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(reasons[0].0, "acme/site");
    assert!(reasons[0].2.starts_with("asked the person: Deploy main"));
    assert!(reasons.iter().any(|r| r.2.contains("already waits")));
    let last = reasons.last().map(|r| (r.1, r.2.as_str()));
    assert_eq!(
        last,
        Some((
            ActivityOutcome::Allowed,
            "confirmed by the person: Deploy main"
        ))
    );
    // Once answered, the call may ask again.
    assert!(
        s.access
            .asking
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
}

#[tokio::test]
async fn a_question_dropped_by_the_engine_is_declined_stopped() {
    let s = setup();
    let _call = s
        .access
        .callers
        .enter(TOOL_CALL, Caller::Tool(conv(), None));
    let pump = s.desk.pump(&conv(), &plugin());
    let asking = {
        let mut params = ask_params();
        params["serving"] = json!(TOOL_CALL);
        let requests: Requests = Arc::new(|_, _| crate::requests::plain(async { Ok(Value::Null) }));
        with_confirms(requests, s.access.clone(), false)(CONFIRM_ASK.into(), params)
    };
    let engine = async { drop(pump.next().await) };
    let (answer, ()) = tokio::join!(asking, engine);
    assert_eq!(
        answer.ok(),
        Some(json!({ "decision": "declined", "reason": STOPPED }))
    );
}

#[tokio::test]
async fn an_unattended_runs_question_is_refused_not_answered() {
    let s = setup();
    let _call = s
        .access
        .callers
        .enter(TOOL_CALL, Caller::Tool(conv(), None));
    let pump = s.desk.pump(&conv(), &plugin());
    let asking = {
        let mut params = ask_params();
        params["serving"] = json!(TOOL_CALL);
        let requests: Requests = Arc::new(|_, _| crate::requests::plain(async { Ok(Value::Null) }));
        with_confirms(requests, s.access.clone(), false)(CONFIRM_ASK.into(), params)
    };
    let engine = async { pump.next().await.answer(ConfirmAskAnswer::unattended()) };
    let (answer, ()) = tokio::join!(asking, engine);
    let refused = answer.map_err(crate::requests::Refusal::pair);
    assert_eq!(
        refused.err(),
        Some((REFUSED, "nobody can answer in an unattended run".to_owned()))
    );
    let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner());
    let last = logged.last().map(|a| (a.outcome, a.reason.clone()));
    assert_eq!(
        last,
        Some((
            ActivityOutcome::Refused,
            Some("nobody can answer in an unattended run".to_owned())
        ))
    );
}

#[tokio::test]
async fn bad_params_and_unknown_methods_are_refused() {
    let s = setup();
    let _call = s
        .access
        .callers
        .enter(TOOL_CALL, Caller::Tool(conv(), None));
    let bad = native(&s.access, TOOL_CALL, json!({ "action": "x" })).await;
    assert_eq!(bad.map_err(|r| r.code), Err(INVALID_PARAMS));
    let bad = native(
        &s.access,
        TOOL_CALL,
        json!({ "action": "x", "details": "d", "why": 1 }),
    )
    .await;
    assert_eq!(bad.map_err(|r| r.code), Err(INVALID_PARAMS));
    // No engine listening: nobody can be asked.
    let none = native(&s.access, TOOL_CALL, ask_params())
        .await
        .map_err(|r| r.code);
    assert_eq!(none, Err(REFUSED));
    let requests: Requests = Arc::new(|_, _| crate::requests::plain(async { Ok(Value::Null) }));
    let other = with_confirms(requests, s.access.clone(), true)("confirm.other".into(), json!({}));
    assert_eq!(other.await.map_err(|r| r.code), Err(NO_METHOD));
}
