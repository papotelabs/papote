use super::*;
use crate::kept_note::END;
use papote_core::fakes::CountingIds;
use papote_core::ids::{ConversationId, RunId};
use serde_json::json;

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
    let sent = new.clone();
    // A file left by another session of the same name is not read for a new one.
    let planned = plan(new, Some(first()));
    assert_eq!(planned.request, sent);
    assert!(planned.deferred.is_empty());
    let kept = planned.keep.expect("kept");
    assert_eq!(kept.agent, "assistant");
    assert_eq!((kept.system.as_str(), kept.told.as_str()), (START, START));
    assert_eq!(kept.first, ["a__one", "b__two"]);
}

#[test]
fn a_resumed_session_with_the_same_tools_and_instructions_changes_nothing() {
    let again = resumed(START, &["a__one", "b__two"]);
    let planned = plan(again.clone(), Some(first()));
    assert_eq!(planned.request, again);
    assert!(planned.deferred.is_empty());
    assert_eq!(planned.keep, None, "what is kept stands");
}

#[test]
fn a_tool_added_is_deferred_after_the_first_ones_in_their_order() {
    let tools = ["c__new", "b__two", "a__one", "d__newer"];
    let planned = plan(resumed(START, &tools), Some(first()));
    assert_eq!(
        names(&planned.request.tools),
        ["a__one", "b__two", "c__new", "d__newer"]
    );
    let mut deferred: Vec<&str> = planned.deferred.iter().map(String::as_str).collect();
    deferred.sort_unstable();
    assert_eq!(deferred, ["c__new", "d__newer"]);
    assert_eq!(planned.request.system, START);
    assert_eq!(
        planned.request.prompt, "the person's words",
        "no note: nothing was told"
    );
    assert_eq!(
        planned.keep, None,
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
    assert_eq!(planned.keep, None);
}

#[test]
fn instructions_that_changed_are_told_once_and_the_session_keeps_its_own_prompt() {
    let changed = START.replace("- files", "- files\n- dashboard");
    let planned = plan(resumed(&changed, &["a__one", "b__two"]), Some(first()));
    assert_eq!(
        planned.request.system, START,
        "the prompt of the session's start"
    );
    let prompt = planned.request.prompt;
    assert!(prompt.starts_with("[Papote] "), "{prompt}");
    assert!(
        prompt.contains("## Plugins\n- files\n- dashboard"),
        "{prompt}"
    );
    assert!(
        prompt.ends_with(&format!("{END}\n\nthe person's words")),
        "{prompt}"
    );
    let kept = planned.keep.expect("the instructions told are kept");
    assert_eq!(
        (kept.system.as_str(), kept.told.as_str()),
        (START, changed.as_str())
    );

    // Told, and kept: the next segment says nothing more.
    let again = plan(resumed(&changed, &["a__one", "b__two"]), Some(kept));
    assert_eq!(again.request.prompt, "the person's words");
    assert_eq!(again.request.system, START);
    assert_eq!(again.keep, None);
}

#[test]
fn instructions_changed_twice_and_back_are_each_told_against_the_last_told() {
    let tools = ["a__one", "b__two"];
    let (second, third) = (
        START.replace("Be brief.", "Be long."),
        START.replace("files", "git"),
    );
    let once = plan(resumed(&second, &tools), Some(first()))
        .keep
        .expect("kept");

    let twice = plan(resumed(&third, &tools), Some(once));
    // Against the second: the rule is back, the plugin changed.
    assert!(
        twice.request.prompt.contains("Be brief."),
        "{}",
        twice.request.prompt
    );
    assert!(
        twice.request.prompt.contains("- git"),
        "{}",
        twice.request.prompt
    );
    assert_eq!(twice.request.system, START);
    let kept = twice.keep.expect("kept");
    assert_eq!(kept.told, third);

    // Back to the first: told as a change too, though the prompt is the same as the session's.
    let back = plan(resumed(START, &tools), Some(kept));
    assert!(
        back.request.prompt.contains("- files"),
        "{}",
        back.request.prompt
    );
    assert_eq!(back.request.system, START);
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
    assert_eq!(a.request.prompt, b.request.prompt);
    assert!(a.request.prompt.contains("Be long."));
}

#[test]
fn another_agent_is_a_fresh_start() {
    let mut handoff = resumed("You are the reviewer.", &["a__one", "z__new"]);
    handoff.agent = "reviewer".into();
    let sent = handoff.clone();
    let planned = plan(handoff, Some(first()));
    assert_eq!(
        planned.request, sent,
        "its own prompt, no tool deferred, no note"
    );
    assert!(planned.deferred.is_empty());
    let kept = planned.keep.expect("kept");
    assert_eq!(kept.agent, "reviewer");
    assert_eq!(kept.first, ["a__one", "z__new"]);
}

#[test]
fn no_file_or_no_tools_is_a_fresh_start() {
    let sent = resumed(START, &["a__one"]);
    let planned = plan(sent.clone(), None);
    assert_eq!(planned.request, sent);
    assert!(planned.deferred.is_empty());
    assert!(planned.keep.is_some(), "it will keep what it sent");

    let bare = resumed(START, &[]);
    let planned = plan(bare.clone(), Some(first()));
    assert_eq!(planned.request, bare);
    assert_eq!(planned.keep, None, "a call beside the turns keeps nothing");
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
    assert_eq!(sent, new);
    assert!(offer.search, "a segment with tools searches");
    assert!(!path.exists(), "nothing before the model is reached");

    let mut keeper = offer.keeper;
    keeper.reached_model().await;
    assert!(path.exists());
    assert_eq!(read(&path).await, Some(first()));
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
    save(&path, &first()).await.expect("written");
    let changed = START.replace("Be brief.", "Be long.");
    let (sent, offer) = planned(
        dir.path(),
        resumed(&changed, &["a__one", "b__two", "c__new"]),
    )
    .await;
    assert_eq!(sent.system, START);
    assert!(sent.prompt.contains("Be long."));
    assert_eq!(offer.deferred.len(), 1);
    assert!(offer.deferred.contains("c__new"));
    assert!(offer.search);
}

#[tokio::test]
async fn a_file_that_cannot_be_read_is_a_fresh_start() {
    let (dir, path) = tmp_with(SESSION);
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
        let (sent, offer) = planned(dir.path(), asked.clone()).await;
        assert_eq!(sent, asked);
        assert!(offer.deferred.is_empty());
    }
    // A folder where the file should be cannot be read as one.
    tokio::fs::remove_file(&path).await.expect("removed");
    tokio::fs::create_dir(&path).await.expect("a folder");
    let asked = resumed(START, &["a__one"]);
    assert_eq!(planned(dir.path(), asked.clone()).await.0, asked);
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
