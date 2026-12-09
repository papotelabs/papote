//! The Teacher and Papote's own agent writer: it reads it like Papote's other files; its
//! shipped source is a lesson's target only where the workspace is Papote's source, body only;
//! its override in a workspace never is (only the Teacher's own override is).

use super::learn::{lesson, setup};
use super::learn_hostile::{answer, apply, outcomes, proposed};
use super::learn_sources::{file, papotes_source, put, read, refusals};
use crate::agents::{
    AGENT_WRITER, AGENT_WRITER_FILE, AGENT_WRITER_SOURCE, ASSISTANT_SOURCE, agent_writer,
};
use crate::learn::lesson::LessonResult;

/// The workspace's override of the agent writer.
const OVERRIDE: &str = ".papote/agents/overrides/papote.agent-writer.md";

/// An override that loads.
const OURS: &str = "---\ndescription: Ours.\n---\nWrite agents our way.\n";

#[test]
fn in_any_other_workspace_the_teacher_reads_it_and_it_is_never_a_target() {
    let (mut w, _) = setup();
    let texts = read(&mut w, &[AGENT_WRITER]);
    let line = format!(
        "- papote.agent-writer: built in: never a target. {}",
        agent_writer().description
    );
    assert!(texts[0].contains(&line), "{}", texts[0]);
    assert_eq!(
        texts[1],
        format!(
            "papote.agent-writer is Papote's own: never a target. The built-in text is in \
             effect:\n{}",
            agent_writer().body
        )
    );

    // Its source is not held here, and its override is no target anywhere.
    let (mut w, disk) = setup();
    put(&disk, OVERRIDE, OURS);
    let refused = refusals(
        &mut w,
        &[
            (AGENT_WRITER_SOURCE, "", "Rule."),
            (OVERRIDE, "Write agents our way.", "Write agents their way."),
        ],
    );
    assert!(refused[0].contains("not Papote's source"), "{}", refused[0]);
    assert!(refused[1].contains("not one of"), "{}", refused[1]);
    assert_eq!(file(&disk, OVERRIDE).as_deref(), Some(OURS));
    assert_eq!(file(&disk, AGENT_WRITER_SOURCE), None);

    // The override in effect is what the teacher is shown, to read only.
    let (mut w, disk) = setup();
    put(&disk, OVERRIDE, OURS);
    let texts = read(&mut w, &[AGENT_WRITER]);
    assert!(
        texts[0].contains("- papote.agent-writer: built in: never a target. Ours."),
        "{}",
        texts[0]
    );
    assert_eq!(
        texts[1],
        format!(
            "papote.agent-writer is Papote's own: never a target. The workspace's override \
             {OVERRIDE} is in effect (an override is never a target):\nWrite agents our way."
        )
    );
}

#[test]
fn in_papotes_source_the_teacher_is_told_its_file_is_a_target() {
    let (mut w, _) = papotes_source();
    let texts = read(&mut w, &[AGENT_WRITER]);
    let whole = &texts[0];
    let line = format!(
        "- papote.agent-writer: built in; this workspace holds its source, \
         {AGENT_WRITER_SOURCE}: a lesson may edit its body (it ships with the next build of \
         Papote). {}",
        agent_writer().description
    );
    assert!(whole.contains(&line), "{whole}");
    // Each of Papote's own agents is told its own file.
    let assistant =
        format!("- assistant: built in; this workspace holds its source, {ASSISTANT_SOURCE}:");
    assert!(whole.contains(&assistant), "{whole}");
    let text = &texts[1];
    let lead = format!(
        "{AGENT_WRITER_SOURCE} (papote.agent-writer is Papote's own, and this workspace holds \
         its source: a lesson may edit its body."
    );
    assert!(text.starts_with(&lead), "{text}");
    assert!(text.contains(AGENT_WRITER_FILE), "{text}");
    let in_effect = format!("The built-in text is in effect:\n{}", agent_writer().body);
    assert!(text.ends_with(&in_effect), "{text}");
}

#[test]
fn in_papotes_source_a_lesson_edits_its_files_body_never_its_front_matter_or_override() {
    let (old, new) = ("Do not commit.", "Do not commit or push.");
    let (mut w, disk) = papotes_source();
    let card = proposed(&mut w, |s, m| {
        vec![lesson(s, m, AGENT_WRITER_SOURCE, old, new)]
    });
    assert_eq!(
        file(&disk, AGENT_WRITER_SOURCE).as_deref(),
        Some(AGENT_WRITER_FILE),
        "nothing is written before Apply"
    );
    answer(&w, &card, vec![apply(None)]).unwrap();
    assert_eq!(outcomes(&w, &card).1, [(LessonResult::Applied, None)]);
    let edited = AGENT_WRITER_FILE.replace(old, new);
    assert_ne!(edited, AGENT_WRITER_FILE);
    assert_eq!(file(&disk, AGENT_WRITER_SOURCE), Some(edited));
    // The source was edited, not an override made beside it.
    assert_eq!(file(&disk, OVERRIDE), None);

    let (mut w, disk) = papotes_source();
    put(&disk, OVERRIDE, OURS);
    let refused = refusals(
        &mut w,
        &[
            (AGENT_WRITER_SOURCE, "model: best", "model: fast"),
            (AGENT_WRITER_SOURCE, "name: agent-writer", "name: boss"),
            (
                AGENT_WRITER_SOURCE,
                "papote.propose_plugin]",
                "papote.propose_plugin, papote.run_trimmed]",
            ),
            (OVERRIDE, "Write agents our way.", "Write agents their way."),
        ],
    );
    for text in &refused[..3] {
        assert!(text.contains("front matter"), "{text}");
    }
    assert!(refused[3].contains("not one of"), "{}", refused[3]);
    assert_eq!(
        file(&disk, AGENT_WRITER_SOURCE).as_deref(),
        Some(AGENT_WRITER_FILE)
    );
    assert_eq!(file(&disk, OVERRIDE).as_deref(), Some(OURS));
}
