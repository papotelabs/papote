//! `browser.*` as the host answers a runner: refused without the grant; the page is the caller's
//! of the message the runner serves (a tool call's conversation, the person for a view marked
//! `actsForPerson`; another view is refused), never one the plugin names; the request reaches
//! the core's browser parsed, its answer comes back as JSON; bad params are `-32602` and never
//! reach the browser, a failure is `-32001`.

use super::*;
use crate::callers::Caller;
use crate::requests::{
    Declared, LockedReads, PlainRequests, RunnerSources, plain_requests, runner,
};
use crate::sandbox::{ClaudeSource, Secrets};
use async_trait::async_trait;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    AgentPage, AgentPages, BrowserAnswer, BrowserSource, OriginDesk, PageAccess, PageOwner,
    Resized, Size,
};
use serde_json::json;
use std::sync::Mutex;

/// Records what it was asked; resizes succeed, everything else fails.
#[derive(Default)]
pub(super) struct Recorder(Mutex<Vec<(PageOwner, PageAccess, BrowserRequest)>>);

impl Recorder {
    pub(super) fn asked(&self) -> Vec<(PageOwner, BrowserRequest)> {
        let asked = self.0.lock().unwrap_or_else(|p| p.into_inner());
        asked
            .iter()
            .map(|(o, _, r)| (o.clone(), r.clone()))
            .collect()
    }

    /// What each page was let reach, in order.
    pub(super) fn accesses(&self) -> Vec<PageAccess> {
        let asked = self.0.lock().unwrap_or_else(|p| p.into_inner());
        asked.iter().map(|(_, a, _)| a.clone()).collect()
    }
}

#[async_trait]
impl BrowserSource for Recorder {
    async fn call(
        &self,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        self.0
            .lock()
            .map_err(|e| BrowserFailure::Failed(e.to_string()))?
            .push((owner, access, request.clone()));
        match request {
            BrowserRequest::Resize(size) => Ok(BrowserAnswer::Resized(Resized { size })),
            // Every conversation's page, as the core lists them: A's, B's and C's.
            BrowserRequest::Pages => Ok(BrowserAnswer::Pages(AgentPages {
                pages: [A, B, C]
                    .iter()
                    .map(|id| AgentPage {
                        conversation: ConversationId::parse(id).expect("an id"),
                        url: format!("http://localhost/{id}"),
                        title: String::new(),
                    })
                    .collect(),
            })),
            _ => Err(BrowserFailure::Failed("the page did not load".into())),
        }
    }
}

pub(super) fn conversation(id: &str) -> Result<ConversationId, String> {
    ConversationId::parse(id).map_err(|e| e.to_string())
}

pub(super) const A: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GA";
const B: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GB";
/// A conversation of another workspace: this runner never serves it.
const C: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GC";

/// A workspace whose stored conversations are `ids`: what its runner's view may name.
pub(super) fn homes(ids: &[&str]) -> crate::requests_browser_home::Home {
    let ids: Vec<String> = ids.iter().map(|s| (*s).to_owned()).collect();
    Arc::new(move |conversation| {
        let mine = ids.contains(&conversation.to_string());
        Box::pin(async move { Ok(mine) })
    })
}

/// A link to `recorder` with a desk of its own.
pub(super) fn link(recorder: &Arc<Recorder>) -> BrowserLink {
    BrowserLink::new(recorder.clone())
}

/// A runner of plugin `browser`, granted or not, whose callers are `callers`, and whose
/// workspace's `allowedHosts` is empty.
fn runner_with(
    link: BrowserLink,
    granted: bool,
    callers: &Callers,
) -> Result<PlainRequests, String> {
    runner_allowing(link, granted, callers, &[])
}

/// As [`runner_with`], the workspace's `allowedHosts` being `allowed`; what the link's desk
/// lent each conversation is allowed too, as the host's own rules read it.
pub(super) fn runner_allowing(
    link: BrowserLink,
    granted: bool,
    callers: &Callers,
    allowed: &[&str],
) -> Result<PlainRequests, String> {
    runner_choosing(link, granted, callers, allowed, None)
}

/// As [`runner_allowing`], the workspace's `browser` setting being `program`.
fn runner_choosing(
    link: BrowserLink,
    granted: bool,
    callers: &Callers,
    allowed: &[&str],
    program: Option<&str>,
) -> Result<PlainRequests, String> {
    runner_full(link, (granted, granted), callers, allowed, program)
}

/// As [`runner_choosing`], with `browser` and `browser.person` granted apart.
pub(super) fn runner_full(
    link: BrowserLink,
    (granted, person_granted): (bool, bool),
    callers: &Callers,
    allowed: &[&str],
    program: Option<&str>,
) -> Result<PlainRequests, String> {
    let program: Option<PathBuf> = program.map(PathBuf::from);
    let desk: Arc<OriginDesk> = link.origins.clone();
    let allowed: Vec<String> = allowed.iter().map(|s| (*s).to_owned()).collect();
    let rules: Rules = Arc::new(move |conversation| {
        let mut rules = OriginRules::new(allowed.iter().map(String::as_str));
        for host in conversation.map(|c| desk.lent(c)).unwrap_or_default() {
            rules.lend(&host);
        }
        rules
    });
    Ok(plain_requests(runner(RunnerSources {
        secrets: Secrets::default(),
        claude: ClaudeSource::default(),
        providers: Default::default(),
        browser: BrowserAccess {
            link,
            granted: Arc::new(move || granted),
            person_granted: Arc::new(move || person_granted),
            callers: callers.clone(),
            rules,
            program: Arc::new(move || program.clone()),
            // The setting's default.
            tell_sites: Arc::new(|| true),
            // A and B are this workspace's conversations; C is another's.
            home: homes(&[A, B]),
            // As `requests_browser::access` sets it: the runner's workspace.
            workspace: WorkspaceSlug::parse("main").ok(),
            ..Default::default()
        },
        terminal: crate::requests_terminal::TerminalAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("browser")?,
        ),
        run: crate::requests_run::RunAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("browser")?,
        ),
        conversation: crate::requests_conversation::ConversationAccess::refusing(
            WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            PluginId::parse("browser")?,
        ),
        ws: WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
        plugin: PluginId::parse("browser")?,
        declared: Declared::default(),
        locked: LockedReads::default(),
        settings: Arc::new(|| Some(json!({}))),
        slots: Arc::new(|_, _| Box::pin(async { Ok(json!({})) })),
    })))
}

/// The params as the runner relays them while serving message `serving`.
pub(super) fn relayed(serving: Option<u64>, params: Value) -> Value {
    json!({ "serving": serving, "params": params })
}

#[tokio::test]
async fn each_request_carries_its_workspaces_browser_setting() -> Result<(), String> {
    let engine = Arc::new(super::workspace_tests::Engine::default());
    let link = BrowserLink::new(engine.clone());
    let callers = Callers::default();
    let chosen = runner_choosing(link.clone(), true, &callers, &[], Some("/opt/chrome"))?;
    let unset = runner_choosing(link, true, &callers, &[], None)?;
    let _call = callers.enter(1, Caller::Tool(conversation(A)?, None));
    chosen("browser.status".into(), relayed(Some(1), json!({})))
        .await
        .ok();
    unset("browser.status".into(), relayed(Some(1), json!({})))
        .await
        .ok();
    let carried: Vec<Option<PathBuf>> = engine.carried().into_iter().map(|(_, p)| p).collect();
    assert_eq!(carried, [Some(PathBuf::from("/opt/chrome")), None]);
    Ok(())
}

#[tokio::test]
async fn the_persons_page_needs_browser_person_in_the_grant() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_full(link(&recorder), (true, false), &callers, &[], None)?;
    let _tool = callers.enter(1, Caller::Tool(conversation(A)?, None));
    let _view = callers.enter(2, Caller::Person);
    // `browser` alone: an agent's page is answered, the person's is not, whatever the
    // manifest marks `actsForPerson`. A resize, which the recorder answers (it fails the rest).
    let resize = json!({ "width": 375, "height": 667, "v": 1 });
    let agent = requests("browser.resize".into(), relayed(Some(1), resize.clone())).await;
    assert!(agent.is_ok(), "{agent:?}");
    let person = requests("browser.resize".into(), relayed(Some(2), resize)).await;
    assert!(
        matches!(&person, Err((REFUSED, m)) if m.contains("browser.person")),
        "{person:?}"
    );
    Ok(())
}

#[tokio::test]
async fn the_agents_pages_are_the_persons_to_list_and_this_workspaces_only() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_with(link(&recorder), true, &callers)?;
    let _tool_a = callers.enter(1, Caller::Tool(conversation(A)?, None));
    let _tool_b = callers.enter(2, Caller::Tool(conversation(B)?, None));
    let _view = callers.enter(3, Caller::Person);

    // An agent may not list the others' pages.
    let refused = requests("browser.pages".into(), relayed(Some(1), json!({}))).await;
    assert!(
        matches!(&refused, Err((REFUSED, m)) if m.contains("person's view only")),
        "{refused:?}"
    );
    // The person's view: the pages of this workspace's conversations as stored, A's and B's,
    // whether their agents called this runner or not; never C's (another workspace's).
    let listed = requests("browser.pages".into(), relayed(Some(3), json!({})))
        .await
        .map_err(|e| e.1)?;
    let ids = |v: &Value| {
        v["pages"].as_array().map(|p| {
            p.iter()
                .map(|x| x["conversation"].clone())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(ids(&listed), Some(vec![json!(A), json!(B)]));
    Ok(())
}

#[tokio::test]
async fn a_plugin_without_the_grant_is_refused() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_with(link(&recorder), false, &callers)?;
    let _call = callers.enter(1, Caller::Tool(conversation(A)?, None));
    let answer = requests("browser.status".into(), relayed(Some(1), json!({}))).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("not granted the browser")),
        "{answer:?}"
    );
    assert!(recorder.asked().is_empty());
    Ok(())
}

#[tokio::test]
async fn the_page_is_the_callers_of_the_message_served() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_with(link(&recorder), true, &callers)?;
    let resize = json!({ "width": 375, "height": 667, "v": 1 });
    let (a, b) = (conversation(A)?, conversation(B)?);
    let _tool_a = callers.enter(1, Caller::Tool(a.clone(), None));
    let _tool_b = callers.enter(2, Caller::Tool(b.clone(), None));
    let _view = callers.enter(3, Caller::Person);

    let resized = requests("browser.resize".into(), relayed(Some(1), resize.clone())).await;
    assert_eq!(
        resized,
        Ok(json!({ "size": { "width": 375, "height": 667 } }))
    );
    for serving in [2, 3] {
        requests(
            "browser.resize".into(),
            relayed(Some(serving), resize.clone()),
        )
        .await
        .map_err(|e| e.1)?;
    }
    let failed = requests(
        "browser.open".into(),
        relayed(Some(1), json!({ "url": "http://localhost:1430/" })),
    )
    .await;
    assert_eq!(failed, Err((REFUSED, "the page did not load".into())));

    let owners: Vec<PageOwner> = recorder.asked().into_iter().map(|(o, _)| o).collect();
    assert_eq!(
        owners,
        [
            PageOwner::Conversation(a.clone()),
            PageOwner::Conversation(b),
            PageOwner::Person,
            PageOwner::Conversation(a),
        ]
    );
    let size = Size {
        width: 375,
        height: 667,
    };
    assert_eq!(recorder.asked()[0].1, BrowserRequest::Resize(size));
    Ok(())
}

#[tokio::test]
async fn no_caller_no_page_and_no_owner_from_the_plugin() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_with(link(&recorder), true, &callers)?;
    let call = callers.enter(1, Caller::Tool(conversation(A)?, None));
    // Serving nothing (a timer's tick), a message not sent for a caller, or one answered.
    for serving in [None, Some(9)] {
        let answer = requests("browser.status".into(), relayed(serving, json!({}))).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.contains("answered only while")),
            "{serving:?}: {answer:?}"
        );
    }
    // The plugin cannot name another's page, nor the person's.
    for owner in [json!("person"), json!({ "conversation": B })] {
        let params = relayed(Some(1), json!({ "owner": owner }));
        let answer = requests("browser.status".into(), params).await;
        assert!(
            matches!(&answer, Err((INVALID_PARAMS, m)) if m.contains("not a plugin's to name")),
            "{answer:?}"
        );
    }
    drop(call);
    let answer = requests("browser.status".into(), relayed(Some(1), json!({}))).await;
    assert!(matches!(&answer, Err((REFUSED, _))), "{answer:?}");
    // Params the runner did not wrap are not a relayed request.
    let answer = requests("browser.status".into(), json!({})).await;
    assert!(matches!(&answer, Err((INVALID_PARAMS, _))), "{answer:?}");
    assert!(recorder.asked().is_empty());
    Ok(())
}

#[tokio::test]
async fn bad_params_are_invalid_and_never_reach_the_browser() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_with(link(&recorder), true, &callers)?;
    let _view = callers.enter(1, Caller::Person);
    for (method, params) in [
        ("browser.open", json!({})),
        ("browser.resize", json!({ "width": 1 })),
        ("browser.status", json!({ "v": 9 })),
        ("browser.click", json!({})),
    ] {
        let answer = requests(method.into(), relayed(Some(1), params)).await;
        assert!(
            matches!(&answer, Err((INVALID_PARAMS, _))),
            "{method}: {answer:?}"
        );
    }
    assert!(recorder.asked().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_host_without_a_browser_refuses() -> Result<(), String> {
    let callers = Callers::default();
    let requests = runner_with(BrowserLink::default(), true, &callers)?;
    let _view = callers.enter(1, Caller::Person);
    let answer = requests("browser.status".into(), relayed(Some(1), json!({}))).await;
    assert!(matches!(&answer, Err((REFUSED, m)) if m.contains("no browser")));
    Ok(())
}

#[tokio::test]
async fn a_view_that_does_not_act_for_the_person_is_refused() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_with(link(&recorder), true, &callers)?;
    let notes = papote_core::plugin::view_ref::ViewRef::parse("shell.tab:notes")?;
    let _other = callers.enter(1, Caller::View(Some(notes)));
    let _unnamed = callers.enter(2, Caller::View(None));
    let other = requests("browser.status".into(), relayed(Some(1), json!({}))).await;
    assert!(
        matches!(&other, Err((REFUSED, m)) if m.contains("shell.tab:notes does not act for the person")),
        "{other:?}"
    );
    let unnamed = requests("browser.status".into(), relayed(Some(2), json!({}))).await;
    assert!(
        matches!(&unnamed, Err((REFUSED, m)) if m.contains("names no view")),
        "{unnamed:?}"
    );
    assert!(recorder.asked().is_empty());
    Ok(())
}
