use super::*;
use crate::ids::{RunId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use serde_json::{Value, json};

fn entry() -> Value {
    json!({
        "key": "p1", "title": "Markets",
        "prompt": "Give me a recap of the financial news of the last 24 hours.",
        "agent": "assistant",
        "provider": "anthropic", "model": "balanced", "effort": "low",
        "trigger": { "kind": "daily", "at": "07:30" }
    })
}

fn with(change: impl FnOnce(&mut Value)) -> Value {
    let mut e = entry();
    change(&mut e);
    e
}

fn any_agent(_: &str) -> bool {
    true
}

/// The refusal's name for one entry, or `ok`.
fn verdict(e: Value) -> &'static str {
    match check_list(&[e], &any_agent).remove(0) {
        Ok(_) => "ok",
        Err(refusal) => refusal.name(),
    }
}

fn automation() -> Automation {
    serde_json::from_value(entry()).unwrap()
}

#[test]
fn an_automation_reads_and_writes_as_the_page_gives_it() {
    let a = automation();
    assert_eq!(a.trigger, Trigger::Daily { at: "07:30".into() });
    assert_eq!(serde_json::to_value(&a).unwrap(), entry());
    for (trigger, written) in [
        (Trigger::Manual, json!({ "kind": "manual" })),
        (
            Trigger::Every { hours: 6 },
            json!({ "kind": "every", "hours": 6 }),
        ),
        (Trigger::Start, json!({ "kind": "start" })),
    ] {
        assert_eq!(serde_json::to_value(&trigger).unwrap(), written);
        assert_eq!(serde_json::from_value::<Trigger>(written).unwrap(), trigger);
    }
    // The chip's options are optional, and absent ones are not written.
    let bare = with(|e| {
        for k in ["provider", "model", "effort"] {
            e.as_object_mut().unwrap().remove(k);
        }
    });
    let read: Automation = serde_json::from_value(bare.clone()).unwrap();
    assert_eq!((read.provider.as_deref(), read.effort), (None, None));
    assert_eq!(serde_json::to_value(&read).unwrap(), bare);
}

#[test]
fn a_prompt_is_1_to_4000_characters() {
    assert_eq!(verdict(entry()), "ok");
    assert_eq!(verdict(with(|e| e["prompt"] = json!(""))), "prompt");
    assert_eq!(verdict(with(|e| e["prompt"] = json!(" \n\t"))), "prompt");
    // Characters, not bytes.
    let longest = "é".repeat(MAX_PROMPT_CHARS);
    assert_eq!(verdict(with(|e| e["prompt"] = json!(longest))), "ok");
    let over = "é".repeat(MAX_PROMPT_CHARS + 1);
    let refused = check_list(&[with(|e| e["prompt"] = json!(over))], &any_agent).remove(0);
    assert_eq!(refused, Err(AutomationRefusal::Prompt(4_001)));
    assert!(refused.unwrap_err().to_string().contains("4,000"));
}

#[test]
fn a_key_a_view_could_not_act_on_is_refused() {
    let key = |k: String| verdict(with(|e| e["key"] = json!(k)));
    assert_eq!(key("k".repeat(MAX_KEY_UNITS)), "ok");
    assert_eq!(key("k".repeat(MAX_KEY_UNITS + 1)), "key");
    // Counted as a JavaScript string's length: one emoji is two units.
    assert_eq!(key("😀".repeat(MAX_KEY_UNITS / 2)), "ok");
    assert_eq!(key("😀".repeat(MAX_KEY_UNITS / 2 + 1)), "key");
}

#[test]
fn a_trigger_out_of_range_or_unknown_is_named() {
    let trigger = |t: Value| verdict(with(|e| e["trigger"] = t));
    for ok in [
        json!({ "kind": "manual" }),
        json!({ "kind": "start" }),
        json!({ "kind": "every", "hours": 1 }),
        json!({ "kind": "every", "hours": 168 }),
        json!({ "kind": "daily", "at": "00:00" }),
        json!({ "kind": "daily", "at": "23:59" }),
    ] {
        assert_eq!(trigger(ok.clone()), "ok", "{ok}");
    }
    for bad in [
        json!({ "kind": "every", "hours": 0 }),
        json!({ "kind": "every", "hours": 169 }),
        json!({ "kind": "every", "hours": 2.5 }),
        json!({ "kind": "every", "hours": -1 }),
        json!({ "kind": "every" }),
        json!({ "kind": "daily", "at": "7:30" }),
        json!({ "kind": "daily", "at": "24:00" }),
        json!({ "kind": "daily", "at": "07:60" }),
        json!({ "kind": "daily", "at": "0730" }),
        json!({ "kind": "daily", "at": "+7:30" }),
        json!({ "kind": "daily", "at": "07:30:00" }),
        json!({ "kind": "weekly" }),
        json!("daily"),
    ] {
        assert_eq!(trigger(bad.clone()), "trigger", "{bad}");
    }
    assert_eq!(parse_time_of_day("07:30"), Some((7, 30)));
}

#[test]
fn one_bad_entry_is_refused_and_the_others_stand() {
    let known = |agent: &str| agent == "assistant";
    let list = [
        entry(),
        with(|e| {
            e["key"] = json!("p2");
            e["agent"] = json!("wiki.writer");
        }),
        with(|e| e["key"] = json!("p1")),
        with(|e| e["key"] = json!("")),
        json!({ "key": "p5" }),
        with(|e| {
            e["key"] = json!("p6");
            e["effort"] = json!("extreme");
        }),
        with(|e| e["key"] = json!("p7")),
    ];
    let names: Vec<&str> = check_list(&list, &known)
        .iter()
        .map(|r| r.as_ref().map_or_else(|e| e.name(), |_| "ok"))
        .collect();
    assert_eq!(
        names,
        [
            "ok",
            "unknown-agent",
            "key",
            "key",
            "malformed",
            "malformed",
            "ok"
        ]
    );
}

#[test]
fn at_most_100_automations_per_list() {
    let list: Vec<Value> = (0..=MAX_AUTOMATIONS + 1)
        .map(|n| {
            with(|e| {
                e["key"] = json!(format!("p{n}"));
                // A refused entry takes no place.
                if n == 0 {
                    e["prompt"] = json!("");
                }
            })
        })
        .collect();
    let checked = check_list(&list, &any_agent);
    assert_eq!(
        checked.iter().filter(|r| r.is_ok()).count(),
        MAX_AUTOMATIONS
    );
    assert_eq!(checked[0].as_ref().unwrap_err().name(), "prompt");
    assert_eq!(
        checked[MAX_AUTOMATIONS].as_ref().map(|a| a.key.as_str()),
        Ok("p100")
    );
    assert_eq!(
        checked[MAX_AUTOMATIONS + 1],
        Err(AutomationRefusal::TooMany)
    );
}

#[test]
fn the_hash_is_stable_and_canonical() {
    let a = automation();
    let hash = a.hash();
    assert_eq!(hash.len(), 64);
    assert!(
        hash.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert_eq!(hash, automation().hash());
    // The SHA-256 of the six fields, keys sorted, no space: a setting's approval hash.
    let canonical: Value = serde_json::from_str(
        r#"{"trigger":{"kind":"daily","at":"07:30"},"effort":"low","model":"balanced",
            "provider":"anthropic","agent":"assistant",
            "prompt":"Give me a recap of the financial news of the last 24 hours."}"#,
    )
    .unwrap();
    assert_eq!(hash, value_hash(&canonical));
    // Pinned: the SHA-256 of those bytes, sorted and compact, as computed elsewhere, so a change
    // of how the JSON is written (spaces, order) can never pass unnoticed: every approval
    // stored would stop matching its unchanged definition.
    // `{"agent":"assistant","effort":"low","model":"balanced","prompt":"Give me a recap of the
    // financial news of the last 24 hours.","provider":"anthropic","trigger":{"at":"07:30",
    // "kind":"daily"}}`
    assert_eq!(
        hash,
        "5f5ff3b5a18c7421751c21f5940ab6629bc6c9172d808d04e362d2196eda4317"
    );
    // Whatever the order the file wrote the fields in, and whatever the key and title.
    let reordered: Automation = serde_json::from_str(
        r#"{"trigger":{"at":"07:30","kind":"daily"},"effort":"low","model":"balanced",
            "provider":"anthropic","agent":"assistant","title":"Renamed","key":"other",
            "prompt":"Give me a recap of the financial news of the last 24 hours."}"#,
    )
    .unwrap();
    assert_eq!(reordered.hash(), hash);
}

#[test]
fn any_field_that_decides_a_run_changes_the_hash() {
    let hash = automation().hash();
    let changes: [fn(&mut Automation); 9] = [
        |a| a.prompt.push('!'),
        |a| a.agent = "wiki.writer".into(),
        |a| a.provider = Some("openai".into()),
        |a| a.provider = None,
        |a| a.model = Some("best".into()),
        |a| a.model = None,
        |a| a.effort = Some(Effort::High),
        |a| a.effort = None,
        |a| a.trigger = Trigger::Daily { at: "07:31".into() },
    ];
    let mut seen = std::collections::BTreeSet::from([hash]);
    for (n, change) in changes.iter().enumerate() {
        let mut a = automation();
        change(&mut a);
        assert!(
            seen.insert(a.hash()),
            "change {n} gives a hash already seen"
        );
    }
    // A value moved from one field to another is another automation.
    let mut swapped = automation();
    (swapped.provider, swapped.model) = (swapped.model.clone(), swapped.provider.clone());
    assert!(seen.insert(swapped.hash()));
    for trigger in [Trigger::Manual, Trigger::Start, Trigger::Every { hours: 7 }] {
        let mut a = automation();
        a.trigger = trigger;
        assert!(seen.insert(a.hash()));
    }
}

fn run(n: u8, started: i64, end: Option<RunEnd>) -> AutomationRun {
    AutomationRun {
        automation: AutomationRef {
            workspace: WorkspaceSlug::parse("dev").unwrap(),
            plugin: PluginId::parse("dashboard").unwrap(),
            key: "p1".into(),
        },
        run: RunId::parse(&format!("r_{n:0>26}")).unwrap(),
        conversation: ConversationId::parse(&format!("c_{n:0>26}")).unwrap(),
        started_at: Timestamp(started),
        end,
    }
}

#[test]
fn the_state_is_approved_only_for_the_hash_approved_here() {
    let a = automation();
    let state = |approved: Option<&str>| AutomationState::of(&a, approved, &[], None, None);
    assert!(!state(None).approved);
    assert!(!state(Some("00")).approved);
    let approved = state(Some(&a.hash()));
    assert!(approved.approved);
    // Never run: only the key, the approval and the hash are written.
    assert_eq!(
        serde_json::to_value(&approved).unwrap(),
        json!({ "key": "p1", "approved": true, "hash": a.hash() })
    );
}

#[test]
fn the_state_tells_the_run_going_on_the_last_one_ended_and_a_skip() {
    let a = automation();
    let failed = RunEnd {
        at: Timestamp(150),
        ok: false,
        error: Some("Stopped".into()),
    };
    let runs = [run(2, 300, None), run(1, 100, Some(failed))];
    let schedule = AutomationSchedule {
        next_due: Some(Timestamp(900)),
        last_skipped: Some(Timestamp(400)),
    };
    let blocked = AutomationBlocked {
        reason: AutomationBlockedReason::UnknownAgent,
        name: Some("assistant".into()),
    };
    let state = AutomationState::of(&a, None, &runs, Some(&schedule), Some(blocked));
    assert_eq!(
        serde_json::to_value(&state).unwrap(),
        json!({
            "key": "p1", "approved": false, "hash": a.hash(),
            "running": { "startedAt": 300, "conversation": runs[0].conversation },
            "last": {
                "startedAt": 100, "endedAt": 150, "ok": false, "error": "Stopped",
                "conversation": runs[1].conversation
            },
            "blocked": { "reason": "unknownAgent", "name": "assistant" },
            "skipped": 400
        })
    );
    // The due time is told only for an approved automation that is not blocked.
    let hash = a.hash();
    let approved = |blocked: Option<AutomationBlocked>| {
        AutomationState::of(&a, Some(&hash), &runs, Some(&schedule), blocked).next_due
    };
    assert_eq!(approved(None), Some(Timestamp(900)));
    let gone = AutomationBlocked {
        reason: AutomationBlockedReason::UnknownAgent,
        name: Some("assistant".into()),
    };
    assert_eq!(approved(Some(gone)), None, "blocked: no due time");
    let unapproved = AutomationState::of(&a, None, &runs, Some(&schedule), None);
    assert_eq!(unapproved.next_due, None, "not approved: no due time");
    // A manual one is never due, whatever a schedule left from its earlier trigger says.
    let manual = Automation {
        trigger: Trigger::Manual,
        ..a.clone()
    };
    let kept = AutomationState::of(&manual, Some(&manual.hash()), &runs, Some(&schedule), None);
    assert_eq!(kept.next_due, None, "manual: no due time");
    // A run started since the skip: the skip is no longer the last thing that happened.
    let later = [run(3, 500, None)];
    let state = AutomationState::of(&a, None, &later, Some(&schedule), None);
    assert_eq!(state.skipped, None);
    assert_eq!(state.last, None);
}
