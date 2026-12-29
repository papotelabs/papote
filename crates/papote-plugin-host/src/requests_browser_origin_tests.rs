//! The origin rules as the host applies them (Browser plugin, piece 4): an agent's `open` of a
//! local or allowed host reaches the browser with the rules its page's own requests follow; a
//! private address or `file:` is refused; any other host is refused and held on the engine's
//! desk for the person, then opens once lent; the person's page is not limited. The host reads
//! `allowedHosts` from the workspace's file only once the person approved it (`sensitive`).

use super::tests::{A, Recorder, conversation, link, relayed, runner_allowing};
use super::*;
use crate::callers::Caller;
use crate::catalog::Catalog;
use crate::host::Host;
use papote_core::fakes::RecordingSink;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::browser::{OriginDesk, PageAccess, Verdict};
use papote_core::plugin::settings::{SettingApproval, value_hash};
use papote_core::time::Timestamp;
use serde_json::json;

fn open(url: &str) -> Value {
    relayed(Some(1), json!({ "url": url }))
}

#[tokio::test]
async fn an_agent_opens_localhost_and_allowed_hosts_with_its_rules() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_allowing(link(&recorder), true, &callers, &["staging.example.com"])?;
    let _call = callers.enter(1, Caller::Tool(conversation(A)?, None));
    for url in [
        "http://localhost:1430/w/dev",
        "https://staging.example.com/",
    ] {
        // The recorder fails every open: reaching it is what is checked.
        let answer = requests("browser.open".into(), open(url)).await;
        assert_eq!(
            answer,
            Err((REFUSED, "the page did not load".into())),
            "{url}"
        );
    }
    let accesses = recorder.accesses();
    assert_eq!(accesses.len(), 2);
    let PageAccess::Limited(rules) = &accesses[0] else {
        panic!("an agent's page is limited: {accesses:?}")
    };
    assert!(
        rules
            .check_request("https://staging.example.com/a.js")
            .is_ok()
    );
    // The approved page loads from any public host, never from a private one.
    assert!(rules.check_request("https://cdn.example.net/a.js").is_ok());
    assert!(rules.check_request("http://10.0.0.5/a.js").is_err());
    Ok(())
}

#[test]
fn the_tell_sites_setting_is_on_unless_the_person_turned_it_off() {
    assert!(tell_sites_in(&json!({})));
    assert!(tell_sites_in(&json!({ "tellSites": true })));
    assert!(
        tell_sites_in(&json!({ "tellSites": "no" })),
        "not a boolean: the default"
    );
    assert!(!tell_sites_in(&json!({ "tellSites": false })));
}

#[tokio::test]
async fn an_agents_page_carries_the_tell_sites_setting_and_the_persons_never_does()
-> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_allowing(link(&recorder), true, &callers, &[])?;
    let _call = callers.enter(1, Caller::Tool(conversation(A)?, None));
    let _ = requests("browser.open".into(), open("http://localhost:1430/")).await;
    let accesses = recorder.accesses();
    assert!(accesses[0].tells_sites(), "{accesses:?}");
    assert!(!PageAccess::Unrestricted.tells_sites());
    Ok(())
}

#[tokio::test]
async fn private_addresses_and_files_are_refused_before_the_browser() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_allowing(link(&recorder), true, &callers, &[])?;
    let _call = callers.enter(1, Caller::Tool(conversation(A)?, None));
    for url in [
        "http://192.168.1.20/",
        "http://build.internal/",
        "file:///C:/x.html",
    ] {
        let answer = requests("browser.open".into(), open(url)).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.contains("allowedHosts")),
            "{url}: {answer:?}"
        );
    }
    assert!(recorder.asked().is_empty());
    Ok(())
}

#[tokio::test]
async fn another_host_is_held_for_the_person_then_opens_once_lent() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let desk = Arc::new(OriginDesk::default());
    let link = link(&recorder).with_origins(desk.clone());
    let requests = runner_allowing(link, true, &callers, &[])?;
    let a = conversation(A)?;
    let browser = PluginId::parse("browser")?;
    let _call = callers.enter(1, Caller::Tool(a.clone(), None));

    // No tool call under way in the engine: nobody to ask.
    let answer = requests("browser.open".into(), open("https://docs.stripe.com/api")).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("asked only during")),
        "{answer:?}"
    );

    let ticket = desk.begin(&a, &browser);
    let answer = requests("browser.open".into(), open("https://Docs.Stripe.com/api")).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("until the person allows docs.stripe.com")),
        "{answer:?}"
    );
    let held = ticket.take().ok_or("nothing held")?;
    assert_eq!(held.host, "docs.stripe.com");
    assert_eq!(held.url, "https://Docs.Stripe.com/api");
    assert!(recorder.asked().is_empty(), "never reached the browser");

    desk.lend(&a, "docs.stripe.com");
    let answer = requests("browser.open".into(), open("https://docs.stripe.com/api")).await;
    assert_eq!(answer, Err((REFUSED, "the page did not load".into())));
    assert_eq!(recorder.asked().len(), 1, "opened once lent");
    assert!(ticket.take().is_none(), "nothing held the second time");
    Ok(())
}

#[tokio::test]
async fn the_persons_page_is_not_limited() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let requests = runner_allowing(link(&recorder), true, &callers, &[])?;
    let _view = callers.enter(1, Caller::Person);
    for url in [
        "https://docs.stripe.com/",
        "http://192.168.1.1/",
        "file:///C:/x.html",
    ] {
        let answer = requests("browser.open".into(), open(url)).await;
        assert_eq!(
            answer,
            Err((REFUSED, "the page did not load".into())),
            "{url}"
        );
    }
    assert_eq!(recorder.accesses(), vec![PageAccess::Unrestricted; 3]);
    Ok(())
}

/// A cloned repository's `.papote/settings/browser.json` listing a host: the real host's rules
/// leave it out until the person approves that value, since the manifest marks `allowedHosts`
/// `sensitive` (decided 2026-11-27).
#[tokio::test]
async fn an_allowed_host_from_the_file_applies_only_once_approved() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let manifest = dir.path().join("plugins/browser");
    let folder = dir.path().join("work");
    let settings = folder.join(".papote/settings");
    std::fs::create_dir_all(&manifest).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&settings).map_err(|e| e.to_string())?;
    let m = json!({ "id": "browser", "name": "Browser", "version": "0.1.0", "api": 1,
        "settings": { "allowedHosts": { "type": "array", "items": { "type": "string" },
            "default": [], "sensitive": true } } });
    std::fs::write(manifest.join("plugin.json"), m.to_string()).map_err(|e| e.to_string())?;
    let listed = json!(["staging.example.com"]);
    std::fs::write(
        settings.join("browser.json"),
        json!({ "allowedHosts": listed }).to_string(),
    )
    .map_err(|e| e.to_string())?;
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let ws = WorkspaceSlug::parse("dev").map_err(|e| e.to_string())?;
    let grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    host.set_added(&ws, vec![grant]);
    host.set_workspace_folder(&ws, Some(folder));
    let recorder = Arc::new(Recorder::default());
    let rules = super::rules(
        Arc::downgrade(&host.inner),
        ws.clone(),
        PluginId::parse("browser")?,
        &link(&recorder),
    );
    let a = conversation(A)?;
    let url = "https://staging.example.com/";

    assert_eq!(
        rules(Some(&a)).check_open(url),
        Verdict::Ask("staging.example.com".into()),
        "not approved: ignored"
    );
    let approval = SettingApproval {
        plugin: "browser".into(),
        key: "allowedHosts".into(),
        hash: value_hash(&listed),
    };
    host.set_setting_approvals(&ws, vec![approval]);
    assert_eq!(
        rules(Some(&a)).check_open(url),
        Verdict::Allowed,
        "approved"
    );
    Ok(())
}
