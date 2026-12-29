use super::*;
use crate::plugin::plugin_asks::{TASK_MAX, TITLE_MAX};

fn ws(name: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(name).unwrap()
}

fn plugin(name: &str) -> PluginId {
    PluginId::parse(name).unwrap()
}

fn input(agent: &str, task: &str) -> StartInput {
    StartInput::new(agent.into(), task.into(), None)
}

fn entry(title: &str) -> StartEntry {
    StartEntry {
        agent: "assistant".into(),
        title: title.into(),
        task: "t".into(),
    }
}

struct NoRandom;

impl IdGen for NoRandom {
    fn ulid(&self) -> String {
        "0".repeat(26)
    }
}

#[test]
fn a_token_is_st_and_32_hex_digits_from_the_port_and_fails_closed_without_one() {
    let ids = crate::fakes::CountingIds::default();
    let (a, b) = (new_token(&ids).unwrap(), new_token(&ids).unwrap());
    assert_eq!(a, "st_00000000000000000000000000000001");
    assert_ne!(a, b);
    assert!(matches!(
        new_token(&NoRandom),
        Err(AskRefusal::Unavailable(_))
    ));
}

#[test]
fn a_list_of_one_to_ten_valid_entries_is_checked_entry_by_entry() {
    let ok = check_inputs(vec![
        StartInput::new(
            " a ".into(),
            " Fix CI\nlint ".into(),
            Some(" My\n title ".into()),
        ),
        input("b", "t"),
    ])
    .unwrap();
    assert_eq!(
        (ok[0].agent.as_str(), ok[0].task.as_str()),
        ("a", "Fix CI\nlint")
    );
    assert_eq!(ok[0].title.as_deref(), Some("My title"), "one line");
    assert_eq!(ok[1].title, None);
    assert_eq!(
        check_inputs(vec![input("a", "t"); START_MAX])
            .unwrap()
            .len(),
        START_MAX
    );
}

#[test]
fn an_empty_or_too_long_list_is_refused() {
    for list in [Vec::new(), vec![input("a", "t"); START_MAX + 1]] {
        let refused = check_inputs(list).unwrap_err();
        assert!(refused.is_invalid(), "{refused}");
        assert!(refused.to_string().contains("1 to 10"), "{refused}");
    }
}

#[test]
fn one_invalid_entry_refuses_the_whole_list_and_says_which() {
    let long_task = "x".repeat(TASK_MAX + 1);
    let long_title = StartInput::new("a".into(), "t".into(), Some("x".repeat(TITLE_MAX + 1)));
    for (bad, words) in [
        (input("a", " "), "`task` is empty"),
        (input(" ", "t"), "`agent` is empty"),
        (input("a", &long_task), "over 20000"),
        (long_title, "`title` is over 120"),
    ] {
        let refused = check_inputs(vec![input("a", "t"), bad, input("a", "t")]).unwrap_err();
        assert!(refused.is_invalid(), "{refused}");
        let said = refused.to_string();
        assert!(
            said.contains("conversations[1]") && said.contains(words),
            "{said}"
        );
        assert!(!said.contains("conversation.propose"), "{said}");
    }
}

#[test]
fn a_token_is_taken_once_by_its_own_workspace_and_plugin_before_it_expires() {
    let book = PendingStarts::default();
    let put = |token: &str| {
        book.put(
            token.into(),
            &ws("dev"),
            &plugin("ci"),
            vec![entry("A")],
            Timestamp(0),
        )
        .unwrap();
    };
    put("tok");
    assert_eq!(
        book.take("tok", &ws("dev"), &plugin("ci"), Timestamp(1))
            .unwrap()[0]
            .title,
        "A"
    );
    let again = book
        .take("tok", &ws("dev"), &plugin("ci"), Timestamp(2))
        .unwrap_err();
    assert!(
        again
            .to_string()
            .contains("unknown, expired or already used"),
        "{again}"
    );
    assert!(!again.to_string().contains("tok"), "never the token");

    // Another workspace or plugin is refused, and the token is spent.
    put("tok");
    assert!(
        book.take("tok", &ws("other"), &plugin("ci"), Timestamp(1))
            .is_err()
    );
    assert!(
        book.take("tok", &ws("dev"), &plugin("ci"), Timestamp(1))
            .is_err()
    );
    put("tok");
    assert!(
        book.take("tok", &ws("dev"), &plugin("stranger"), Timestamp(1))
            .is_err()
    );
    assert!(book.is_empty());

    // Expired.
    put("tok");
    assert!(
        book.take("tok", &ws("dev"), &plugin("ci"), Timestamp(TOKEN_TTL_MS))
            .is_err()
    );
    assert!(
        book.take("never", &ws("dev"), &plugin("ci"), Timestamp(0))
            .is_err()
    );
}

#[test]
fn a_cancel_drops_only_its_own_token_and_the_book_is_bounded() {
    let book = PendingStarts::default();
    let put = |token: String, at: i64| {
        book.put(
            token,
            &ws("dev"),
            &plugin("ci"),
            vec![entry("A")],
            Timestamp(at),
        )
    };
    put("a".into(), 0).unwrap();
    book.cancel("a", &ws("dev"), &plugin("stranger"));
    assert_eq!(book.len(), 1, "another plugin's cancel drops nothing");
    book.cancel("a", &ws("dev"), &plugin("ci"));
    assert!(book.is_empty());

    // Many plugins fill the whole book, a few lists each.
    for i in 0..PENDING_MAX {
        let owner = plugin(&format!("p{}", i / PENDING_PER_PLUGIN));
        book.put(
            format!("t{i}"),
            &ws("dev"),
            &owner,
            vec![entry("A")],
            Timestamp(0),
        )
        .unwrap();
    }
    let full = put("more".into(), 1).unwrap_err();
    assert!(matches!(full, AskRefusal::Unavailable(_)), "{full}");
    // The expired ones leave first.
    put("late".into(), TOKEN_TTL_MS).unwrap();
    assert_eq!(book.len(), 1);
}

#[test]
fn one_plugin_in_one_workspace_keeps_at_most_a_few_lists() {
    let book = PendingStarts::default();
    let put = |token: String, w: &str, p: &str| {
        book.put(token, &ws(w), &plugin(p), vec![entry("A")], Timestamp(0))
    };
    for i in 0..PENDING_PER_PLUGIN {
        put(format!("t{i}"), "dev", "ci").unwrap();
    }
    let refused = put("more".into(), "dev", "ci").unwrap_err();
    assert!(matches!(refused, AskRefusal::Unavailable(_)), "{refused}");
    assert!(!refused.to_string().contains("more"), "never the token");
    // Another plugin, or the same one in another workspace, is not held back.
    put("o".into(), "dev", "other").unwrap();
    put("w".into(), "prod", "ci").unwrap();
    // Answering one frees a place.
    book.cancel("t0", &ws("dev"), &plugin("ci"));
    put("again".into(), "dev", "ci").unwrap();
}

#[test]
fn debug_shows_the_count_never_a_token() {
    let book = PendingStarts::default();
    book.put(
        "secret-token".into(),
        &ws("dev"),
        &plugin("ci"),
        vec![entry("A")],
        Timestamp(0),
    )
    .unwrap();
    let shown = format!("{book:?}");
    assert!(!shown.contains("secret-token"), "{shown}");
    assert!(shown.contains('1'), "{shown}");
}

#[test]
fn started_conversations_are_logged_one_each_and_a_refusal_once_without_a_token() {
    let id = |n: u8| ConversationId::parse(&format!("c_{n:026}")).unwrap();
    let started = vec![
        StartedConversation {
            id: id(1),
            agent: "a".into(),
            title: "One".into(),
        },
        StartedConversation {
            id: id(2),
            agent: "b".into(),
            title: "Two".into(),
        },
    ];
    let logged = start_activities(&ws("dev"), &plugin("ci"), &Ok(started));
    assert_eq!(logged.len(), 2);
    assert_eq!(logged[1].reason.as_deref(), Some("started for b: Two"));
    assert_eq!(logged[0].outcome, ActivityOutcome::Allowed);

    let refused = start_activities(&ws("dev"), &plugin("ci"), &Err(gone()));
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].target, "no conversation");
    assert_eq!(refused[0].outcome, ActivityOutcome::Refused);
    let failed = start_activities(
        &ws("dev"),
        &plugin("ci"),
        &Err(AskRefusal::Unavailable("x".into())),
    );
    assert_eq!(failed[0].outcome, ActivityOutcome::Failed);
}
