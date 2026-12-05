use super::*;
use crate::disk::{Places, measure};
use crate::places::Source;

const H: u64 = 3600;

fn measured(root: &std::path::Path, at: u64) -> Measurement {
    measure(&crate::disk::tests::layout(root), at)
}

fn all() -> DiskQuery {
    DiskQuery {
        largest: 10,
        category: None,
    }
}

#[test]
fn before_the_first_measurement_it_says_so() {
    let r = report(&DiskState::default(), &all());
    assert_eq!(r, json!({ "measuredAt": null, "measuring": true }));
}

#[test]
fn reports_parts_workspaces_volume_and_largest() {
    let tmp = tempfile::tempdir().unwrap();
    let mut m = measured(tmp.path(), 100 * H);
    m.volume = Some(crate::disk::Volume {
        mount: "C:\\".into(),
        total: 500,
        free: 60,
    });
    let mut st = DiskState::default();
    st.record(m);
    let r = report(&st, &all());
    assert_eq!(r["measuredAt"], 100 * H);
    assert_eq!(r["nextAt"], 100 * H + EVERY);
    assert_eq!(r["dataFolder"]["from"], "commandLine");
    assert_eq!(r["dataFolder"]["change"], Value::Null, "nothing earlier");
    assert_eq!(r["changeSince"], Value::Null);
    let keys: Vec<&str> = r["categories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "store",
            "plugin-data",
            "plugins",
            "claude-tmp",
            "logs",
            "other",
            "worktrees",
            "mockups"
        ]
    );
    assert_eq!(r["workspaces"][0]["workspace"], "dev");
    assert_eq!(r["workspaces"][0]["worktrees"]["items"], 2);
    assert_eq!(r["inWorkspaces"], 3_000_040);
    assert_eq!(
        r["volume"],
        json!({ "mount": "C:\\", "total": 500, "free": 60 })
    );
    assert_eq!(
        r["largestOver"],
        crate::disk::ITEM_FLOOR,
        "1% of ~5 MB is under the floor"
    );
    let largest = r["largest"].as_array().unwrap();
    assert_eq!(largest.len(), 2, "{largest:?}");
    assert!(largest[0]["path"].as_str().unwrap().ends_with("target"));
    assert_eq!(largest[0]["category"], "worktrees");
    assert_eq!(largest[1]["category"], "plugin-data");
}

#[test]
fn a_category_narrows_parts_and_items() {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = DiskState::default();
    st.record(measured(tmp.path(), 10));
    let q = DiskQuery {
        largest: 5,
        category: Some(Category::PluginData),
    };
    let r = report(&st, &q);
    assert_eq!(r["categories"].as_array().unwrap().len(), 1);
    assert_eq!(r["largest"].as_array().unwrap().len(), 1);
    assert_eq!(r["largest"][0]["category"], "plugin-data");
    let none = DiskQuery { largest: 0, ..q };
    assert!(report(&st, &none)["largest"].as_array().unwrap().is_empty());
}

fn sized(at: u64, store: u64) -> Measurement {
    let mut m = measure(
        &Places {
            data_folder: "missing-folder-of-a-test".into(),
            source: Source::Default,
            log_folder: None,
            workspaces: vec![],
        },
        at,
    );
    m.parts.get_mut(&Category::Store).unwrap().size = store;
    m
}

#[test]
fn the_change_is_over_24_hours_when_known_else_since_the_first() {
    let mut st = DiskState::default();
    st.record(sized(0, 100));
    st.record(sized(H, 150));
    let r = report(&st, &all());
    assert_eq!(r["changeSince"], 0, "Monitor is younger than a day");
    assert_eq!(r["categories"][0]["change"], 50);
    assert_eq!(r["dataFolder"]["change"], 50);
    for i in 2..=30 {
        st.record(sized(i * H, 100 + i * 10));
    }
    let r = report(&st, &all());
    assert_eq!(r["changeSince"], 6 * H, "the newest a day old");
    assert_eq!(r["categories"][0]["change"], 240);
    assert_eq!(st.earlier.len(), 25, "older rows are dropped");
    assert_eq!(st.earlier[0].at, 6 * H);
}

#[test]
fn a_shrinking_category_has_a_negative_change() {
    let mut st = DiskState::default();
    st.record(sized(0, 500));
    st.record(sized(600, 200));
    assert_eq!(report(&st, &all())["categories"][0]["change"], -300);
}

#[test]
fn working_folders_are_kept_once_and_bounded() {
    let mut st = DiskState::default();
    assert!(st.saw("a".into()));
    assert!(st.remeasure);
    st.remeasure = false;
    assert!(!st.saw("a".into()), "known");
    assert!(!st.remeasure);
    for i in 0..MAX_SEEN + 5 {
        st.saw(format!("f{i}").into());
    }
    assert_eq!(st.seen.len(), MAX_SEEN);
    assert_eq!(
        st.seen.last(),
        Some(&PathBuf::from(format!("f{}", MAX_SEEN + 4)))
    );
}
