use super::*;

fn input() -> Value {
    json!({ "questions": [
        { "question": "Which database?", "header": "Database",
          "options": [ { "label": "SQLite", "description": "One file" },
                       { "label": "Postgres", "description": "A server" } ] },
        { "question": "Cache?", "header": "Cache", "multiSelect": true,
          "options": [ { "label": "Redis", "description": "r" },
                       { "label": "Memory", "description": "m" } ] },
        { "question": "Where to host?", "header": "Hosting",
          "options": [ { "label": "Fly", "description": "f" },
                       { "label": "VPS", "description": "v" } ] }
    ] })
}

fn answer(index: u32) -> QuestionAnswer {
    QuestionAnswer {
        index,
        selected: vec![],
        other: None,
        notes: None,
        dismissed: false,
        attachments: vec![],
    }
}

#[test]
fn an_attachment_alone_answers_and_a_dismissed_answer_takes_none() {
    let data = parse_ask(&input()).unwrap();
    let id = crate::ids::AttachmentId::parse(&format!("a_{:026}", 1)).unwrap();
    let mut answers = vec![answer(0), answer(1), answer(2)];
    answers[0].attachments = vec![id.clone()];
    // One image alone says something: the other questions go unanswered.
    assert!(check_answers(&data, &answers).is_ok());
    assert_eq!(
        answer_text(&data, &answers),
        "Database: 1 image\nCache: not answered\nHosting: not answered"
    );
    answers[0].attachments.push(id.clone());
    assert!(answer_text(&data, &answers).starts_with("Database: 2 images\n"));
    answers[1].dismissed = true;
    answers[1].attachments = vec![id];
    assert!(
        check_answers(&data, &answers)
            .unwrap_err()
            .contains("no attachment")
    );
}

#[test]
fn accepts_a_valid_call() {
    let data = parse_ask(&input()).unwrap();
    assert_eq!(data.questions.len(), 3);
    assert!(data.questions[1].multi_select);
}

#[test]
fn refuses_unknown_fields_and_limits() {
    let mut extra = input();
    extra["questions"][0]["colour"] = json!("red");
    assert!(parse_ask(&extra).is_err());

    let mut long = input();
    long["questions"][0]["header"] = json!("a header too long");
    assert!(parse_ask(&long).unwrap_err().contains("header"));

    let mut one = input();
    one["questions"][0]["options"] = json!([{ "label": "A", "description": "a" }]);
    assert!(parse_ask(&one).unwrap_err().contains("options"));

    let mut twice = input();
    twice["questions"][0]["options"][1]["label"] = json!("SQLite");
    assert!(parse_ask(&twice).unwrap_err().contains("twice"));

    assert!(parse_ask(&json!({ "questions": [] })).is_err());
}

#[test]
fn formats_the_result_as_the_wiki_shows() {
    let data = parse_ask(&input()).unwrap();
    let mut a0 = answer(0);
    a0.selected = vec!["SQLite".into()];
    let mut a1 = answer(1);
    a1.other = Some("none for now".into());
    a1.notes = Some("revisit after the first release".into());
    let mut a2 = answer(2);
    a2.dismissed = true;
    let answers = vec![a0, a1, a2];
    check_answers(&data, &answers).unwrap();
    assert_eq!(
        answer_text(&data, &answers),
        format!(
            "Database: SQLite\n\
             Cache: typed \"none for now\". Notes: \"revisit after the first release\"\n\
             Hosting: dismissed\n{TYPED_HINT}"
        )
    );
    assert!(!all_dismissed(&answers));
}

#[test]
fn a_question_left_blank_comes_back_not_answered() {
    let data = parse_ask(&input()).unwrap();
    let mut answers = vec![answer(0), answer(1), answer(2)];
    answers[0].selected = vec!["Postgres".into()];
    // Blank typed text is no answer either.
    answers[2].other = Some(" \n".into());
    check_answers(&data, &answers).unwrap();
    assert_eq!(
        answer_text(&data, &answers),
        "Database: Postgres\nCache: not answered\nHosting: not answered"
    );
    assert!(!all_dismissed(&answers));
}

#[test]
fn an_answer_that_says_nothing_is_refused() {
    let data = parse_ask(&input()).unwrap();
    let mut empty = vec![answer(0), answer(1), answer(2)];
    for a in &mut empty {
        a.other = Some("  ".into());
        a.notes = Some("\t".into());
    }
    assert!(
        check_answers(&data, &empty)
            .unwrap_err()
            .contains("nothing answered")
    );
    // One dismissed question is enough to say something.
    empty[1].dismissed = true;
    assert!(check_answers(&data, &empty).is_ok());
}

#[test]
fn typed_words_add_the_line_that_asks_for_a_reply() {
    let data = parse_ask(&input()).unwrap();
    let typed = {
        let mut a = vec![answer(0), answer(1), answer(2)];
        a[0].other = Some("why does the card show?".into());
        a
    };
    let notes_only = {
        let mut a = vec![answer(0), answer(1), answer(2)];
        a[1].notes = Some("and what about tests?".into());
        a
    };
    for answers in [&typed, &notes_only] {
        check_answers(&data, answers).unwrap();
        let text = answer_text(&data, answers);
        assert!(text.ends_with(&format!("\n{TYPED_HINT}")), "{text}");
    }
    assert!(answer_text(&data, &notes_only).starts_with(
        "Database: not answered\nCache: not answered. Notes: \"and what about tests?\"\n"
    ));
    let options_only = {
        let mut a = vec![answer(0), answer(1), answer(2)];
        a[0].selected = vec!["SQLite".into()];
        a[1].selected = vec!["Redis".into(), "Memory".into()];
        a[2].dismissed = true;
        // Words on a dismissed question are not read.
        a[2].notes = Some("ignored".into());
        a
    };
    check_answers(&data, &options_only).unwrap();
    assert_eq!(
        answer_text(&data, &options_only),
        "Database: SQLite\nCache: Redis, Memory\nHosting: dismissed"
    );
}

#[test]
fn checks_answers() {
    let data = parse_ask(&input()).unwrap();
    let mut bad = vec![answer(0), answer(1), answer(2)];
    bad[0].selected = vec!["Mongo".into()];
    assert!(check_answers(&data, &bad).is_err());
    bad[0].selected = vec!["SQLite".into(), "Postgres".into()];
    assert!(
        check_answers(&data, &bad)
            .unwrap_err()
            .contains("one choice")
    );
    assert!(check_answers(&data, &[answer(0)]).is_err());
}

#[test]
fn fallback_lists_labels_or_headers() {
    let data = parse_ask(&input()).unwrap();
    assert_eq!(fallback(&data), "Questions: 3: Database, Cache, Hosting");
    let one = QuestionData {
        questions: vec![data.questions[0].clone()],
    };
    assert_eq!(
        fallback(&one),
        "Question: Which database? (SQLite, Postgres, Other)"
    );
}

#[test]
fn hostile_calls_are_refused_with_the_field_they_break() {
    let edited = |edit: &dyn Fn(&mut Value)| {
        let mut v = input();
        edit(&mut v);
        parse_ask(&v).unwrap_err()
    };
    type Case<'a> = (&'a dyn Fn(&mut Value), &'a str);
    let cases: [Case<'_>; 9] = [
        (&|v| v["questions"] = json!([]), "1 to 4 entries"),
        (
            &|v| {
                let q = v["questions"][0].clone();
                v["questions"] = json!([q.clone(), q.clone(), q.clone(), q.clone(), q]);
            },
            "1 to 4 entries",
        ),
        (
            &|v| v["questions"][0]["question"] = json!(" \n\t"),
            "questions[0].question",
        ),
        // A blank chip label would show an empty chip.
        (
            &|v| v["questions"][1]["header"] = json!("   "),
            "questions[1].header",
        ),
        (
            &|v| v["questions"][2]["header"] = json!("é".repeat(13)),
            "questions[2].header",
        ),
        (
            &|v| v["questions"][0]["options"] = json!([{ "label": "A", "description": "a" }]),
            "questions[0].options must",
        ),
        (
            &|v| v["questions"][0]["options"][1]["description"] = json!(" "),
            "questions[0].options[1] needs",
        ),
        (
            &|v| v["questions"][0]["options"][1]["label"] = json!("SQLite"),
            "questions[0] has the label \"SQLite\" twice",
        ),
        (&|v| v["questions"][0]["extra"] = json!(1), "invalid params"),
    ];
    for (edit, says) in cases {
        let e = edited(edit);
        assert!(e.contains(says), "{says}: {e}");
    }
    for not_an_object in [
        json!(null),
        json!("ask"),
        json!([1]),
        json!({ "questions": "x" }),
    ] {
        assert!(parse_ask(&not_an_object).is_err(), "{not_an_object}");
    }
    // Twelve characters, not bytes: a header of twelve accented letters fits.
    let mut v = input();
    v["questions"][0]["header"] = json!("é".repeat(12));
    assert!(parse_ask(&v).is_ok());
}

#[test]
fn hostile_answers_are_refused() {
    let data = parse_ask(&input()).unwrap();
    let swapped = vec![answer(1), answer(0), answer(2)];
    assert!(
        check_answers(&data, &swapped)
            .unwrap_err()
            .contains("index")
    );
    let too_many = vec![answer(0), answer(1), answer(2), answer(3)];
    assert!(
        check_answers(&data, &too_many)
            .unwrap_err()
            .contains("expected 3")
    );
    // A label chosen twice, or typed text past the bound.
    let mut twice = vec![answer(0), answer(1), answer(2)];
    twice[1].selected = vec!["Redis".into(), "Redis".into()];
    twice[0].selected = vec!["Postgres".into()];
    twice[2].selected = vec!["Fly".into()];
    assert!(check_answers(&data, &twice).unwrap_err().contains("twice"));
    twice[1].selected = vec!["Redis".into()];
    assert!(check_answers(&data, &twice).is_ok());
    twice[2].notes = Some("x".repeat(TYPED_MAX + 1));
    assert!(check_answers(&data, &twice).unwrap_err().contains("notes"));
    // A dismissed answer is not read further.
    let mut dismissed = vec![answer(0), answer(1), answer(2)];
    for a in &mut dismissed {
        a.dismissed = true;
        a.selected = vec!["Mongo".into()];
    }
    assert!(check_answers(&data, &dismissed).is_ok());
    assert_eq!(
        answer_text(&data, &dismissed),
        "Database: dismissed\nCache: dismissed\nHosting: dismissed"
    );
}
