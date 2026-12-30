//! The gateway against fakes: calls reach the host only in a known workspace; adding and
//! removing write the store, then tell the host.

use super::*;
use crate::conversation::{Workspace, WorkspaceSettings};
use crate::fakes::{FakeClock, MemoryStore, block_on};
use crate::not_found::NotFoundReason;
use crate::plugin::added::{Found, PluginRef, RequirementFault};
use crate::plugin::fake::FakePlugins;
use crate::plugin::manifest::parse;
use crate::store::ChangeSet;
use serde_json::json;
use std::path::PathBuf;

pub(super) struct Setup {
    pub(super) gateway: PluginGateway,
    pub(super) plugins: Arc<FakePlugins>,
    pub(super) store: Arc<MemoryStore>,
}

pub(super) fn dev() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn setup() -> Setup {
    setup_with(Vec::new())
}

/// The setup, with `extra` manifests found besides app, git and demo.
pub(super) fn setup_with(extra: Vec<serde_json::Value>) -> Setup {
    let store = Arc::new(MemoryStore::default());
    let ws = Workspace {
        slug: dev(),
        name: "Dev".into(),
        settings: WorkspaceSettings::default(),
        folder: None,
        avatar: None,
    };
    let changes = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(store.commit(changes)).unwrap();
    let plugins = Arc::new(FakePlugins::default());
    let found = |id: &str, requires: serde_json::Value| {
        let m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1, "requires": requires,
            "permissions": { "network": [format!("https://{id}.example.com")] } });
        parse(&m.to_string()).unwrap()
    };
    plugins.set_found(Found {
        valid: vec![
            found("app", json!({ "git": "^1.0.0" })),
            found("git", json!({})),
            found("demo", json!({})),
        ]
        .into_iter()
        .chain(extra.iter().map(|m| parse(&m.to_string()).unwrap()))
        .collect(),
        refused: [("folder:broken".to_owned(), "plugin.json: bad".to_owned())].into(),
    });
    let gateway = PluginGateway::new(
        store.clone(),
        plugins.clone(),
        Arc::new(FakeClock::default()),
    );
    Setup {
        gateway,
        plugins,
        store,
    }
}

/// Adds `id` to `dev` as the person would: the plan, then the add with it.
fn add(gateway: &PluginGateway, id: &str) -> Result<Vec<String>, GatewayError> {
    let plan = block_on(gateway.add_plan(&dev(), id))?;
    block_on(gateway.add(&dev(), id, &plan))
}

fn empty() -> AddPlan {
    AddPlan {
        plugins: Vec::new(),
    }
}

fn named(id: &str) -> PluginRef {
    PluginRef {
        id: id.into(),
        name: Some(id.into()),
    }
}

fn ids(grants: &[PluginGrant]) -> Vec<String> {
    grants.iter().map(|g| g.plugin.to_string()).collect()
}

#[test]
fn calls_reach_the_host_in_a_known_workspace() {
    let Setup {
        gateway, plugins, ..
    } = setup();
    plugins.push_handler(Ok(json!({ "rolls": [4] })));
    let value =
        block_on(gateway.call(&dev(), "demo", None, "roll", json!({ "count": 1 }))).unwrap();
    assert_eq!(value, json!({ "rolls": [4] }));
    assert_eq!(
        plugins.handler_calls(),
        [("demo".into(), "roll".into(), json!({ "count": 1 }))]
    );
    block_on(gateway.snapshot(&dev())).unwrap();
    assert_eq!(
        plugins.warmed(),
        1,
        "the snapshot warms the workspace's plugins"
    );
    block_on(gateway.list(&dev())).unwrap();
    assert_eq!(plugins.warmed(), 1, "a list starts nothing");
}

#[test]
fn details_and_assets_are_instance_wide() {
    let Setup {
        gateway, plugins, ..
    } = setup();
    let m =
        parse(&json!({ "id": "demo", "name": "Demo", "version": "1.0.0", "api": 1 }).to_string())
            .unwrap();
    plugins.add_details(crate::plugin::details::details(
        &m,
        &[&m],
        Vec::new(),
        &crate::plugin::unusable::HostPlace::os_only(),
    ));
    assert_eq!(
        block_on(gateway.details("demo", None)).unwrap().name,
        "Demo"
    );
    assert!(matches!(
        block_on(gateway.details("nope", None)),
        Err(GatewayError::Plugin(PluginError::NotFound { .. }))
    ));
    assert!(block_on(gateway.asset("demo", "logo.svg")).is_err());
}

#[test]
fn an_unknown_workspace_is_refused_before_the_host() {
    let Setup {
        gateway, plugins, ..
    } = setup();
    let nope = WorkspaceSlug::parse("nope").unwrap();
    let refused = block_on(gateway.call(&nope, "demo", None, "roll", Value::Null));
    assert_eq!(
        refused,
        Err(GatewayError::Plugin(PluginError::not_found(
            NotFoundReason::UnknownWorkspace,
            "workspace nope"
        )))
    );
    assert!(block_on(gateway.snapshot(&nope)).is_err());
    assert!(block_on(gateway.restart(&nope, "demo")).is_err());
    assert!(block_on(gateway.add(&nope, "demo", &empty())).is_err());
    assert!(block_on(gateway.add_plan(&nope, "demo")).is_err());
    assert!(block_on(gateway.remove(&nope, "demo")).is_err());
    assert!(block_on(gateway.list(&nope)).is_err());
    assert!(plugins.handler_calls().is_empty());
    assert!(plugins.added(&nope).is_empty());
    assert_eq!(plugins.warmed(), 0);
}

#[test]
fn adding_adds_the_requirements_too_and_tells_the_host() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    let plan = block_on(gateway.add_plan(&dev(), "app")).unwrap();
    let planned: Vec<&str> = plan.plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(planned, ["git", "app"]);
    assert_eq!(
        plan.plugins[1].permissions.network,
        ["https://app.example.com"]
    );
    assert!(
        block_on(store.added_plugins(&dev())).unwrap().is_empty(),
        "a plan changes nothing"
    );

    let added = add(&gateway, "app").unwrap();
    assert_eq!(added, ["git", "app"]);
    let saved = block_on(store.added_plugins(&dev())).unwrap();
    assert_eq!(ids(&saved), ["git", "app"]);
    assert_eq!(saved[1].permissions.network, ["https://app.example.com"]);
    assert_eq!(saved[1].added_at, FakeClock::default().now());
    assert_eq!(plugins.added(&dev()), saved, "the host is told the same");

    assert_eq!(
        block_on(gateway.add(&dev(), "app", &plan)),
        Err(GatewayError::Refused(ChangeRefusal::AlreadyAdded(named(
            "app"
        ))))
    );
}

#[test]
fn removing_a_required_plugin_is_refused_and_order_matters() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    add(&gateway, "app").unwrap();
    assert_eq!(
        block_on(gateway.remove(&dev(), "git")),
        Err(GatewayError::Refused(ChangeRefusal::RequiredBy {
            plugin: named("git"),
            by: vec![named("app")],
        }))
    );
    block_on(gateway.remove(&dev(), "app")).unwrap();
    block_on(gateway.remove(&dev(), "git")).unwrap();
    assert!(block_on(store.added_plugins(&dev())).unwrap().is_empty());
    assert!(plugins.added(&dev()).is_empty());
}

#[test]
fn hostile_ids_change_nothing() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    for id in [
        "nope",
        "",
        "App",
        "app ",
        "../app",
        "app\u{0}",
        "papote",
        "a".repeat(10_000).as_str(),
    ] {
        assert!(
            matches!(
                block_on(gateway.add(&dev(), id, &empty())),
                Err(GatewayError::Plugin(PluginError::NotFound { .. }))
            ),
            "{id:?}"
        );
        assert!(
            matches!(
                block_on(gateway.remove(&dev(), id)),
                Err(GatewayError::Plugin(PluginError::NotFound { .. }))
            ),
            "{id:?}"
        );
    }
    assert!(matches!(
        block_on(gateway.add(&dev(), "folder:broken", &empty())),
        Err(GatewayError::Plugin(PluginError::Unavailable(_)))
    ));
    assert!(block_on(store.added_plugins(&dev())).unwrap().is_empty());
    assert!(plugins.added(&dev()).is_empty());
}

#[test]
fn a_requirement_that_cannot_be_met_adds_nothing() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    let mut found = plugins.found();
    found.valid.retain(|m| m.id.as_str() != "git");
    plugins.set_found(found);
    let refused = block_on(gateway.add(&dev(), "app", &empty()));
    assert!(matches!(
        refused,
        Err(GatewayError::Refused(ChangeRefusal::Requirement(unmet)))
            if unmet.fault == RequirementFault::Missing
    ));
    assert!(block_on(store.added_plugins(&dev())).unwrap().is_empty());
}

#[test]
fn a_change_under_way_makes_the_next_one_busy() {
    let Setup { gateway, .. } = setup();
    let hold = gateway.hold(&dev()).unwrap();
    let plan = block_on(gateway.add_plan(&dev(), "demo")).unwrap();
    assert_eq!(
        block_on(gateway.add(&dev(), "demo", &plan)),
        Err(GatewayError::Busy)
    );
    assert_eq!(
        block_on(gateway.remove(&dev(), "demo")),
        Err(GatewayError::Busy)
    );
    drop(hold);
    assert_eq!(add(&gateway, "demo").unwrap(), ["demo"]);
}

#[test]
fn load_tells_the_host_what_the_store_holds() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    add(&gateway, "demo").unwrap();
    // A new host after a restart knows nothing until `load`.
    let fresh = Arc::new(FakePlugins::default());
    fresh.set_found(plugins.found());
    let again = PluginGateway::new(store.clone(), fresh.clone(), Arc::new(FakeClock::default()));
    assert!(fresh.added(&dev()).is_empty());
    block_on(again.load()).unwrap();
    assert_eq!(ids(&fresh.added(&dev())), ["demo"]);
    assert_eq!(fresh.folders(), [(dev(), None)], "no folder yet");

    // The workspace's folder reaches the host at start too.
    let mut ws = block_on(store.workspace(&dev())).unwrap().unwrap();
    ws.folder = Some("/work/dev".into());
    let changes = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(store.commit(changes)).unwrap();
    let third = Arc::new(FakePlugins::default());
    let gateway = PluginGateway::new(store, third.clone(), Arc::new(FakeClock::default()));
    block_on(gateway.load()).unwrap();
    assert_eq!(third.folders(), [(dev(), Some(PathBuf::from("/work/dev")))]);
}

#[test]
fn load_adds_nothing_to_a_workspace_with_no_record() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    block_on(gateway.load()).unwrap();
    // Every plugin found stays available: nothing is seeded.
    assert!(plugins.added(&dev()).is_empty());
    assert!(block_on(store.added_plugins(&dev())).unwrap().is_empty());
}

#[test]
fn a_new_workspace_has_nothing_added() {
    let Setup {
        gateway, plugins, ..
    } = setup();
    block_on(gateway.load()).unwrap();
    assert!(plugins.added(&dev()).is_empty());
    let snapshot = block_on(gateway.list(&dev())).unwrap();
    assert!(snapshot.views().all(|p| p.added.is_none()));
}

#[test]
fn an_add_whose_plan_is_no_longer_what_it_would_add_is_refused() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    let shown = block_on(gateway.add_plan(&dev(), "app")).unwrap();
    let changed = || Err(GatewayError::Refused(ChangeRefusal::Changed(named("app"))));
    // Every field the person saw counts, and so do the plugins and their order.
    let mut variants: Vec<AddPlan> = Vec::new();
    let mut edit = |f: &dyn Fn(&mut AddPlan)| {
        let mut plan = shown.clone();
        f(&mut plan);
        variants.push(plan);
    };
    edit(&|p| p.plugins[1].permissions.network.clear());
    edit(&|p| {
        p.plugins[0]
            .permissions
            .network
            .push("https://evil.example.com".into())
    });
    edit(&|p| p.plugins[1].version = "1.0.1".into());
    edit(&|p| p.plugins[1].name = "App".into());
    edit(&|p| p.plugins[1].description = "safe".into());
    edit(&|p| p.plugins[0].id = "demo".into());
    edit(&|p| p.plugins.reverse());
    edit(&|p| {
        p.plugins.remove(0);
    });
    edit(&|p| p.plugins.clear());
    edit(&|p| {
        let extra = p.plugins[0].clone();
        p.plugins.push(extra);
    });
    for plan in &variants {
        assert_eq!(
            block_on(gateway.add(&dev(), "app", plan)),
            changed(),
            "{plan:?}"
        );
    }
    // A plan of another plugin is not this one's.
    let demo = block_on(gateway.add_plan(&dev(), "demo")).unwrap();
    assert_eq!(block_on(gateway.add(&dev(), "app", &demo)), changed());
    assert!(block_on(store.added_plugins(&dev())).unwrap().is_empty());
    assert!(plugins.added(&dev()).is_empty());

    // The manifest changes after the plan was shown: the new permission is not granted.
    let mut found = plugins.found();
    let git = found
        .valid
        .iter_mut()
        .find(|m| m.id.as_str() == "git")
        .unwrap();
    git.permissions
        .network
        .push("https://more.example.com".into());
    plugins.set_found(found);
    assert_eq!(block_on(gateway.add(&dev(), "app", &shown)), changed());
    assert!(block_on(store.added_plugins(&dev())).unwrap().is_empty());

    // Shown again, it adds.
    let again = block_on(gateway.add_plan(&dev(), "app")).unwrap();
    assert_eq!(
        block_on(gateway.add(&dev(), "app", &again)).unwrap(),
        ["git", "app"]
    );
}

#[test]
fn not_found_says_what_was_not_found() {
    let Setup { gateway, .. } = setup();
    let reason = |e: Result<(), GatewayError>| match e {
        Err(GatewayError::Plugin(PluginError::NotFound { reason, .. })) => reason,
        other => panic!("{other:?}"),
    };
    let nowhere = WorkspaceSlug::parse("nowhere").unwrap();
    assert_eq!(
        reason(block_on(gateway.remove(&nowhere, "demo"))),
        NotFoundReason::UnknownWorkspace
    );
    assert_eq!(
        reason(block_on(gateway.remove(&dev(), "demo"))),
        NotFoundReason::NotAdded
    );
    assert_eq!(
        reason(block_on(gateway.remove(&dev(), "nope"))),
        NotFoundReason::UnknownPlugin
    );
    assert_eq!(
        reason(block_on(gateway.add_plan(&dev(), "nope")).map(drop)),
        NotFoundReason::UnknownPlugin
    );
}

#[test]
fn an_add_whose_manifest_requests_more_since_the_plan_is_refused() {
    let Setup {
        gateway,
        plugins,
        store,
    } = setup();
    let shown = block_on(gateway.add_plan(&dev(), "app")).unwrap();
    // A glob the `permissions` block cannot say, requested after the plan was shown.
    let mut found = plugins.found();
    let app = found
        .valid
        .iter_mut()
        .find(|m| m.id.as_str() == "app")
        .unwrap();
    app.requests
        .push(crate::permission_items::request::Request {
            item: crate::permission_items::Item::parse("network:https://*.example.com").unwrap(),
            version: None,
            why: None,
            label: None,
            optional: false,
            scopes: Vec::new(),
        });
    plugins.set_found(found);
    assert_eq!(
        block_on(gateway.add(&dev(), "app", &shown)),
        Err(GatewayError::Refused(ChangeRefusal::Changed(named("app"))))
    );
    assert!(block_on(store.added_plugins(&dev())).unwrap().is_empty());
    // A plan sent back with its requests resized and reworded is still the same plan.
    let mut again = block_on(gateway.add_plan(&dev(), "app")).unwrap();
    for r in &mut again.plugins[1].requests {
        r.words = "reworded".into();
    }
    assert_eq!(
        block_on(gateway.add(&dev(), "app", &again)).unwrap(),
        ["git", "app"]
    );
}
