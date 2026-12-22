//! Lessons on source files: a plugin's agent file where the plugin is read from a folder of
//! the workspace, and Papote's own shipped files where the workspace is Papote's source.
//! Anywhere else both stay never a target, and the teacher is told which case it is in.

use super::World;
use super::confirm_notify::result_of;
use super::learn::{Disk, learn, lesson, setup};
use super::learn_hostile::{answer, apply, outcomes, proposed};
use crate::agents::{
    AGENT_WRITER_FILE, AGENT_WRITER_SOURCE, ASSISTANT_FILE, ASSISTANT_SOURCE, HOME_FILE,
    HOME_SOURCE, RULES, RULES_SOURCE, SOURCES, TEACHER_FILE, TEACHER_SOURCE,
};
use crate::card::CardBody;
use crate::fakes::block_on;
use crate::learn::lesson::LessonResult;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

/// The agent file of the plugin `git`, from the workspace's folder.
const ENGINEER: &str = "plugins/git/agents/engineer.md";

/// What the plugin `git` lends in [`super::agents::with_agents`].
const ENGINEER_FILE: &str =
    "---\nname: engineer\ndescription: Commits.\ntools: [git.*]\n---\nCommit with care.";

const TEACHER_OVERRIDE: &str = ".papote/agents/overrides/papote.teacher.md";

/// The workspace's folder in [`setup`], and a folder inside it.
fn in_workspace(parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from("C:\\dev"), |at, part| at.join(part))
}

/// [`setup`], with the plugin `git` read from `plugins/git` of the workspace's folder, which
/// holds its agent file.
fn developed_here() -> (World, Arc<Disk>) {
    let (w, disk) = setup();
    w.plugins
        .set_source_folder("git", in_workspace(&["plugins", "git"]));
    put(&disk, ENGINEER, ENGINEER_FILE);
    (w, disk)
}

/// [`setup`], in a folder that holds Papote's shipped files at their repository paths.
pub(super) fn papotes_source() -> (World, Arc<Disk>) {
    let (w, disk) = setup();
    put(&disk, RULES_SOURCE, &format!("{RULES}\n"));
    put(&disk, ASSISTANT_SOURCE, ASSISTANT_FILE);
    put(&disk, HOME_SOURCE, HOME_FILE);
    put(&disk, AGENT_WRITER_SOURCE, AGENT_WRITER_FILE);
    put(
        &disk,
        crate::agents::SETTINGS_SOURCE,
        crate::agents::SETTINGS_FILE,
    );
    put(
        &disk,
        crate::agents::WORKSPACE_CONFIGURATOR_SOURCE,
        crate::agents::WORKSPACE_CONFIGURATOR_FILE,
    );
    put(&disk, TEACHER_SOURCE, TEACHER_FILE);
    (w, disk)
}

pub(super) fn put(disk: &Disk, path: &str, text: &str) {
    disk.0.lock().unwrap().insert(path.into(), text.into());
}

pub(super) fn file(disk: &Disk, path: &str) -> Option<String> {
    disk.0.lock().unwrap().get(path).cloned()
}

/// What `papote.read_instructions` answers the teacher: first whole, then for each of `agents`.
pub(super) fn read(w: &mut World, agents: &[&str]) -> Vec<String> {
    w.provider
        .push_tool_call("toolu_r0", "papote__read_instructions", json!({}));
    for (i, agent) in agents.iter().enumerate() {
        w.provider.push_tool_call(
            &format!("toolu_r{}", i + 1),
            "papote__read_instructions",
            json!({ "agent": agent }),
        );
    }
    w.provider.push_text("Read.");
    learn(w);
    (0..=agents.len())
        .map(|i| {
            let (text, is_error) = result_of(w, &format!("toolu_r{i}"));
            assert!(!is_error, "{text}");
            text
        })
        .collect()
}

/// Has the teacher propose one lesson per `(target, old, new)`, each in its own call, and
/// returns each refusal; none may show a card.
pub(super) fn refusals(w: &mut World, lessons: &[(&str, &str, &str)]) -> Vec<String> {
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    for (i, (target, old, new)) in lessons.iter().enumerate() {
        w.provider.push_tool_call(
            &format!("toolu_{}", i + 1),
            "papote__propose_lesson",
            json!({ "lessons": [lesson(&source, &message, target, old, new)] }),
        );
    }
    w.provider.push_text("Nothing.");
    learn(w);
    let shown = w.cards();
    assert!(
        shown
            .iter()
            .all(|c| !matches!(c.body, CardBody::Lessons(_))),
        "no card"
    );
    (1..=lessons.len())
        .map(|i| {
            let (text, is_error) = result_of(w, &format!("toolu_{i}"));
            assert!(is_error, "{text}");
            text
        })
        .collect()
}

#[test]
fn the_teacher_is_told_a_plugin_developed_in_the_workspace_is_a_target() {
    let (mut w, _) = developed_here();
    let texts = read(&mut w, &["git.engineer"]);
    let line = format!(
        "- git.engineer: lent by the plugin git, read from this workspace's folder: a lesson \
         may edit the body of {ENGINEER}. Commits."
    );
    assert!(texts[0].contains(&line), "{}", texts[0]);
    assert!(texts[1].starts_with(ENGINEER), "{}", texts[1]);
    assert!(
        texts[1].contains("a lesson may edit its body"),
        "{}",
        texts[1]
    );
    assert!(texts[1].ends_with(ENGINEER_FILE), "{}", texts[1]);
}

#[test]
fn a_lesson_edits_the_agent_file_of_a_plugin_developed_in_the_workspace() {
    let (mut w, disk) = developed_here();
    let card = proposed(&mut w, |s, m| {
        vec![lesson(
            s,
            m,
            ENGINEER,
            "Commit with care.",
            "Commit with care, one change each.",
        )]
    });
    assert_eq!(file(&disk, ENGINEER).as_deref(), Some(ENGINEER_FILE));
    answer(&w, &card, vec![apply(None)]).unwrap();
    assert_eq!(outcomes(&w, &card).1, [(LessonResult::Applied, None)]);
    assert_eq!(
        file(&disk, ENGINEER).unwrap(),
        ENGINEER_FILE.replace("Commit with care.", "Commit with care, one change each.")
    );
    // The lesson went to the plugin's file, not to an override of it.
    assert_eq!(
        file(&disk, ".papote/agents/overrides/git.engineer.md"),
        None
    );
}

#[test]
fn a_lesson_never_touches_a_plugin_agent_files_front_matter_or_its_other_files() {
    let (mut w, disk) = developed_here();
    put(&disk, "plugins/git/plugin.json", "{}");
    put(&disk, "plugins/git/agents/notes.md", ENGINEER_FILE);
    let refused = refusals(
        &mut w,
        &[
            (ENGINEER, "tools: [git.*]", "tools: ['*.*']"),
            (ENGINEER, "name: engineer", "name: boss"),
            ("plugins/git/plugin.json", "", "x"),
            // A file beside it that the plugin does not lend.
            ("plugins/git/agents/notes.md", "", "x"),
            ("plugins/git/agents/../../../outside.md", "", "x"),
            (".papote/agents/overrides/git.engineer.md", "", "x"),
        ],
    );
    assert!(refused[0].contains("front matter"), "{}", refused[0]);
    assert!(refused[1].contains("front matter"), "{}", refused[1]);
    for text in &refused[2..5] {
        assert!(text.contains("may only edit"), "{text}");
    }
    assert!(refused[5].contains("not one of"), "{}", refused[5]);
    assert_eq!(file(&disk, ENGINEER).as_deref(), Some(ENGINEER_FILE));
    assert_eq!(
        file(&disk, "plugins/git/plugin.json").as_deref(),
        Some("{}")
    );
}

#[test]
fn an_installed_plugin_or_one_read_from_outside_the_workspace_is_never_a_target() {
    // Installed; read from a folder elsewhere; read from a folder that holds the workspace's.
    let folders = [
        None,
        Some(PathBuf::from("C:\\elsewhere").join("git")),
        Some(PathBuf::from("C:\\")),
    ];
    for dir in folders {
        let (mut w, disk) = setup();
        // A file at that path does not make it the plugin's.
        put(&disk, ENGINEER, ENGINEER_FILE);
        if let Some(dir) = &dir {
            w.plugins.set_source_folder("git", dir.clone());
        }
        let refused = refusals(&mut w, &[(ENGINEER, "Commit with care.", "Commit.")]);
        assert!(refused[0].contains("may only edit"), "{dir:?}: {refused:?}");
        assert!(
            refused[0].contains("under a heading naming it"),
            "{dir:?}: {refused:?}"
        );
        assert_eq!(file(&disk, ENGINEER).as_deref(), Some(ENGINEER_FILE));
    }
    let (mut w, _) = setup();
    let texts = read(&mut w, &["git.engineer"]);
    assert!(
        texts[0].contains(
            "- git.engineer: lent by the plugin git (agents/engineer.md): never a target here"
        ),
        "{}",
        texts[0]
    );
    assert!(texts[1].contains("never a target here"), "{}", texts[1]);
    assert!(texts[1].contains("Commit with care."), "{}", texts[1]);
}

#[test]
fn a_plugin_file_the_folder_does_not_hold_is_not_a_target() {
    // Read from the workspace by its path, but the file port does not read the file there (a
    // linked folder, a file gone): the teacher is not told it may edit it.
    let (mut w, _) = setup();
    w.plugins
        .set_source_folder("git", in_workspace(&["plugins", "git"]));
    let refused = refusals(&mut w, &[(ENGINEER, "Commit with care.", "Commit.")]);
    assert!(refused[0].contains("may only edit"), "{refused:?}");
}

#[test]
fn in_any_other_workspace_papotes_own_files_are_never_a_target() {
    let (mut w, disk) = setup();
    let lessons: Vec<(&str, &str, &str)> = SOURCES.iter().map(|p| (*p, "", "Rule.")).collect();
    for text in refusals(&mut w, &lessons) {
        assert!(text.contains("not Papote's source"), "{text}");
    }
    assert_eq!(disk.0.lock().unwrap().len(), 1, "nothing written");

    let (mut w, _) = setup();
    let texts = read(&mut w, &["assistant", "papote.teacher"]);
    let whole = &texts[0];
    assert!(
        whole.contains(
            "## Papote's built-in rules (every agent; they ship with Papote: never a target)"
        ),
        "{whole}"
    );
    assert!(
        whole.contains("## The Assistant's own instructions (never a target)"),
        "{whole}"
    );
    assert!(
        whole.contains("- assistant: built in: never a target."),
        "{whole}"
    );
    // What a conversation started on Home was told, to read only.
    let home = format!(
        "## The Assistant's instructions on Home (never a target)\nA conversation started \
         outside any workspace (on Home) ran on them, in place of the Assistant's own, until it \
         moved into a workspace. The built-in text:\n{}\n\n## Your own instructions",
        crate::agents::home().body
    );
    assert!(whole.contains(&home), "{whole}");
    assert!(!whole.contains("This workspace holds"), "{whole}");
    assert!(!whole.contains("This workspace also holds"), "{whole}");
    assert!(
        texts[1].starts_with("assistant is Papote's own: never a target."),
        "{}",
        texts[1]
    );
    // The Teacher's own: the override a lesson would write, and no source beside it.
    assert!(texts[2].starts_with(TEACHER_OVERRIDE), "{}", texts[2]);
    assert!(texts[2].ends_with(TEACHER_FILE), "{}", texts[2]);
}

#[test]
fn in_papotes_source_the_teacher_is_told_its_own_files_are_targets() {
    let (mut w, _) = papotes_source();
    let texts = read(&mut w, &["assistant", "papote.teacher"]);
    let whole = &texts[0];
    for says in [
        format!("This workspace holds their source, {RULES_SOURCE}: a lesson may edit it."),
        format!("This workspace holds the source of its file, {ASSISTANT_SOURCE}: a lesson may"),
        format!("the source of the built-in text, {TEACHER_SOURCE}: a lesson may edit its body"),
        format!("- assistant: built in; this workspace holds its source, {ASSISTANT_SOURCE}"),
        format!(
            "This workspace holds the source of their file, {HOME_SOURCE}: a lesson may edit \
             its body."
        ),
        format!("The file as it is now:\n{}\n\n", HOME_FILE.trim_end()),
        "The change ships with the next build of Papote".to_owned(),
        format!("The file as it is now:\n{RULES}\n"),
    ] {
        assert!(whole.contains(&says), "{says}\n---\n{whole}");
    }
    // The file is the text in effect: it is not shown twice.
    assert!(!whole.contains("built with another text"), "{whole}");
    assert!(texts[1].starts_with(ASSISTANT_SOURCE), "{}", texts[1]);
    assert!(texts[1].contains(ASSISTANT_FILE), "{}", texts[1]);
    assert!(texts[2].starts_with(TEACHER_OVERRIDE), "{}", texts[2]);
    assert!(
        texts[2].contains(&format!(
            "\n\n{TEACHER_SOURCE} (the source of the built-in file"
        )),
        "{}",
        texts[2]
    );
    assert!(texts[2].ends_with(TEACHER_FILE), "{}", texts[2]);
}

#[test]
fn a_source_edited_since_the_build_is_shown_beside_the_text_in_effect() {
    let (mut w, disk) = papotes_source();
    put(&disk, RULES_SOURCE, "Answer in one line.\n");
    let whole = read(&mut w, &[]).remove(0);
    assert!(
        whole.contains("The file as it is now:\nAnswer in one line.\n\nThe running Papote"),
        "{whole}"
    );
    assert!(whole.contains(RULES), "{whole}");
}

#[test]
fn in_papotes_source_a_lesson_edits_the_shipped_files() {
    let (mut w, disk) = papotes_source();
    let card = proposed(&mut w, |s, m| {
        vec![
            lesson(
                s,
                m,
                RULES_SOURCE,
                "Answer plainly and briefly.",
                "Answer plainly, briefly and kindly.",
            ),
            lesson(
                s,
                m,
                ASSISTANT_SOURCE,
                "You are the Assistant of Papote.",
                "You are the Assistant of Papote. Say what you checked.",
            ),
            lesson(
                s,
                m,
                TEACHER_SOURCE,
                "- Two good lessons beat ten weak ones.",
                "- One good lesson beats ten weak ones.",
            ),
            lesson(
                s,
                m,
                HOME_SOURCE,
                "Answer what they asked, then stop.",
                "Answer what they asked, then stop. Say what you checked.",
            ),
        ]
    });
    assert_eq!(file(&disk, TEACHER_SOURCE).as_deref(), Some(TEACHER_FILE));
    let all = (0..4).map(|_| apply(None)).collect();
    answer(&w, &card, all).unwrap();
    let results: Vec<LessonResult> = outcomes(&w, &card).1.iter().map(|r| r.0).collect();
    assert_eq!(results, [LessonResult::Applied; 4]);
    assert_eq!(
        file(&disk, HOME_SOURCE).unwrap(),
        HOME_FILE.replace(
            "Answer what they asked, then stop.",
            "Answer what they asked, then stop. Say what you checked."
        )
    );

    let rules = file(&disk, RULES_SOURCE).unwrap();
    assert!(
        rules.contains("Answer plainly, briefly and kindly."),
        "{rules}"
    );
    assert_eq!(
        file(&disk, ASSISTANT_SOURCE).unwrap(),
        ASSISTANT_FILE.replace(
            "You are the Assistant of Papote.",
            "You are the Assistant of Papote. Say what you checked."
        )
    );
    assert_eq!(
        file(&disk, TEACHER_SOURCE).unwrap(),
        TEACHER_FILE.replace(
            "- Two good lessons beat ten weak ones.",
            "- One good lesson beats ten weak ones."
        )
    );
    // The source was edited, not an override made beside it.
    assert_eq!(file(&disk, TEACHER_OVERRIDE), None);
    assert_eq!(file(&disk, ".papote/agents/overrides/assistant.md"), None);
}

#[test]
fn in_papotes_source_a_lesson_still_keeps_to_the_shipped_files_and_their_bodies() {
    let (mut w, disk) = papotes_source();
    put(&disk, "crates/papote-core/src/agents/mod.rs", "// code");
    let refused = refusals(
        &mut w,
        &[
            (
                TEACHER_SOURCE,
                "  - files.search",
                "  - files.search\n  - files.write",
            ),
            (ASSISTANT_SOURCE, "name: assistant", "name: boss"),
            // The Home file's tools are the core's in code: a lesson never rewrites the list.
            (
                HOME_SOURCE,
                "  - papote.delete_workspace",
                "  - papote.delete_workspace\n  - files.write",
            ),
            ("crates/papote-core/src/agents/mod.rs", "", "x"),
            ("crates/papote-core/src/agents/../rules.md", "", "x"),
            ("Cargo.toml", "", "x"),
            (".papote/agents/overrides/assistant.md", "", "x"),
        ],
    );
    for text in &refused[..3] {
        assert!(text.contains("front matter"), "{text}");
    }
    for text in &refused[3..6] {
        assert!(text.contains("may only edit"), "{text}");
    }
    assert!(refused[6].contains("not one of"), "{}", refused[6]);
    assert_eq!(file(&disk, TEACHER_SOURCE).as_deref(), Some(TEACHER_FILE));
    assert_eq!(
        file(&disk, ASSISTANT_SOURCE).as_deref(),
        Some(ASSISTANT_FILE)
    );
    assert_eq!(file(&disk, HOME_SOURCE).as_deref(), Some(HOME_FILE));
}

#[test]
fn customize_first_writes_an_override_as_the_file_it_overrides_verbatim() {
    let (w, disk) = setup();
    let path = block_on(w.engine.agent_override(&w.slug, "assistant")).unwrap();
    assert_eq!(path, ".papote/agents/overrides/assistant.md");
    assert_eq!(file(&disk, &path).as_deref(), Some(ASSISTANT_FILE));
    let path = block_on(w.engine.agent_override(&w.slug, "git.engineer")).unwrap();
    assert_eq!(path, ".papote/agents/overrides/git.engineer.md");
    assert_eq!(file(&disk, &path).as_deref(), Some(ENGINEER_FILE));

    // An override just written changes nothing of what the Assistant is and runs on.
    let agents = block_on(w.engine.agents(&w.slug)).unwrap();
    let assistant = &agents[0];
    assert_eq!(assistant.entry.override_problem, None);
    assert_eq!(assistant.instructions, crate::agents::assistant().body);
    assert_eq!(
        assistant.entry.description,
        crate::agents::assistant().description
    );
}
