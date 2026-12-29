use super::*;
use crate::background::{
    BackgroundEstimate, BackgroundSource, MAX_PER_PART, MAX_PER_PLUGIN, PapotePart,
};
use crate::fakes::{CountingIds, FakeClock, RecordingSink};
use crate::view::apply;
use serde_json::{Value, json};

struct World {
    registry: Arc<BackgroundRegistry>,
    sink: Arc<RecordingSink>,
    clock: Arc<FakeClock>,
}

fn world() -> World {
    let sink = Arc::new(RecordingSink::default());
    let clock = Arc::new(FakeClock::default());
    let registry = BackgroundRegistry::new(
        clock.clone(),
        Arc::new(CountingIds::default()),
        sink.clone(),
    );
    World {
        registry,
        sink,
        clock,
    }
}

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).unwrap()
}

fn plugin(id: &str) -> PluginId {
    PluginId::parse(id).unwrap()
}

fn server(label: &str) -> BackgroundBegin {
    BackgroundBegin::papote(PapotePart::Server, label)
}

/// A begin of `id`'s backend in the workspace `dev`.
fn of_plugin(id: &str, label: &str) -> BackgroundBegin {
    BackgroundBegin::new(BackgroundSource::plugin(plugin(id)), label).in_workspace(Some(ws("dev")))
}

fn process(id: &str, generation: u64) -> BackgroundOwner {
    BackgroundOwner::PluginProcess {
        workspace: ws("dev"),
        plugin: plugin(id),
        generation,
    }
}

fn labels(registry: &BackgroundRegistry) -> Vec<String> {
    let slots = registry.snapshot().slots;
    slots.into_iter().flatten().map(|a| a.label).collect()
}

/// The published patches applied in order to an empty snapshot, as a client holds it.
fn replayed(sink: &RecordingSink) -> Value {
    let mut view = json!({ "slots": [] });
    for (topic, op) in sink.ops() {
        assert_eq!(topic, Topic::Background);
        apply(&mut view, &op).unwrap();
    }
    view
}

#[test]
fn an_activity_begins_changes_and_ends_and_every_change_is_published() {
    let w = world();
    let owner = BackgroundOwner::Client(7);
    let begin = server("Cloning the repository")
        .in_workspace(Some(ws("dev")))
        .with_detail("github.com/papotelabs/papote")
        .with_estimate(BackgroundEstimate::RemainingMs(30_000));
    let id = w.registry.begin(owner.clone(), begin).unwrap();
    assert!(id.as_str().starts_with("bg_"));
    let shown = w.registry.snapshot().slots[0].clone().unwrap();
    assert_eq!(shown.id, id);
    assert_eq!(shown.label, "Cloning the repository");
    assert_eq!(shown.workspace, Some(ws("dev")));
    assert_eq!(shown.source, BackgroundSource::papote(PapotePart::Server));
    assert_eq!(
        shown.expected_end_at.map(|t| t.0),
        Some(shown.started_at.0 + 30_000)
    );
    assert_eq!(shown.progress, None);

    w.clock.advance(10_000);
    let update = BackgroundUpdate::default()
        .with_label("Checking out the files")
        .with_detail(None)
        .with_estimate(Some(BackgroundEstimate::RemainingMs(5_000)))
        .with_progress(Some(0.8));
    w.registry.update(&owner, &id, update).unwrap();
    let shown = w.registry.snapshot().slots[0].clone().unwrap();
    assert_eq!(shown.label, "Checking out the files");
    assert_eq!(shown.detail, None);
    assert_eq!(shown.progress, Some(0.8));
    // The new estimate counts from the update, not from the begin.
    let left = shown.expected_end_at.unwrap().0 - shown.started_at.0;
    assert!((15_000..15_010).contains(&left), "{left}");

    assert!(w.registry.end(&owner, &id));
    assert!(!w.registry.end(&owner, &id), "ended already");
    assert_eq!(w.registry.snapshot().slots, [None]);
    // A client that applied each patch holds the same as a fresh snapshot.
    assert_eq!(replayed(&w.sink), json!({ "slots": [null] }));
    assert_eq!(w.sink.ops().len(), 3);
}

#[test]
fn a_freed_slot_is_taken_again_so_the_snapshot_stays_small() {
    let w = world();
    let owner = BackgroundOwner::Papote;
    let a = w.registry.begin(owner.clone(), server("a")).unwrap();
    let _b = w.registry.begin(owner.clone(), server("b")).unwrap();
    w.registry.end(&owner, &a);
    w.registry.begin(owner.clone(), server("c")).unwrap();
    w.registry.begin(owner, server("d")).unwrap();
    assert_eq!(labels(&w.registry), ["c", "b", "d"]);
    let snapshot = serde_json::to_value(w.registry.snapshot()).unwrap();
    assert_eq!(replayed(&w.sink), snapshot);
}

#[test]
fn a_plugin_process_that_stops_or_crashes_takes_its_activities_with_it() {
    let w = world();
    let old = process("git", 1);
    w.registry
        .begin(old.clone(), of_plugin("git", "Fetching"))
        .unwrap();
    w.registry
        .begin(old.clone(), of_plugin("git", "Pruning"))
        .unwrap();
    // The process started after it, another plugin and Papote itself are left alone.
    w.registry
        .begin(process("git", 2), of_plugin("git", "Fetching again"))
        .unwrap();
    w.registry
        .begin(process("wiki", 1), of_plugin("wiki", "Indexing"))
        .unwrap();
    let _own = w.registry.scope(server("Installing"));
    assert_eq!(w.registry.end_owner(&old), 2);
    assert_eq!(
        labels(&w.registry),
        ["Fetching again", "Indexing", "Installing"]
    );
    assert_eq!(w.registry.end_owner(&old), 0);
    let snapshot = serde_json::to_value(w.registry.snapshot()).unwrap();
    assert_eq!(replayed(&w.sink), snapshot);
}

#[test]
fn a_closed_connection_takes_its_activities_with_it() {
    let w = world();
    let shell = BackgroundBegin::papote(PapotePart::Shell, "Loading");
    w.registry
        .begin(BackgroundOwner::Client(1), shell.clone())
        .unwrap();
    w.registry.begin(BackgroundOwner::Client(2), shell).unwrap();
    assert_eq!(w.registry.end_owner(&BackgroundOwner::Client(1)), 1);
    assert_eq!(w.registry.snapshot().slots.iter().flatten().count(), 1);
}

#[test]
fn a_plugin_cannot_flood_the_tray() {
    let w = world();
    let owner = process("git", 1);
    for n in 0..MAX_PER_PLUGIN {
        let begun = w
            .registry
            .begin(owner.clone(), of_plugin("git", &format!("job {n}")));
        assert!(begun.is_ok(), "{n}");
    }
    let over = w
        .registry
        .begin(owner.clone(), of_plugin("git", "one more"));
    assert_eq!(over, Err(BackgroundError::TooMany(MAX_PER_PLUGIN)));
    // A new process of the same plugin shares the cap: the count is the source's.
    let again = w
        .registry
        .begin(process("git", 2), of_plugin("git", "one more"));
    assert_eq!(again, Err(BackgroundError::TooMany(MAX_PER_PLUGIN)));
    // Another plugin, and the same plugin in another workspace, have their own.
    w.registry
        .begin(process("wiki", 1), of_plugin("wiki", "Indexing"))
        .unwrap();
    let elsewhere = of_plugin("git", "Fetching").in_workspace(Some(ws("other")));
    w.registry.begin(owner.clone(), elsewhere).unwrap();
    // One ends: one more may begin.
    assert_eq!(w.registry.end_owner(&process("wiki", 1)), 1);
    let first = w.registry.snapshot().slots[0].clone().unwrap().id;
    assert!(w.registry.end(&owner, &first));
    w.registry
        .begin(owner, of_plugin("git", "one more"))
        .unwrap();
}

#[test]
fn the_tray_holds_at_most_its_total() {
    let w = world();
    let mut begun = 0;
    // Enough sources to pass the total without any reaching its own cap.
    'fill: for workspace in 0..=MAX_TOTAL / MAX_PER_PART {
        for n in 0..MAX_PER_PART {
            let begin =
                server(&format!("job {n}")).in_workspace(Some(ws(&format!("w{workspace}"))));
            match w.registry.begin(BackgroundOwner::Papote, begin) {
                Ok(_) => begun += 1,
                Err(e) => {
                    assert_eq!(e, BackgroundError::Full);
                    break 'fill;
                }
            }
        }
    }
    assert_eq!(begun, MAX_TOTAL);
    assert_eq!(w.registry.snapshot().slots.len(), MAX_TOTAL);
}

#[test]
fn only_its_owner_changes_or_ends_an_activity() {
    let w = world();
    let id = w
        .registry
        .begin(BackgroundOwner::Client(1), server("Mine"))
        .unwrap();
    let other = BackgroundOwner::Client(2);
    let renamed = BackgroundUpdate::default().with_label("Yours");
    assert_eq!(
        w.registry.update(&other, &id, renamed),
        Err(BackgroundError::NotFound)
    );
    assert!(!w.registry.end(&other, &id));
    assert_eq!(labels(&w.registry), ["Mine"]);
}

#[test]
fn what_a_declarer_writes_is_cleaned_cut_and_clamped() {
    let w = world();
    let owner = process("git", 1);
    let begin = of_plugin("git", &format!("  Fetch\u{202E}ing\n{}", "x".repeat(300)))
        .with_detail("\u{200B} ")
        .with_progress(4.0);
    let id = w.registry.begin(owner.clone(), begin).unwrap();
    let shown = w.registry.snapshot().slots[0].clone().unwrap();
    assert!(shown.label.starts_with("Fetching x"));
    assert_eq!(shown.label.chars().count(), crate::background::MAX_LABEL);
    assert_eq!(shown.detail, None, "nothing left of it");
    assert_eq!(shown.progress, Some(1.0));
    // An update cannot leave it without a label, and changes nothing then.
    let blank = BackgroundUpdate::default()
        .with_label(" \n")
        .with_progress(Some(0.5));
    assert_eq!(
        w.registry.update(&owner, &id, blank),
        Err(BackgroundError::NoLabel)
    );
    assert_eq!(w.registry.snapshot().slots[0].clone().unwrap(), shown);
    let unlabelled = w.registry.begin(owner.clone(), of_plugin("git", "\u{7}"));
    assert_eq!(unlabelled, Err(BackgroundError::NoLabel));
    let nowhere = of_plugin("git", "Fetching").in_workspace(None);
    assert_eq!(
        w.registry.begin(owner, nowhere),
        Err(BackgroundError::NoWorkspace)
    );
}

#[test]
fn an_update_that_changes_nothing_is_not_published() {
    let w = world();
    let owner = BackgroundOwner::Papote;
    let id = w
        .registry
        .begin(owner.clone(), server("Compiling").with_progress(0.5))
        .unwrap();
    let same = BackgroundUpdate::default()
        .with_label("Compiling")
        .with_progress(Some(0.5));
    w.registry.update(&owner, &id, same).unwrap();
    assert_eq!(w.sink.ops().len(), 1);
}

#[test]
fn a_guard_ends_its_activity_when_dropped() {
    let w = world();
    {
        let guard = w.registry.scope(server("Compiling the Git plugin"));
        assert!(guard.id().is_some());
        guard.set_label("Starting the Git plugin");
        guard.set_detail("dev");
        guard.set_progress(0.5);
        let shown = w.registry.snapshot().slots[0].clone().unwrap();
        assert_eq!(shown.label, "Starting the Git plugin");
        assert_eq!(shown.detail.as_deref(), Some("dev"));
        assert_eq!(shown.progress, Some(0.5));
    }
    assert!(labels(&w.registry).is_empty());
    // A panic in the work drops the guard too.
    let registry = w.registry.clone();
    let worked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard = registry.scope(server("Doomed"));
        panic!("the work failed");
    }));
    assert!(worked.is_err());
    assert!(labels(&w.registry).is_empty());
}

#[test]
fn a_refused_begin_gives_an_inert_guard_and_never_fails_the_work() {
    let detached = BackgroundRegistry::detached();
    let guard = detached.scope(server("Compiling"));
    assert_eq!(guard.id(), None);
    guard.set_progress(0.5);
    assert!(detached.snapshot().slots.is_empty());
    assert_eq!(
        detached.begin(BackgroundOwner::Papote, server("x")),
        Err(BackgroundError::Detached)
    );
    // Past the cap: the guards over it are inert, and dropping them ends nothing of the others.
    let w = world();
    let held: Vec<_> = (0..MAX_PER_PART + 3)
        .map(|n| w.registry.scope(server(&format!("job {n}"))))
        .collect();
    assert_eq!(
        held.iter().filter(|g| g.id().is_some()).count(),
        MAX_PER_PART
    );
    drop(held);
    assert!(labels(&w.registry).is_empty());
}

#[test]
fn a_plugin_removed_from_a_workspace_takes_all_it_declared_there() {
    let w = world();
    w.registry
        .begin(process("git", 1), of_plugin("git", "Fetching"))
        .unwrap();
    // One of its views, through the shell's connection.
    w.registry
        .begin(
            BackgroundOwner::Client(3),
            of_plugin("git", "Drawing the graph"),
        )
        .unwrap();
    let elsewhere = of_plugin("git", "Fetching").in_workspace(Some(ws("other")));
    w.registry.begin(process("git", 1), elsewhere).unwrap();
    assert_eq!(w.registry.end_plugin(&ws("dev"), &plugin("git")), 2);
    let left = w.registry.snapshot().slots;
    let left: Vec<_> = left.into_iter().flatten().map(|a| a.workspace).collect();
    assert_eq!(left, [Some(ws("other"))]);
}
