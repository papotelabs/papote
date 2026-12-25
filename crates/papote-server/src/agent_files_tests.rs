//! The agent files on a temporary folder: what is listed, what a lesson may read and write by
//! path (the files under `.papote`, Papote's own shipped files where they are, the agent files
//! of a plugin read from a folder of the workspace), and never through a link.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use papote_core::agents::{
    AGENT_WRITER_FILE, AGENT_WRITER_SOURCE, ASSISTANT_FILE, ASSISTANT_SOURCE, HOME_FILE,
    HOME_SOURCE, RULES, RULES_SOURCE, SETTINGS_FILE, SETTINGS_SOURCE, TEACHER_FILE, TEACHER_SOURCE,
    WORKSPACE_CONFIGURATOR_FILE, WORKSPACE_CONFIGURATOR_SOURCE,
};
use papote_core::plugin::added::Found;
use papote_core::plugin::fake::FakePlugins;
use papote_core::plugin::manifest::parse;

#[test]
fn reads_only_the_md_files_and_says_why_one_is_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let agents = dir.path().join(AGENTS_DIR);
    std::fs::create_dir_all(agents.join("sub.md")).unwrap();
    std::fs::write(agents.join("b.md"), "---\nname: b\n---\n").unwrap();
    std::fs::write(agents.join("a.md"), [0xff, 0xfe]).unwrap();
    std::fs::write(agents.join("notes.txt"), "x").unwrap();
    let read = read_dir_in(dir.path(), AGENTS_DIR);
    let paths: Vec<&str> = read.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(paths, vec![".papote/agents/a.md", ".papote/agents/b.md"]);
    assert_eq!(read[0].text, Err("it is not UTF-8 text".into()));
    assert!(read[1].text.is_ok());
    assert!(read_dir_in(&dir.path().join("missing"), AGENTS_DIR).is_empty());
}

#[test]
fn a_file_over_the_cap_is_refused_whether_or_not_it_fits_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.md");
    std::fs::write(&big, vec![b'a'; MAX_AGENT_FILE + 1]).unwrap();
    let err = read_one(&big).unwrap_err();
    assert!(err.starts_with("it is larger than"), "{err}");
    let fits = dir.path().join("fits.md");
    std::fs::write(&fits, vec![b'a'; MAX_AGENT_FILE]).unwrap();
    assert_eq!(read_one(&fits).unwrap().len(), MAX_AGENT_FILE);
    // A folder is not read as a file.
    assert!(read_one(dir.path()).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn a_symbolic_link_is_never_read_as_instructions_or_an_agent() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "API_KEY=x").unwrap();
    std::fs::create_dir_all(dir.path().join(AGENTS_DIR)).unwrap();
    let files = DiskAgentFiles::default();
    for target in [secret.as_path(), Path::new("/dev/zero")] {
        let instructions = dir.path().join(INSTRUCTIONS_FILE);
        let _ = std::fs::remove_file(&instructions);
        std::os::unix::fs::symlink(target, &instructions).unwrap();
        let read = files.read_text(folder, INSTRUCTIONS_FILE).await;
        assert_eq!(read, Err("it is a symbolic link".to_owned()));
    }
    let agent = dir.path().join(AGENTS_DIR).join("linked.md");
    std::os::unix::fs::symlink(&secret, &agent).unwrap();
    // A link is not listed as an agent at all.
    assert!(read_dir_in(dir.path(), AGENTS_DIR).is_empty());
    assert!(read_one(&agent).is_err());
}

#[tokio::test]
async fn lessons_read_and_write_only_their_files() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    let files = DiskAgentFiles::default();
    assert_eq!(files.read_text(folder, INSTRUCTIONS_FILE).await, Ok(None));
    files
        .write_text(folder, INSTRUCTIONS_FILE, "Rule.\n")
        .await
        .unwrap();
    assert_eq!(
        files.read_text(folder, INSTRUCTIONS_FILE).await,
        Ok(Some("Rule.\n".into()))
    );
    files
        .write_text(folder, ".papote/agents/r.md", "x")
        .await
        .unwrap();
    // Customize seeds an override of each of Papote's own agents at its name.
    let seeded = [
        ".papote/agents/overrides/assistant.md",
        ".papote/agents/overrides/papote.agent-writer.md",
    ];
    for path in seeded {
        files.write_text(folder, path, "y").await.unwrap();
        assert_eq!(files.read_text(folder, path).await, Ok(Some("y".into())));
    }
    let overrides = files.override_files(folder).await;
    let paths: Vec<&str> = overrides.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, seeded);
    // The overrides folder is not read as workspace agents.
    let own = files.workspace_files(folder).await;
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].path, ".papote/agents/r.md");
    for bad in [
        ".papote/agents/overrides/sub/x.md",
        ".papote/agents/overrides/../../x.md",
        "AGENTS.md",
        ".papote/agents/../settings.json",
        ".papote/agents/sub/x.md",
        ".papote/agents/x.txt",
        "../instructions.md",
    ] {
        assert!(files.write_text(folder, bad, "x").await.is_err(), "{bad}");
        assert!(files.read_text(folder, bad).await.is_err(), "{bad}");
    }
}

#[tokio::test]
async fn a_lesson_write_never_writes_through_a_file_planted_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(ws.join(AGENTS_DIR)).unwrap();
    let folder = ws.to_str().unwrap();
    let outside = dir.path().join("authorized_keys");
    std::fs::write(&outside, "keep").unwrap();
    let files = DiskAgentFiles::default();
    // The names a write once went through, planted by a cloned repository: a hard link,
    // which needs no privilege on any system, stands for a symbolic link too.
    for (path, planted) in [
        (INSTRUCTIONS_FILE, ".papote/instructions.md.papote-tmp"),
        (".papote/agents/x.md", ".papote/agents/x.md.papote-tmp"),
    ] {
        std::fs::hard_link(&outside, ws.join(planted)).unwrap();
        files.write_text(folder, path, "lesson").await.unwrap();
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep", "{path}");
        assert_eq!(std::fs::read_to_string(ws.join(path)).unwrap(), "lesson");
    }
    #[cfg(unix)]
    {
        let link = ws.join(AGENTS_DIR).join("y.md.papote-tmp");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let lesson = ".papote/agents/y.md";
        files.write_text(folder, lesson, "x").await.unwrap();
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
        // A target that is itself a link is refused, not replaced.
        let target = ws.join(AGENTS_DIR).join("z.md");
        std::os::unix::fs::symlink(&outside, &target).unwrap();
        let refused = files.write_text(folder, ".papote/agents/z.md", "x");
        assert_eq!(refused.await, Err("it is a symbolic link".to_owned()));
    }
}

#[tokio::test]
async fn agent_files_are_refused_through_a_linked_papote_or_agents_folder() {
    use crate::fs_read::tests::link_to;
    let dir = tempfile::tempdir().unwrap();
    let notes = dir.path().join("notes");
    std::fs::create_dir_all(notes.join("agents")).unwrap();
    std::fs::write(notes.join("agents").join("a.md"), "---\nname: a\n---\n").unwrap();
    std::fs::write(notes.join("instructions.md"), "theirs").unwrap();
    let files = DiskAgentFiles::default();

    // `.papote` itself leads elsewhere.
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    link_to(&ws.join(".papote"), &notes).await;
    let folder = ws.to_str().unwrap();
    assert!(files.workspace_files(folder).await.is_empty());
    let read = files.read_text(folder, INSTRUCTIONS_FILE).await;
    assert_eq!(read, Err(".papote is a symbolic link".to_owned()));
    for path in [INSTRUCTIONS_FILE, ".papote/agents/new.md"] {
        assert!(files.write_text(folder, path, "x").await.is_err(), "{path}");
    }
    assert_eq!(
        std::fs::read_to_string(notes.join("instructions.md")).unwrap(),
        "theirs"
    );
    assert!(!notes.join("agents").join("new.md").exists());

    // `.papote` is a folder, `.papote/agents` leads elsewhere.
    let ws = dir.path().join("ws2");
    std::fs::create_dir_all(ws.join(".papote")).unwrap();
    // Built part by part: `mklink` reads a `/` as one of its switches.
    link_to(&ws.join(".papote").join("agents"), &notes.join("agents")).await;
    let folder = ws.to_str().unwrap();
    assert!(files.workspace_files(folder).await.is_empty());
    let wrote = files.write_text(folder, ".papote/agents/new.md", "x").await;
    assert_eq!(wrote, Err(".papote/agents is a symbolic link".to_owned()));
    assert!(!notes.join("agents").join("new.md").exists());

    // The overrides folder leads elsewhere.
    let ws = dir.path().join("ws3");
    std::fs::create_dir_all(ws.join(AGENTS_DIR)).unwrap();
    let overrides = ws.join(".papote").join("agents").join("overrides");
    link_to(&overrides, &notes.join("agents")).await;
    let folder = ws.to_str().unwrap();
    assert!(files.override_files(folder).await.is_empty());
    let seeded = ".papote/agents/overrides/assistant.md";
    assert!(files.write_text(folder, seeded, "x").await.is_err());
    assert!(!notes.join("agents").join("assistant.md").exists());
}

/// Writes `text` at `rel` (`/`-separated) under `root`, with its folders.
fn put(root: &Path, rel: &str, text: &str) {
    let file = rel.split('/').fold(root.to_path_buf(), |at, p| at.join(p));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

fn text_at(root: &Path, rel: &str) -> String {
    let file = rel.split('/').fold(root.to_path_buf(), |at, p| at.join(p));
    std::fs::read_to_string(file).unwrap()
}

/// The core's constants name where the shipped files really are, and the build holds their
/// text: read here, through the port a lesson goes through, from this repository's top.
#[tokio::test]
async fn the_shipped_files_are_where_the_core_says_and_are_what_it_ships() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let folder = top.to_str().unwrap();
    let files = DiskAgentFiles::default();
    for (path, shipped) in [
        (ASSISTANT_SOURCE, ASSISTANT_FILE),
        (HOME_SOURCE, HOME_FILE),
        (AGENT_WRITER_SOURCE, AGENT_WRITER_FILE),
        (SETTINGS_SOURCE, SETTINGS_FILE),
        (TEACHER_SOURCE, TEACHER_FILE),
    ] {
        let read = files.read_text(folder, path).await;
        assert_eq!(read, Ok(Some(shipped.to_owned())), "{path}");
    }
    let rules = files.read_text(folder, RULES_SOURCE).await.unwrap();
    assert_eq!(rules.as_deref().map(str::trim), Some(RULES));
}

#[tokio::test]
async fn papotes_own_files_are_replaced_where_they_are_and_never_created() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    let files = DiskAgentFiles::default();
    // Any other workspace: nothing to read, and a write makes no file nor folder.
    for path in SOURCES {
        assert_eq!(files.read_text(folder, path).await, Ok(None), "{path}");
        let refused = files.write_text(folder, path, "x").await.unwrap_err();
        assert!(refused.contains("never creates one"), "{path}: {refused}");
    }
    assert!(!dir.path().join("crates").exists());

    // Papote's source.
    put(dir.path(), RULES_SOURCE, "Old rules.\n");
    put(dir.path(), ASSISTANT_SOURCE, ASSISTANT_FILE);
    put(dir.path(), HOME_SOURCE, HOME_FILE);
    put(dir.path(), AGENT_WRITER_SOURCE, AGENT_WRITER_FILE);
    put(dir.path(), SETTINGS_SOURCE, SETTINGS_FILE);
    put(
        dir.path(),
        WORKSPACE_CONFIGURATOR_SOURCE,
        WORKSPACE_CONFIGURATOR_FILE,
    );
    put(dir.path(), TEACHER_SOURCE, TEACHER_FILE);
    put(
        dir.path(),
        "crates/papote-core/src/agents/mod.rs",
        "// code",
    );
    put(
        dir.path(),
        "crates/papote-core/src/agents/notes.md",
        "notes",
    );
    let read = files.read_text(folder, TEACHER_SOURCE).await;
    assert_eq!(read, Ok(Some(TEACHER_FILE.to_owned())));
    for path in SOURCES {
        files.write_text(folder, path, "lesson").await.unwrap();
        assert_eq!(text_at(dir.path(), path), "lesson", "{path}");
    }
    // Nothing beside them, by any spelling.
    for bad in [
        "crates/papote-core/src/agents/mod.rs",
        "crates/papote-core/src/agents/notes.md",
        "crates/papote-core/src/agents/../rules.md",
        "crates/papote-core/src/agents/./teacher.md",
        "crates/papote-core/src//rules.md",
        "crates\\papote-core\\src\\rules.md",
        "./crates/papote-core/src/rules.md",
        "/crates/papote-core/src/rules.md",
        "Cargo.toml",
        "README.md",
    ] {
        assert!(files.write_text(folder, bad, "x").await.is_err(), "{bad}");
        assert!(files.read_text(folder, bad).await.is_err(), "{bad}");
    }
    assert_eq!(
        text_at(dir.path(), "crates/papote-core/src/agents/notes.md"),
        "notes"
    );
}

const ENGINEER: &str = "---\nname: engineer\ndescription: Commits.\n---\nCommit with care.\n";

/// A host that found the plugins `ids`, each lending `agents/engineer.md`; none has a source
/// folder until the test gives it one.
fn host_of(ids: &[&str]) -> Arc<FakePlugins> {
    let host = Arc::new(FakePlugins::default());
    let manifest = |id: &&str| {
        let json = format!(
            r#"{{ "id": "{id}", "name": "{id}", "version": "1.0.0", "api": 1, "agents": ["agents/*.md"] }}"#
        );
        parse(&json).unwrap()
    };
    host.set_found(Found {
        valid: ids.iter().map(manifest).collect(),
        refused: Default::default(),
    });
    for id in ids {
        let lent = AgentText {
            path: "agents/engineer.md".into(),
            text: Ok(ENGINEER.into()),
        };
        host.set_agent_files(id, vec![lent]);
    }
    host
}

#[tokio::test]
async fn a_plugins_agent_file_is_replaced_only_at_its_source_inside_the_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    let folder = ws.to_str().unwrap();
    let elsewhere = dir.path().join("elsewhere");
    for root in [&ws, &elsewhere] {
        for id in ["git", "docker", "dice"] {
            put(root, &format!("plugins/{id}/agents/engineer.md"), ENGINEER);
        }
    }
    put(&ws, "plugins/git/plugin.json", "{}");
    put(&ws, "plugins/git/agents/notes.md", ENGINEER);
    put(&ws, ".papote/plugin/agents/engineer.md", ENGINEER);

    // `git` is read from the workspace's `plugins/git`, `dice` from its `.papote/plugin`,
    // `docker` is installed, and `far` is read from a folder outside the workspace.
    let host = host_of(&["git", "docker", "dice", "far"]);
    host.set_source_folder("git", ws.join("plugins").join("git"));
    host.set_source_folder("dice", ws.join(".papote").join("plugin"));
    host.set_source_folder("far", elsewhere.join("plugins").join("git"));
    let files = DiskAgentFiles::new(host);

    for path in [
        "plugins/git/agents/engineer.md",
        ".papote/plugin/agents/engineer.md",
    ] {
        let read = files.read_text(folder, path).await;
        assert_eq!(read, Ok(Some(ENGINEER.to_owned())), "{path}");
        files.write_text(folder, path, "lesson").await.unwrap();
        assert_eq!(text_at(&ws, path), "lesson", "{path}");
    }
    for bad in [
        // Installed: the file there is not the plugin's source.
        "plugins/docker/agents/engineer.md",
        // No plugin is read from there.
        "plugins/dice/agents/engineer.md",
        // The plugin's other files, and a file beside the one it lends.
        "plugins/git/plugin.json",
        "plugins/git/agents/notes.md",
        // Out of the plugin, out of the workspace.
        "plugins/git/agents/../../docker/agents/engineer.md",
        "../elsewhere/plugins/git/agents/engineer.md",
        "plugins/git/agents/engineer.md/",
        "plugins\\git\\agents\\engineer.md",
    ] {
        assert!(files.write_text(folder, bad, "x").await.is_err(), "{bad}");
        assert!(files.read_text(folder, bad).await.is_err(), "{bad}");
    }
    let kept = "plugins/docker/agents/engineer.md";
    assert_eq!(text_at(&ws, kept), ENGINEER);
    assert_eq!(
        text_at(&elsewhere, "plugins/git/agents/engineer.md"),
        ENGINEER
    );

    // Without a host no plugin's file is one a lesson may write.
    let none = DiskAgentFiles::default();
    let path = "plugins/git/agents/engineer.md";
    assert!(none.read_text(folder, path).await.is_err());
    assert!(none.write_text(folder, path, "x").await.is_err());
}

#[tokio::test]
async fn a_plugins_agent_file_gone_from_its_folder_is_not_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    let host = host_of(&["git"]);
    host.set_source_folder("git", dir.path().join("plugins").join("git"));
    let files = DiskAgentFiles::new(host);
    let path = "plugins/git/agents/engineer.md";
    assert_eq!(files.read_text(folder, path).await, Ok(None));
    let refused = files.write_text(folder, path, "x").await.unwrap_err();
    assert!(refused.contains("never creates one"), "{refused}");
    assert!(!dir.path().join("plugins").exists());
}

#[tokio::test]
async fn a_source_file_is_refused_through_a_linked_folder() {
    use crate::fs_read::tests::link_to;
    let dir = tempfile::tempdir().unwrap();
    let theirs = dir.path().join("theirs");
    put(&theirs, "git/agents/engineer.md", "theirs");
    put(&theirs, "papote-core/src/rules.md", "theirs");
    put(&theirs, "papote-core/src/agents/teacher.md", "theirs");

    // `plugins` and `crates` lead elsewhere, as a cloned repository may have them.
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    link_to(&ws.join("plugins"), &theirs).await;
    link_to(&ws.join("crates"), &theirs).await;
    let folder = ws.to_str().unwrap();
    let host = host_of(&["git"]);
    host.set_source_folder("git", ws.join("plugins").join("git"));
    let files = DiskAgentFiles::new(host);
    for (path, link) in [
        ("plugins/git/agents/engineer.md", "plugins"),
        (RULES_SOURCE, "crates"),
        (TEACHER_SOURCE, "crates"),
    ] {
        let refused = format!("{link} is a symbolic link");
        let read = files.read_text(folder, path).await;
        assert_eq!(read, Err(refused.clone()), "{path}");
        let wrote = files.write_text(folder, path, "x").await;
        assert_eq!(wrote, Err(refused), "{path}");
    }

    // A folder further down leads elsewhere.
    let ws = dir.path().join("ws2");
    std::fs::create_dir_all(ws.join("plugins").join("git")).unwrap();
    link_to(
        &ws.join("plugins").join("git").join("agents"),
        &theirs.join("git").join("agents"),
    )
    .await;
    let folder = ws.to_str().unwrap();
    let host = host_of(&["git"]);
    host.set_source_folder("git", ws.join("plugins").join("git"));
    let files = DiskAgentFiles::new(host);
    let path = "plugins/git/agents/engineer.md";
    let refused = Err("plugins/git/agents is a symbolic link".to_owned());
    assert_eq!(files.read_text(folder, path).await, refused);
    assert!(files.write_text(folder, path, "x").await.is_err());

    for kept in [
        "git/agents/engineer.md",
        "papote-core/src/rules.md",
        "papote-core/src/agents/teacher.md",
    ] {
        assert_eq!(text_at(&theirs, kept), "theirs", "{kept}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_source_file_that_is_a_link_is_refused_and_a_planted_name_never_written_through() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    let folder = ws.to_str().unwrap();
    let outside = dir.path().join("authorized_keys");
    std::fs::write(&outside, "keep").unwrap();
    put(&ws, RULES_SOURCE, "Rules.\n");
    put(&ws, "plugins/git/agents/other.md", ENGINEER);
    let host = host_of(&["git"]);
    host.set_source_folder("git", ws.join("plugins").join("git"));
    let files = DiskAgentFiles::new(host);

    // The lent file is itself a link out of the workspace.
    let linked = ws.join("plugins/git/agents/engineer.md");
    std::os::unix::fs::symlink(&outside, &linked).unwrap();
    let path = "plugins/git/agents/engineer.md";
    let read = files.read_text(folder, path).await;
    assert_eq!(read, Err("it is a symbolic link".to_owned()));
    let wrote = files.write_text(folder, path, "x").await;
    assert_eq!(wrote, Err("it is a symbolic link".to_owned()));

    // A name planted beside a source file is not written through.
    let planted = ws.join(format!("{RULES_SOURCE}.papote-tmp"));
    std::os::unix::fs::symlink(&outside, &planted).unwrap();
    files
        .write_text(folder, RULES_SOURCE, "lesson")
        .await
        .unwrap();
    assert_eq!(text_at(&ws, RULES_SOURCE), "lesson");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
}
