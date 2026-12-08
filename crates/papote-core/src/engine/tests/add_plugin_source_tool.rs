//! `papote.add_plugin_source` and `papote.reload_plugin_source` over [`FakeFolderSources`]:
//! every refusal comes before any card and saves nothing; adding always shows the gate's card,
//! "Never ask" included, read from the disk; a confirmation checks again then saves the source,
//! which `papote.search_plugins` then finds; a decline saves nothing. Reloading reads the source
//! again, or refuses a source it may not read. Outside a workspace neither tool exists.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::add_plugin_source::{
    NO_FOLDER, POWER_LINE, already_a_source, bad_manifest, missing, no_default_source, no_manifest,
    not_a_folder, not_local, outside, source_off, unknown_source,
};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::fakes::block_on;
use crate::plugin::folder_sources::{FakeFolderSources, SourceEntry};
use crate::store::{ChangeSet, Store};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(windows)]
const ROOT: &str = r"C:\work\site";
#[cfg(not(windows))]
const ROOT: &str = "/work/site";

#[cfg(windows)]
const OTHER: &str = r"C:\work\other";
#[cfg(not(windows))]
const OTHER: &str = "/work/other";

const ADD: &str = "papote__add_plugin_source";
const RELOAD: &str = "papote__reload_plugin_source";

fn at(base: &str, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from(base), |p, part| p.join(part))
}

/// The workspace's own plugin folder, `.papote/plugin`.
fn own_plugin() -> PathBuf {
    at(ROOT, &[".papote", "plugin"])
}

fn manifest(id: &str, name: &str, version: &str, power: bool) -> String {
    let mut m = json!({ "id": id, "name": name, "description": "A test plugin.",
        "version": version, "api": 1 });
    if power {
        m["power"] = json!(true);
    }
    m.to_string()
}

fn valid() -> String {
    manifest("site-tools", "Site tools", "0.1.0", false)
}

/// A world whose workspace has the folder [`ROOT`], with an engine reading `fake`'s disk and
/// sources and offering what its sources read.
fn site_world(fake: &Arc<FakeFolderSources>) -> World {
    let w = world();
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some(ROOT.into());
    let set = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(w.store.commit(set)).unwrap();
    fake.folder(ROOT, None);
    let engine = w
        .restarted()
        .with_folder_sources(fake.clone())
        .with_plugin_offers(fake.clone());
    World { engine, ..w }
}

fn mode(w: &World, approval_mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(approval_mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

/// The agent calls `tool` with `input` as the call `id`, then says "Done.".
fn call(w: &World, id: &str, tool: &str, input: Value) {
    w.provider.push_tool_call(id, tool, input);
    w.provider.push_text("Done.");
    w.send("Go.");
}

fn confirmations(w: &World) -> usize {
    w.cards()
        .iter()
        .filter(|c| matches!(c.body, CardBody::Confirmation(_)))
        .count()
}

/// The error of an add call refused before any card; nothing was added.
fn refused_add(w: &World, fake: &FakeFolderSources, id: &str, input: Value) -> String {
    call(w, id, ADD, input);
    assert_eq!(confirmations(w), 0, "no card for {id}: {:?}", w.cards());
    let (text, is_error) = result_of(w, id);
    assert!(is_error, "{id}: {text}");
    assert!(fake.added().is_empty(), "{id}: nothing added");
    text
}

fn card_data(w: &World) -> ConfirmationData {
    let card = w.pending_card();
    let CardBody::Confirmation(data) = card.body else {
        panic!("not a confirmation: {card:?}")
    };
    data
}

fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

fn local(id: &str, folder: &Path) -> SourceEntry {
    SourceEntry {
        id: id.into(),
        name: id.into(),
        address: Some(folder.display().to_string()),
        local_folder: true,
        enabled: true,
        derived: false,
    }
}

// ---- Refusals before any card ----

#[test]
fn a_folder_outside_the_workspace_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let elsewhere = at(OTHER, &["plugin"]);
    fake.folder(&elsewhere, Some(&valid()));
    let shown = elsewhere.display().to_string();
    let text = refused_add(
        &w,
        &fake,
        "toolu_abs",
        json!({ "path": elsewhere.display().to_string() }),
    );
    assert_eq!(text, outside(&shown, ROOT));

    let text = refused_add(&w, &fake, "toolu_up", json!({ "path": "../other/plugin" }));
    assert_eq!(text, outside(&shown, ROOT));
}

#[test]
fn a_link_inside_the_workspace_to_a_folder_outside_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let elsewhere = at(OTHER, &["plugin"]);
    fake.folder(&elsewhere, Some(&valid()));
    fake.link(at(ROOT, &["linked"]), &elsewhere);
    let text = refused_add(&w, &fake, "toolu_1", json!({ "path": "linked" }));
    assert_eq!(text, outside(&elsewhere.display().to_string(), ROOT));
}

#[test]
fn a_url_is_refused_as_an_address() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let text = refused_add(
        &w,
        &fake,
        "toolu_1",
        json!({ "path": "https://github.com/me/plugin" }),
    );
    assert!(text.starts_with("invalid params: path:"), "{text}");
    assert!(text.contains("is an address, not a folder"), "{text}");
}

#[test]
fn a_network_path_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    for (id, path) in [
        ("toolu_unc", r"\\server\share\plugin"),
        ("toolu_fwd", "//server/share/plugin"),
        ("toolu_verbatim", r"\\?\C:\work\site\plugin"),
    ] {
        let text = refused_add(&w, &fake, id, json!({ "path": path }));
        assert!(text.contains("network (UNC)"), "{path}: {text}");
    }
}

#[test]
fn a_missing_folder_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let text = refused_add(&w, &fake, "toolu_1", json!({ "path": "nope" }));
    let asked = Path::new(ROOT).join("nope");
    assert_eq!(text, missing(&asked.display().to_string()));
}

#[test]
fn the_default_folder_missing_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    let asked = Path::new(ROOT).join(".papote/plugin");
    assert_eq!(text, missing(&asked.display().to_string()));
}

#[test]
fn a_file_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.file(at(ROOT, &["plugin.json"]));
    let text = refused_add(&w, &fake, "toolu_1", json!({ "path": "plugin.json" }));
    let asked = Path::new(ROOT).join("plugin.json");
    assert_eq!(text, not_a_folder(&asked.display().to_string()));
}

#[test]
fn a_folder_without_plugin_json_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), None);
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, no_manifest(&own_plugin().display().to_string()));
}

#[test]
fn an_invalid_plugin_json_is_refused_with_the_manifest_error() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let bad = json!({ "id": "Not An Id", "name": "X", "version": "1", "api": 1 }).to_string();
    let why = crate::plugin::manifest::parse(&bad)
        .unwrap_err()
        .to_string();
    fake.folder(own_plugin(), Some(&bad));
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, bad_manifest(&why));

    fake.folder(own_plugin(), Some("{ not json"));
    let why = crate::plugin::manifest::parse("{ not json")
        .unwrap_err()
        .to_string();
    let text = refused_add(&w, &fake, "toolu_2", json!({}));
    assert_eq!(text, bad_manifest(&why));
}

#[test]
fn a_folder_already_a_saved_source_is_refused_naming_it() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    fake.source(local("mine", &own_plugin()));
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, already_a_source("mine"));
    assert_eq!(fake.listed().len(), 1);
}

#[test]
fn a_folder_already_a_command_line_source_is_refused_naming_it() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    fake.source(SourceEntry {
        derived: true,
        ..local("command-line", &own_plugin())
    });
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, already_a_source("command-line"));
}

#[test]
fn a_source_reading_the_folder_through_a_link_is_a_duplicate() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    let link = at(ROOT, &["shortcut"]);
    fake.link(&link, own_plugin());
    fake.source(local("via-link", &link));
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, already_a_source("via-link"));
}

#[test]
fn a_workspace_without_a_folder_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = world();
    let w = World {
        engine: w.restarted().with_folder_sources(fake.clone()),
        ..w
    };
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, NO_FOLDER);
    call(&w, "toolu_2", RELOAD, json!({}));
    assert_eq!(result_of(&w, "toolu_2"), (NO_FOLDER.into(), true));
}

#[test]
fn a_bad_name_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    let text = refused_add(&w, &fake, "toolu_1", json!({ "name": "Built-in" }));
    assert!(text.starts_with("invalid params: name:"), "{text}");
    assert!(text.contains("reserved"), "{text}");
}

// ---- The card ----

#[test]
fn every_approval_mode_shows_the_card_and_adds_nothing_before_the_answer() {
    for m in [
        ApprovalMode::AskEvery,
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
        ApprovalMode::Never,
    ] {
        let fake = Arc::new(FakeFolderSources::new());
        let w = site_world(&fake);
        fake.folder(own_plugin(), Some(&valid()));
        mode(&w, m.clone());
        call(&w, "toolu_1", ADD, json!({}));
        let data = card_data(&w);
        assert_eq!(data.source, ConfirmSource::Gate, "{m:?}");
        assert_eq!(data.why, ConfirmWhy::GrantsReach, "{m:?}");
        assert_eq!(data.tool.as_deref(), Some("papote.add_plugin_source"));
        assert!(fake.added().is_empty(), "{m:?}: nothing before the answer");
        assert!(fake.listed().is_empty(), "{m:?}");
    }
}

#[test]
fn the_card_names_the_folder_and_the_plugin_from_the_disk() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    let data = card_data(&w);
    assert_eq!(
        data.action,
        "Add the folder .papote/plugin as a plugin source"
    );
    let d = &data.details;
    assert!(d.contains(&own_plugin().display().to_string()), "{d}");
    assert!(d.contains("site-tools"), "{d}");
    assert!(d.contains("Site tools"), "{d}");
    assert!(d.contains("0.1.0"), "{d}");
    assert!(!d.contains(POWER_LINE), "not a power plugin: {d}");
}

#[test]
fn a_power_plugin_card_says_so() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Site tools", "0.1.0", true)),
    );
    call(&w, "toolu_1", ADD, json!({}));
    let d = card_data(&w).details;
    assert!(d.contains(POWER_LINE), "{d}");
}

#[test]
fn a_folder_given_relative_is_named_relative_on_the_card() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(at(ROOT, &["plugins", "deploy"]), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({ "path": "plugins/deploy/" }));
    assert_eq!(
        card_data(&w).action,
        "Add the folder plugins/deploy as a plugin source"
    );
}

// ---- The answer ----

#[test]
fn confirmed_the_source_is_saved_and_search_finds_its_plugin() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    mode(&w, ApprovalMode::Never);
    call(&w, "toolu_1", ADD, json!({}));
    answer(&w, ConfirmChoice::Confirm, None);

    assert_eq!(fake.added(), vec![("Site tools".to_owned(), own_plugin())]);
    let listed = fake.listed();
    assert_eq!(listed.len(), 1);
    let source = &listed[0];
    assert!(source.local_folder && source.enabled && !source.derived);
    assert_eq!(
        source.address.as_deref(),
        Some(own_plugin().display().to_string().as_str())
    );

    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with(&format!("Added the source {} (\"Site tools\")", source.id)),
        "{text}"
    );
    assert!(text.contains("It offers: site-tools 0.1.0."), "{text}");
    assert!(
        text.contains("papote__propose_plugin { \"id\": \"site-tools\" }"),
        "{text}"
    );

    call(&w, "toolu_s", "papote__search_plugins", json!({}));
    let (found, is_error) = result_of(&w, "toolu_s");
    assert!(!is_error, "{found}");
    let found: Value = serde_json::from_str(&found).unwrap();
    let ids: Vec<&str> = found["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"site-tools"), "{found}");
}

#[test]
fn a_name_given_names_the_source() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({ "name": "  My plugins  " }));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(fake.added()[0].0, "My plugins");
    assert_eq!(fake.listed()[0].name, "My plugins");
}

#[test]
fn a_reserved_plugin_name_falls_back_to_the_folder_name() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Papote", "0.1.0", false)),
    );
    call(&w, "toolu_1", ADD, json!({}));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(fake.added()[0].0, "plugin");
}

#[test]
fn a_refused_first_read_is_an_error_naming_why() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    fake.refuse_reads(Some("the id site-tools is taken by another source"));
    answer(&w, ConfirmChoice::Confirm, None);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(text.contains("site-tools was not read"), "{text}");
    assert!(
        text.contains("the id site-tools is taken by another source"),
        "{text}"
    );
    assert!(text.contains("papote__reload_plugin_source"), "{text}");
    assert_eq!(fake.listed().len(), 1, "the source itself was saved");
}

#[test]
fn declined_nothing_is_saved_and_the_reason_is_the_error() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    answer(&w, ConfirmChoice::Decline, Some("Not this one."));
    assert!(fake.added().is_empty());
    assert!(fake.listed().is_empty());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(text.contains("papote.add_plugin_source"), "{text}");
    assert!(text.contains("Not this one."), "{text}");
}

#[test]
fn a_folder_that_became_a_source_while_the_card_waited_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    fake.source(local("added-meanwhile", &own_plugin()));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (already_a_source("added-meanwhile"), true)
    );
    assert!(fake.added().is_empty());
    assert_eq!(fake.listed().len(), 1);
}

#[test]
fn a_plugin_json_broken_while_the_card_waited_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    fake.folder(own_plugin(), Some("{"));
    answer(&w, ConfirmChoice::Confirm, None);
    let why = crate::plugin::manifest::parse("{").unwrap_err().to_string();
    assert_eq!(result_of(&w, "toolu_1"), (bad_manifest(&why), true));
    assert!(fake.added().is_empty());
    assert!(fake.listed().is_empty());
}

// ---- Reload ----

/// The `.papote/plugin` folder at `version`, already the source `mine`.
fn reload_world(fake: &Arc<FakeFolderSources>) -> World {
    let w = site_world(fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Site tools", "0.1.0", false)),
    );
    fake.source(local("mine", &own_plugin()));
    w
}

#[test]
fn reload_reads_the_default_source_again_with_the_new_version() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Site tools", "0.2.0", false)),
    );
    call(&w, "toolu_1", RELOAD, json!({}));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Read the source mine again: site-tools 0.2.0.".into(),
            false
        )
    );
    assert_eq!(fake.reloads(), vec!["mine".to_owned()]);
    assert_eq!(confirmations(&w), 0, "no card");
}

#[test]
fn reload_reads_a_named_source() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    let other = at(ROOT, &["plugins", "deploy"]);
    fake.folder(&other, Some(&manifest("deploy", "Deploy", "3.0.0", false)));
    fake.source(local("deploy-src", &other));
    call(&w, "toolu_1", RELOAD, json!({ "source": " deploy-src " }));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Read the source deploy-src again: deploy 3.0.0.".into(),
            false
        )
    );
}

#[test]
fn reload_without_a_default_source_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", RELOAD, json!({}));
    let shown = Path::new(ROOT).join(".papote/plugin").display().to_string();
    assert_eq!(result_of(&w, "toolu_1"), (no_default_source(&shown), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_an_unknown_source_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    call(&w, "toolu_1", RELOAD, json!({ "source": "nope" }));
    assert_eq!(result_of(&w, "toolu_1"), (unknown_source("nope"), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_a_source_that_is_not_a_local_folder_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.source(SourceEntry {
        id: "github".into(),
        name: "GitHub".into(),
        address: Some("https://github.com/me/plugins".into()),
        local_folder: false,
        enabled: true,
        derived: false,
    });
    call(&w, "toolu_1", RELOAD, json!({ "source": "github" }));
    assert_eq!(result_of(&w, "toolu_1"), (not_local("github"), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_a_source_outside_the_workspace_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    let elsewhere = at(OTHER, &["plugin"]);
    fake.folder(&elsewhere, Some(&valid()));
    fake.source(local("elsewhere", &elsewhere));
    call(&w, "toolu_1", RELOAD, json!({ "source": "elsewhere" }));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (outside(&elsewhere.display().to_string(), ROOT), true)
    );

    // Through a link inside the workspace: still outside once resolved.
    let link = at(ROOT, &["linked"]);
    fake.link(&link, &elsewhere);
    fake.source(local("linked", &link));
    call(&w, "toolu_2", RELOAD, json!({ "source": "linked" }));
    assert_eq!(
        result_of(&w, "toolu_2"),
        (outside(&link.display().to_string(), ROOT), true)
    );

    // A network address is never read.
    fake.source(SourceEntry {
        address: Some(r"\\server\share\plugin".into()),
        ..local("share", &elsewhere)
    });
    call(&w, "toolu_3", RELOAD, json!({ "source": "share" }));
    assert_eq!(
        result_of(&w, "toolu_3"),
        (outside(r"\\server\share\plugin", ROOT), true)
    );
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_a_source_turned_off_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.set_enabled("mine", false);
    call(&w, "toolu_1", RELOAD, json!({}));
    assert_eq!(result_of(&w, "toolu_1"), (source_off("mine"), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_reports_refused_plugins_as_an_error() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.refuse_reads(Some("plugin.json: the id site-tools is taken"));
    call(&w, "toolu_1", RELOAD, json!({}));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert_eq!(
        text,
        "Read the source mine again: no plugin was read. Refused:\n- plugin.json: the id \
         site-tools is taken"
    );
}

#[test]
fn reload_with_bad_params_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    call(&w, "toolu_1", RELOAD, json!({ "id": "mine" }));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(text.starts_with("invalid params"), "{text}");
}

// ---- Outside a workspace ----

#[test]
fn outside_a_workspace_neither_tool_exists() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    let conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let w = World { conv, ..w };
    w.provider.push_text("Hi.");
    w.send("Hello");
    let offered: Vec<String> = w
        .provider
        .requests()
        .pop()
        .unwrap()
        .tools
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert!(!offered.contains(&ADD.to_owned()), "{offered:?}");
    assert!(!offered.contains(&RELOAD.to_owned()), "{offered:?}");

    call(&w, "toolu_1", ADD, json!({}));
    call(&w, "toolu_2", RELOAD, json!({}));
    assert_eq!(
        result_of(&w, "toolu_1"),
        ("unknown tool: papote.add_plugin_source".into(), true)
    );
    assert_eq!(
        result_of(&w, "toolu_2"),
        ("unknown tool: papote.reload_plugin_source".into(), true)
    );
    assert_eq!(confirmations(&w), 0);
    assert!(fake.added().is_empty() && fake.reloads().is_empty());
}

#[test]
fn in_a_workspace_both_tools_are_offered() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    w.provider.push_text("Hi.");
    w.send("Hello");
    let offered: Vec<String> = w
        .provider
        .requests()
        .pop()
        .unwrap()
        .tools
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert!(offered.contains(&ADD.to_owned()), "{offered:?}");
    assert!(offered.contains(&RELOAD.to_owned()), "{offered:?}");
}
