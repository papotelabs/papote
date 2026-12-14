//! What the add-plugin-source tests share: a world over [`FakeFolderSources`] whose workspace
//! has a folder, the two tools' names and the steps that call them and read their cards.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmationData};
use crate::fakes::block_on;
use crate::plugin::folder_sources::{FakeFolderSources, SourceEntry};
use crate::store::{ChangeSet, Store};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(windows)]
pub(super) const ROOT: &str = r"C:\work\site";
#[cfg(not(windows))]
pub(super) const ROOT: &str = "/work/site";

#[cfg(windows)]
pub(super) const OTHER: &str = r"C:\work\other";
#[cfg(not(windows))]
pub(super) const OTHER: &str = "/work/other";

pub(super) const ADD: &str = "papote__add_plugin_source";
pub(super) const RELOAD: &str = "papote__reload_plugin_source";

pub(super) fn at(base: &str, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from(base), |p, part| p.join(part))
}

/// The workspace's own plugin folder, `.papote/plugin`.
pub(super) fn own_plugin() -> PathBuf {
    at(ROOT, &[".papote", "plugin"])
}

pub(super) fn manifest(id: &str, name: &str, version: &str, power: bool) -> String {
    let mut m = json!({ "id": id, "name": name, "description": "A test plugin.",
        "version": version, "api": 1 });
    if power {
        m["power"] = json!(true);
    }
    m.to_string()
}

pub(super) fn valid() -> String {
    manifest("site-tools", "Site tools", "0.1.0", false)
}

/// A world whose workspace has the folder [`ROOT`], with an engine reading `fake`'s disk and
/// sources and offering what its sources read.
pub(super) fn site_world(fake: &Arc<FakeFolderSources>) -> World {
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

pub(super) fn mode(w: &World, approval_mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(approval_mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

/// The agent calls `tool` with `input` as the call `id`, then says "Done.".
pub(super) fn call(w: &World, id: &str, tool: &str, input: Value) {
    w.provider.push_tool_call(id, tool, input);
    w.provider.push_text("Done.");
    w.send("Go.");
}

pub(super) fn confirmations(w: &World) -> usize {
    w.cards()
        .iter()
        .filter(|c| matches!(c.body, CardBody::Confirmation(_)))
        .count()
}

/// The error of an add call refused before any card; nothing was added.
pub(super) fn refused_add(w: &World, fake: &FakeFolderSources, id: &str, input: Value) -> String {
    call(w, id, ADD, input);
    assert_eq!(confirmations(w), 0, "no card for {id}: {:?}", w.cards());
    let (text, is_error) = result_of(w, id);
    assert!(is_error, "{id}: {text}");
    assert!(fake.added().is_empty(), "{id}: nothing added");
    text
}

pub(super) fn card_data(w: &World) -> ConfirmationData {
    let card = w.pending_card();
    let CardBody::Confirmation(data) = card.body else {
        panic!("not a confirmation: {card:?}")
    };
    data
}

pub(super) fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

pub(super) fn local(id: &str, folder: &Path) -> SourceEntry {
    SourceEntry {
        id: id.into(),
        name: id.into(),
        address: Some(folder.display().to_string()),
        local_folder: true,
        enabled: true,
        derived: false,
    }
}
