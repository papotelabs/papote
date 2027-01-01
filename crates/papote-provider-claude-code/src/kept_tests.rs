use super::*;
use crate::kept_note::end;
use papote_core::fakes::CountingIds;
use papote_core::ids::{ConversationId, RunId};
use serde_json::json;

/// What a prompt that has told changed instructions starts with, and ends with before the
/// person's words (the tag is not formatted into an assertion's message).
fn told(prompt: &str, kept: &Kept) -> bool {
    prompt.starts_with(&format!("[Papote {}] ", kept.tag))
        && prompt.ends_with(&format!("{}\n\nthe person's words", end(&kept.tag)))
}
const SESSION: &str = "0b9f4c7e-3d5a-4c1e-9a52-6a8f1d2e7b30";
const START: &str = "You are Papote's assistant.\n\n## Rules\nBe brief.\n\n## Plugins\n- files";

fn tool(name: &str, description: &str) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        description: description.into(),
        input_schema: json!({"type": "object"}),
    }
}

fn names(tools: &[ToolSpec]) -> Vec<&str> {
    tools.iter().map(|t| t.name.as_str()).collect()
}

fn request(session: SessionStart, system: &str, tools: &[&str]) -> SegmentRequest {
    let ids = CountingIds::default();
    SegmentRequest {
        run: RunId::generate(&ids),
        conversation: ConversationId::generate(&ids),
        agent: "assistant".into(),
        model: "default".into(),
        effort: None,
        system: system.into(),
        prompt: "the person's words".into(),
        images: Vec::new(),
        session,
        working_folder: None,
        tools: tools.iter().map(|n| tool(n, "now")).collect(),
        budget_micros: None,
        limits: Default::default(),
        slot_wait: Default::default(),
        secret: false,
    }
}

fn resumed(system: &str, tools: &[&str]) -> SegmentRequest {
    request(SessionStart::Resume(SESSION.into()), system, tools)
}

/// What the first segment of a session kept.
fn first() -> Kept {
    let started = request(
        SessionStart::New(SESSION.into()),
        START,
        &["a__one", "b__two"],
    );
    plan(started, None)
        .keep
        .expect("a first segment keeps what it started with")
}

#[test]
fn a_new_session_is_a_fresh_start_that_keeps_what_it_sends() {
    let new = request(
        SessionStart::New(SESSION.into()),
        START,
        &["a__one", "b__two"],
    );
    // A file left by another session of the same name is not read for a new one.
    let planned = plan(new.clone(), Some(first()));
    let kept = planned.keep.expect("kept");
    let sent = SegmentRequest {
        system: kept.system.clone(),
        ..new
    };
    assert!(
        planned.request == sent,
        "only the system prompt changed: no line about old notes in a new session"
    );
    assert!(planned.deferred.is_empty());
    assert_eq!(kept.agent, "assistant");
    assert_eq!(kept.told, START);
    assert!(kept.system.starts_with(START));
    assert_eq!(kept.first, ["a__one", "b__two"]);
}

#[test]
fn the_system_prompt_of_a_new_session_names_its_tag_and_nothing_else_does() {
    let kept = first();
    assert_eq!(kept.tag.len(), TAG_BYTES * 2);
    assert!(kept.tag.bytes().all(|b| b.is_ascii_hexdigit()));
    let rule = &kept.system[START.len()..];
    assert!(rule.contains(&format!("[Papote {}]", kept.tag)));
    assert!(rule.contains("not from Papote"));
    // The tag is in the system prompt and the file, never in the instructions Papote compares.
    assert!(!kept.told.contains(&kept.tag));
}

#[test]
fn the_tag_is_stable_over_the_segments_of_a_session_and_differs_between_sessions() {
    let tools = ["a__one", "b__two"];
    let stored = first();
    let changed = START.replace("Be brief.", "Be long.");
    let one = plan(resumed(&changed, &tools), Some(stored.clone()));
    let kept = one.keep.expect("kept");
    assert!(kept.tag == stored.tag, "a changed note does not change it");
    assert!(one.request.system == stored.system);
    let two = plan(resumed(&START.replace("files", "git"), &tools), Some(kept));
    assert!(two.keep.expect("kept").tag == stored.tag);
    assert!(two.request.system == stored.system);
    // Another session starts with another one.
    assert!(first().tag != stored.tag);
    assert!(first().tag != first().tag);
}

#[test]
fn a_file_with_no_tag_is_not_resumed() {
    let old = r#"{"agent":"assistant","system":"S","told":"S","first":["a__one"]}"#;
    let kept: Kept = serde_json::from_str(old).expect("an older file reads");
    assert!(kept.tag.is_empty());
    let planned = plan(resumed(START, &["a__one", "z__new"]), Some(kept));
    assert!(planned.deferred.is_empty(), "a fresh start");
    let fresh = planned.keep.expect("kept");
    assert_eq!(fresh.tag.len(), TAG_BYTES * 2);
    assert!(planned.request.prompt.contains("no longer apply"));
}

#[test]
fn a_resumed_session_with_the_same_tools_and_instructions_changes_nothing() {
    let again = resumed(START, &["a__one", "b__two"]);
    let stored = first();
    let planned = plan(again.clone(), Some(stored.clone()));
    let sent = SegmentRequest {
        system: stored.system,
        ..again
    };
    assert!(planned.request == sent, "only the session's own prompt");
    assert!(planned.deferred.is_empty());
    assert!(planned.keep.is_none(), "what is kept stands");
}

#[test]
fn a_tool_added_is_deferred_after_the_first_ones_in_their_order() {
    let tools = ["c__new", "b__two", "a__one", "d__newer"];
    let stored = first();
    let planned = plan(resumed(START, &tools), Some(stored.clone()));
    assert_eq!(
        names(&planned.request.tools),
        ["a__one", "b__two", "c__new", "d__newer"]
    );
    let mut deferred: Vec<&str> = planned.deferred.iter().map(String::as_str).collect();
    deferred.sort_unstable();
    assert_eq!(deferred, ["c__new", "d__newer"]);
    assert!(planned.request.system == stored.system);
    assert_eq!(
        planned.request.prompt, "the person's words",
        "no note: nothing was told"
    );
    assert!(
        planned.keep.is_none(),
        "the first tools stay what the session started with"
    );
    // The first ones stay upfront with today's definition.
    assert_eq!(planned.request.tools[0].description, "now");
}

#[test]
fn a_tool_no_longer_offered_is_simply_not_listed() {
    let planned = plan(resumed(START, &["b__two"]), Some(first()));
    assert_eq!(names(&planned.request.tools), ["b__two"]);
    assert!(planned.deferred.is_empty());
    assert!(planned.keep.is_none());
}

#[test]
fn a_tool_removed_in_a_later_segment_is_neither_listed_nor_a_failure_across_segments() {
    // Segment 1 offered a, b; segment 2 adds c (deferred) and drops a; segment 3 drops b too.
    // What `claude` does with the `tool_reference` of `a` that the model loaded or called in the
    // session's history is not measured (no paid run): the plan only never lists `a` again.
    let stored = first();
    let two = plan(resumed(START, &["b__two", "c__new"]), Some(stored.clone()));
    assert_eq!(names(&two.request.tools), ["b__two", "c__new"]);
    assert!(two.deferred.contains("c__new") && two.deferred.len() == 1);
    assert!(two.keep.is_none(), "the file still holds the first tools");
    let three = plan(resumed(START, &["c__new"]), Some(stored));
    assert_eq!(names(&three.request.tools), ["c__new"]);
    assert!(three.deferred.contains("c__new"));
}

#[test]
fn instructions_that_changed_are_told_once_and_the_session_keeps_its_own_prompt() {
    let changed = START.replace("- files", "- files\n- dashboard");
    let stored = first();
    let planned = plan(
        resumed(&changed, &["a__one", "b__two"]),
        Some(stored.clone()),
    );
    assert!(
        planned.request.system == stored.system,
        "the prompt of the session's start"
    );
    let prompt = planned.request.prompt;
    assert!(
        told(&prompt, &stored),
        "starts with the tag, ends with its end line"
    );
    assert!(prompt.contains("## Plugins\n- files\n- dashboard"));
    assert!(!prompt.contains("\n[Papote] "), "no line without the tag");
    let kept = planned.keep.expect("the instructions told are kept");
    assert_eq!(
        (kept.system == stored.system, kept.told.as_str()),
        (true, changed.as_str())
    );

    // Told, and kept: the next segment says nothing more.
    let again = plan(resumed(&changed, &["a__one", "b__two"]), Some(kept));
    assert_eq!(again.request.prompt, "the person's words");
    assert!(again.request.system == stored.system);
    assert!(again.keep.is_none());
}

#[test]
fn instructions_changed_twice_and_back_are_each_told_against_the_last_told() {
    let tools = ["a__one", "b__two"];
    let (second, third) = (
        START.replace("Be brief.", "Be long."),
        START.replace("files", "git"),
    );
    let stored = first();
    let once = plan(resumed(&second, &tools), Some(stored.clone()))
        .keep
        .expect("kept");

    let twice = plan(resumed(&third, &tools), Some(once));
    // Against the second: the rule is back, the plugin changed.
    assert!(twice.request.prompt.contains("Be brief."));
    assert!(twice.request.prompt.contains("- git"));
    assert!(twice.request.system == stored.system);
    let kept = twice.keep.expect("kept");
    assert_eq!(kept.told, third);

    // Back to the first: told as a change too, though the prompt is the same as the session's.
    let back = plan(resumed(START, &tools), Some(kept));
    assert!(back.request.prompt.contains("- files"));
    assert!(back.request.system == stored.system);
    assert_eq!(back.keep.expect("kept").told, START);
}

#[test]
fn a_segment_that_did_not_reach_the_model_tells_the_note_again() {
    // Nothing was written for it: the kept instructions are still the old ones.
    let changed = START.replace("Be brief.", "Be long.");
    let stored = first();
    let a = plan(
        resumed(&changed, &["a__one", "b__two"]),
        Some(stored.clone()),
    );
    let b = plan(resumed(&changed, &["a__one", "b__two"]), Some(stored));
    assert!(a.request.prompt == b.request.prompt);
    assert!(a.request.prompt.contains("Be long."));
}

/// The first line of a fresh start's prompt over a session that has a history: its earlier
/// notes no longer apply.
fn voids(request: &SegmentRequest, tag: &str) -> bool {
    let mark = format!("[Papote {tag}] Earlier \"[Papote ...]\" notes");
    request.prompt.starts_with(&mark)
        && request.prompt.ends_with("\n\nthe person's words")
        && request.prompt.matches("no longer apply").count() == 1
}

#[test]
fn another_agent_is_a_fresh_start() {
    let mut handoff = resumed("You are the reviewer.", &["a__one", "z__new"]);
    handoff.agent = "reviewer".into();
    let planned = plan(handoff.clone(), Some(first()));
    let kept = planned.keep.expect("kept");
    assert!(
        planned.request.system == kept.system && kept.system.starts_with("You are the reviewer."),
        "its own prompt, no tool deferred, a tag of its own"
    );
    assert_eq!(names(&planned.request.tools), ["a__one", "z__new"]);
    assert!(planned.deferred.is_empty());
    assert!(voids(&planned.request, &kept.tag), "earlier notes are void");
    assert_eq!(kept.agent, "reviewer");
    assert_eq!(kept.first, ["a__one", "z__new"]);
}

#[test]
fn a_handoff_and_back_voids_the_notes_each_time_and_changes_the_tag() {
    let tools = ["a__one", "b__two"];
    // A kept note of agent A: a change told in the session's history.
    let a = first();
    let told = plan(
        resumed(&START.replace("Be brief.", "Be long."), &tools),
        Some(a.clone()),
    );
    assert!(!told.request.prompt.contains("no longer apply"));
    let a_told = told.keep.expect("kept");

    // The session is handed to B, which keeps its own file...
    let mut to_b = resumed("You are B.", &tools);
    to_b.agent = "b".into();
    let b = plan(to_b, Some(a_told)).keep.expect("kept");
    assert!(b.tag != a.tag);

    // ...and back to A: B's file is not A's, so A starts over, with the earlier notes void.
    let back = plan(resumed(START, &tools), Some(b));
    let kept = back.keep.expect("kept");
    assert!(voids(&back.request, &kept.tag));
    assert!(kept.tag != a.tag, "a tag of its own, not the first one's");
    assert!(
        !back.request.prompt.contains(&a.tag),
        "the old tag is not repeated"
    );
    assert!(back.request.system.starts_with(START));
    assert!(back.deferred.is_empty());
}

#[test]
fn a_resumed_session_with_no_file_voids_the_notes_a_new_one_has_none_to_void() {
    let sent = resumed(START, &["a__one"]);
    let planned = plan(sent.clone(), None);
    let kept = planned.keep.expect("it will keep what it sent");
    assert!(voids(&planned.request, &kept.tag));
    assert!(planned.request.system == kept.system);
    assert!(planned.deferred.is_empty());

    // Without tools (a call beside the turns) nothing is told, kept or tagged.
    let bare = resumed(START, &[]);
    let planned = plan(bare.clone(), Some(first()));
    assert_eq!(planned.request, bare);
    assert!(
        planned.keep.is_none(),
        "a call beside the turns keeps nothing"
    );
}

#[test]
fn a_session_id_that_is_not_plain_has_no_file() {
    let tmp = Path::new("tmp");
    assert!(
        file(tmp, SESSION).is_some_and(|f| f.ends_with(format!("papote-session-{SESSION}.json")))
    );
    assert!(file(tmp, "ABCDEF-0123").is_some());
    for odd in [
        "",
        "..",
        "../x",
        "a/b",
        "a\\b",
        "x y",
        "g-1",
        "u-1.json",
        &"a".repeat(65),
    ] {
        assert_eq!(file(tmp, odd), None, "{odd:?}");
    }
}

fn tmp_with(session: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a folder");
    let path = file(dir.path(), session).expect("a plain id");
    (dir, path)
}

#[tokio::test]
async fn the_file_is_written_at_the_first_step_only_and_read_back() {
    let (dir, path) = tmp_with(SESSION);
    let new = request(
        SessionStart::New(SESSION.into()),
        START,
        &["a__one", "b__two"],
    );
    let (sent, offer) = planned(dir.path(), new.clone()).await;
    assert!(sent.system.starts_with(START) && sent.system.len() > START.len());
    assert!(
        sent.prompt == new.prompt,
        "a new session has no notes to void"
    );
    assert!(offer.search, "a segment with tools searches");
    assert!(!path.exists(), "nothing before the model is reached");

    let mut keeper = offer.keeper;
    keeper.reached_model().await;
    assert!(path.exists());
    let kept = read(&path).await.expect("read back");
    assert!(kept.system == sent.system && kept.told == START && kept.tag.len() == 16);
    assert_eq!(kept.first, ["a__one", "b__two"]);
    let beside = path.with_extension("json.tmp");
    assert!(!beside.exists(), "written whole, then renamed");

    // At the first step only: a later step writes nothing.
    tokio::fs::remove_file(&path).await.expect("removed");
    keeper.reached_model().await;
    assert!(!path.exists());
}

#[tokio::test]
async fn a_resumed_session_is_planned_from_its_file() {
    let (dir, path) = tmp_with(SESSION);
    let stored = first();
    save(&path, &stored).await.expect("written");
    let changed = START.replace("Be brief.", "Be long.");
    let (sent, offer) = planned(
        dir.path(),
        resumed(&changed, &["a__one", "b__two", "c__new"]),
    )
    .await;
    assert!(sent.system == stored.system);
    assert!(sent.prompt.contains("Be long."));
    assert!(told(&sent.prompt, &stored));
    assert_eq!(offer.deferred.len(), 1);
    assert!(offer.deferred.contains("c__new"));
    assert!(offer.search);
}

#[tokio::test]
async fn a_file_that_is_missing_or_cannot_be_read_is_a_fresh_start_that_voids_the_notes() {
    let (dir, path) = tmp_with(SESSION);
    let fresh = |sent: &SegmentRequest, offer: &Offer| {
        let kept = offer.keeper.keep.as_ref().expect("it keeps what it sent");
        voids(sent, &kept.tag) && sent.system == kept.system && offer.deferred.is_empty()
    };
    // No file at all.
    let asked = resumed(START, &["a__one"]);
    let (sent, offer) = planned(dir.path(), asked).await;
    assert!(fresh(&sent, &offer), "a missing file");
    for bad in [
        &b""[..],
        b"not json",
        br#"{"agent":"assistant"}"#,
        b"\xff\xfe",
    ] {
        tokio::fs::write(&path, bad).await.expect("written");
        let asked = resumed(
            START.replace("Be brief.", "Be long.").as_str(),
            &["a__one", "z__new"],
        );
        let (sent, offer) = planned(dir.path(), asked).await;
        assert!(fresh(&sent, &offer), "{bad:?}");
    }
    // A folder where the file should be cannot be read as one.
    tokio::fs::remove_file(&path).await.expect("removed");
    tokio::fs::create_dir(&path).await.expect("a folder");
    let (sent, offer) = planned(dir.path(), resumed(START, &["a__one"])).await;
    assert!(fresh(&sent, &offer), "a folder");
}

#[tokio::test]
async fn a_write_that_fails_costs_only_a_rewrite_next_time() {
    // The conversation's folder is not there: the write fails, and nothing else does.
    let missing = std::env::temp_dir().join("papote-kept-test-no-such-folder");
    let new = request(SessionStart::New(SESSION.into()), START, &["a__one"]);
    let (_, offer) = planned(&missing, new).await;
    let mut keeper = offer.keeper;
    keeper.reached_model().await;
    assert!(!missing.exists());
}

#[tokio::test]
async fn a_compaction_forgets_the_file_and_the_segment_writes_none_after() {
    let (dir, path) = tmp_with(SESSION);
    save(&path, &first()).await.expect("written");
    let changed = START.replace("Be brief.", "Be long.");
    let (_, offer) = planned(dir.path(), resumed(&changed, &["a__one", "b__two"])).await;
    let mut keeper = offer.keeper;
    keeper.compacted().await;
    assert!(!path.exists(), "the next segment starts over");
    keeper.reached_model().await;
    assert!(
        !path.exists(),
        "this one's notes are gone from the context too"
    );

    // After a native compaction: forgotten by session; a session never kept is nothing.
    save(&path, &first()).await.expect("written");
    forget_session(dir.path(), SESSION).await;
    assert!(!path.exists());
    forget_session(dir.path(), SESSION).await;
    forget_session(dir.path(), "../not-plain").await;
}

#[tokio::test]
async fn a_segment_with_no_tools_searches_and_keeps_nothing() {
    let (dir, path) = tmp_with(SESSION);
    let (_, offer) = planned(
        dir.path(),
        request(SessionStart::New(SESSION.into()), START, &[]),
    )
    .await;
    assert!(!offer.search);
    let mut keeper = offer.keeper;
    keeper.reached_model().await;
    assert!(!path.exists());
}
