//! Changing the installed store: plan and apply (new, update, reinstall, downgrade, pruning),
//! a plan that changed or has problems, failures that leave nothing half installed, Undo and
//! removal from disk.

use super::tests::write_plugin;
use super::*;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::Found;
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_plan::{
    InstallKind, InstallPlan, InstallProblem, InstallRefusal, InstallScope,
};
use std::collections::BTreeSet;
use std::fs;

struct Fixture {
    tmp: tempfile::TempDir,
    store: InstalledStore,
    found: Found,
    local: BTreeSet<String>,
    n: usize,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let store = InstalledStore::new(&tmp.path().join("data"));
        Self {
            tmp,
            store,
            found: Found::default(),
            local: BTreeSet::new(),
            n: 0,
        }
    }

    fn scope(&self) -> InstallScope<'_> {
        InstallScope {
            found: &self.found,
            local: &self.local,
            papote_version: "0.3.0",
            papote_range: None,
        }
    }

    /// A package of `demo` `version` unpacked to a temporary folder, from a file.
    fn package(&mut self, version: &str) -> Candidate {
        self.n += 1;
        let dir = self.tmp.path().join(format!("unpacked-{}", self.n));
        write_plugin(&dir, "demo", version);
        Candidate {
            dir,
            origin: InstallOrigin::File {
                path: format!("C:/Downloads/demo-{version}.zip"),
            },
            package_sha256: None,
        }
    }

    fn plan(&self, c: &Candidate) -> InstallPlan {
        self.store.plan(c, &self.scope()).unwrap()
    }

    /// Plans and applies `version`.
    fn install(&mut self, version: &str) -> Applied {
        let c = self.package(version);
        let plan = self.plan(&c);
        self.store
            .apply(&c, &plan, &self.scope(), Timestamp(10))
            .unwrap()
    }

    fn index(&self) -> InstalledIndex {
        self.store.load().index
    }

    fn versions_on_disk(&self) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(self.store.root().join("demo"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }
}

#[test]
fn a_new_plugin_is_moved_in_read_only_and_recorded() {
    let mut f = Fixture::new();
    let c = f.package("1.0.0");
    let plan = f.plan(&c);
    assert_eq!(plan.kind, InstallKind::New);
    let tree = tree::tree_sha256(&c.dir).unwrap();
    assert_eq!(plan.checksum, tree);
    let applied = f.store.apply(&c, &plan, &f.scope(), Timestamp(10)).unwrap();
    assert_eq!(applied.dir, f.store.version_dir("demo", "1.0.0").unwrap());
    assert!(applied.warnings.is_empty());
    assert!(!c.dir.exists(), "the unpacked folder was moved, not copied");
    let manifest = applied.dir.join("plugin.json");
    assert!(fs::metadata(&manifest).unwrap().permissions().readonly());
    assert_eq!(tree::tree_sha256(&applied.dir).unwrap(), tree);
    let demo = f.index().get("demo").cloned().unwrap();
    assert_eq!(demo.active, "1.0.0");
    assert_eq!(demo.previous, None);
    let v = demo.active_version().unwrap();
    assert_eq!(v.checksum, tree);
    assert_eq!(v.installed_at, Timestamp(10));
    assert_eq!(
        v.origin,
        InstallOrigin::File {
            path: "C:/Downloads/demo-1.0.0.zip".into()
        }
    );
}

#[test]
fn a_package_checksum_is_recorded_when_given() {
    let mut f = Fixture::new();
    let mut c = f.package("1.0.0");
    c.package_sha256 = Some("00ff".into());
    let plan = f.plan(&c);
    assert_eq!(plan.checksum, "00ff");
    f.store.apply(&c, &plan, &f.scope(), Timestamp(1)).unwrap();
    assert_eq!(
        f.index()
            .get("demo")
            .unwrap()
            .active_version()
            .unwrap()
            .checksum,
        "00ff"
    );
}

#[test]
fn updates_keep_one_previous_version_and_prune_the_rest() {
    let mut f = Fixture::new();
    f.install("1.0.0");
    let c = f.package("1.1.0");
    assert_eq!(f.plan(&c).kind, InstallKind::Update);
    assert_eq!(f.plan(&c).replaces.as_deref(), Some("1.0.0"));
    f.install("1.1.0");
    f.install("1.2.0");
    let demo = f.index().get("demo").cloned().unwrap();
    assert_eq!(
        (demo.active.as_str(), demo.previous.as_deref()),
        ("1.2.0", Some("1.1.0"))
    );
    assert_eq!(demo.versions.len(), 2);
    assert_eq!(f.versions_on_disk(), ["1.1.0", "1.2.0"]);
}

#[test]
fn a_reinstall_replaces_the_folder_and_keeps_the_previous_version() {
    let mut f = Fixture::new();
    f.install("1.0.0");
    f.install("1.1.0");
    let c = f.package("1.1.0");
    fs::write(c.dir.join("views/readme.txt"), "fixed").unwrap();
    let plan = f.plan(&c);
    assert_eq!(plan.kind, InstallKind::Reinstall);
    f.store.apply(&c, &plan, &f.scope(), Timestamp(20)).unwrap();
    let trash = f.store.root().join(TRASH);
    assert_eq!(
        trash.read_dir().unwrap().count(),
        0,
        "the old copy is removed"
    );
    let demo = f.index().get("demo").cloned().unwrap();
    assert_eq!(
        (demo.active.as_str(), demo.previous.as_deref()),
        ("1.1.0", Some("1.0.0"))
    );
    assert_eq!(demo.active_version().unwrap().installed_at, Timestamp(20));
    let dir = f.store.version_dir("demo", "1.1.0").unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("views/readme.txt")).unwrap(),
        "fixed"
    );
}

#[test]
fn a_downgrade_keeps_the_newer_version_for_undo() {
    let mut f = Fixture::new();
    f.install("2.0.0");
    let c = f.package("1.5.0");
    assert_eq!(f.plan(&c).kind, InstallKind::Downgrade);
    f.install("1.5.0");
    let demo = f.index().get("demo").cloned().unwrap();
    assert_eq!(
        (demo.active.as_str(), demo.previous.as_deref()),
        ("1.5.0", Some("2.0.0"))
    );
}

#[test]
fn a_plan_that_changed_since_it_was_shown_is_refused() {
    let mut f = Fixture::new();
    let c = f.package("1.0.0");
    let plan = f.plan(&c);
    fs::write(c.dir.join("views/readme.txt"), "changed after").unwrap();
    let err = f
        .store
        .apply(&c, &plan, &f.scope(), Timestamp(1))
        .unwrap_err();
    assert!(
        matches!(err, InstallError::Refused(InstallRefusal::Changed { .. })),
        "{err}"
    );
    assert!(c.dir.exists());
    assert_eq!(f.index(), InstalledIndex::default());
}

#[test]
fn a_plan_with_problems_is_refused() {
    let mut f = Fixture::new();
    let c = f.package("1.0.0");
    let mut scope = f.scope();
    scope.papote_range = Some(">=9.0.0");
    let plan = f.store.plan(&c, &scope).unwrap();
    assert!(matches!(
        plan.problems[0],
        InstallProblem::Incompatible { .. }
    ));
    let err = f.store.apply(&c, &plan, &scope, Timestamp(1)).unwrap_err();
    assert!(matches!(
        err,
        InstallError::Refused(InstallRefusal::Problems { .. })
    ));
    assert!(!f.store.root().join("demo").exists());
}

#[test]
fn a_folder_without_a_manifest_is_not_a_package() {
    let f = Fixture::new();
    let c = Candidate {
        dir: f.tmp.path().to_owned(),
        origin: InstallOrigin::Recovered,
        package_sha256: None,
    };
    assert!(matches!(
        f.store.plan(&c, &f.scope()),
        Err(InstallError::Package(_))
    ));
}

#[test]
fn a_failed_move_installs_nothing() {
    let mut f = Fixture::new();
    let c = f.package("1.0.0");
    let plan = f.plan(&c);
    // `plugins/demo` is a file: the version folder cannot be made under it.
    fs::create_dir_all(f.store.root()).unwrap();
    fs::write(f.store.root().join("demo"), "in the way").unwrap();
    let err = f
        .store
        .apply(&c, &plan, &f.scope(), Timestamp(1))
        .unwrap_err();
    assert!(matches!(err, InstallError::Disk(_)), "{err}");
    assert!(
        c.dir.join("plugin.json").is_file(),
        "the package is where it was"
    );
    assert!(!f.store.root().join(INDEX_FILE).exists());
}

#[test]
fn a_failed_record_puts_the_folders_back() {
    let mut f = Fixture::new();
    f.install("1.0.0");
    let c = f.package("1.0.0");
    fs::write(c.dir.join("views/readme.txt"), "new").unwrap();
    let plan = f.plan(&c);
    // The temporary record cannot be written: a folder is in its place.
    fs::create_dir_all(f.store.root().join(INDEX_TMP)).unwrap();
    let err = f
        .store
        .apply(&c, &plan, &f.scope(), Timestamp(2))
        .unwrap_err();
    assert!(matches!(err, InstallError::Disk(_)), "{err}");
    let dir = f.store.version_dir("demo", "1.0.0").unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("views/readme.txt")).unwrap(),
        "demo 1.0.0",
        "the version installed before is back"
    );
    assert_eq!(
        fs::read_to_string(c.dir.join("views/readme.txt")).unwrap(),
        "new",
        "the package is back where it was"
    );
    fs::remove_dir(f.store.root().join(INDEX_TMP)).unwrap();
    let demo = f.index().get("demo").cloned().unwrap();
    assert_eq!(demo.active_version().unwrap().installed_at, Timestamp(10));
    assert_eq!(f.versions_on_disk(), ["1.0.0"]);
}

#[test]
fn undo_goes_back_and_forth() {
    let mut f = Fixture::new();
    f.install("1.0.0");
    f.install("1.1.0");
    let back = f.store.undo("demo", &f.found).unwrap();
    assert_eq!(back.version, "1.0.0");
    assert_eq!(back.dir, f.store.version_dir("demo", "1.0.0").unwrap());
    let demo = f.index().get("demo").cloned().unwrap();
    assert_eq!(
        (demo.active.as_str(), demo.previous.as_deref()),
        ("1.0.0", Some("1.1.0"))
    );
    assert_eq!(f.store.undo("demo", &f.found).unwrap().version, "1.1.0");
}

#[test]
fn undo_is_refused_without_a_previous_version_or_when_it_breaks_a_dependent() {
    let mut f = Fixture::new();
    assert!(matches!(
        f.store.undo("demo", &f.found),
        Err(InstallError::Refused(InstallRefusal::NotInstalled { .. }))
    ));
    f.install("1.0.0");
    assert!(matches!(
        f.store.undo("demo", &f.found),
        Err(InstallError::Refused(InstallRefusal::NoPrevious { .. }))
    ));
    f.install("2.0.0");
    let review = r#"{ "id": "review", "name": "Review", "version": "1.0.0", "api": 1,
        "requires": { "demo": "^2.0.0" } }"#;
    f.found
        .valid
        .push(papote_core::plugin::manifest::parse(review).unwrap());
    let err = f.store.undo("demo", &f.found).unwrap_err();
    assert!(
        matches!(&err, InstallError::Refused(InstallRefusal::UndoBreaks { version, .. }) if version == "1.0.0"),
        "{err}"
    );
    assert_eq!(f.index().get("demo").unwrap().active, "2.0.0");
}

#[test]
fn removal_is_refused_while_added_and_removes_every_version_otherwise() {
    let mut f = Fixture::new();
    f.install("1.0.0");
    f.install("1.1.0");
    let ws = vec![WorkspaceSlug::parse("main").unwrap()];
    let err = f.store.remove("demo", ws.clone()).unwrap_err();
    assert!(matches!(
        &err,
        InstallError::Refused(InstallRefusal::InUse { workspaces, .. }) if *workspaces == ws
    ));
    assert!(f.store.root().join("demo").is_dir());
    let warnings = f.store.remove("demo", Vec::new()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        !f.store.root().join("demo").exists(),
        "read-only files and all"
    );
    assert!(f.index().get("demo").is_none());
    assert!(matches!(
        f.store.remove("demo", Vec::new()),
        Err(InstallError::Refused(InstallRefusal::NotInstalled { .. }))
    ));
}

#[test]
fn a_dev_copy_of_an_installed_version_can_be_removed() {
    let mut f = Fixture::new();
    let applied = f.install("1.0.0");
    let manifest = crate::catalog::read_entry(&applied.dir).manifest.unwrap();
    let copies = f.tmp.path().join("plugin-dev");
    let copy = crate::devcopy::make(&copies, &applied.dir, &manifest).unwrap();
    let dir = copy.dir().to_owned();
    assert!(
        !fs::metadata(dir.join("plugin.json"))
            .unwrap()
            .permissions()
            .readonly()
    );
    drop(copy);
    assert!(!dir.exists());
}
