//! OpenAI, Mistral and Mammouth: a key in the environment or in their plugin's secret makes them
//! available, after Claude Code in the default's order, and their rows say where the key was
//! found and what their model list said.

use super::*;
use crate::choice::ModelOption;

fn keyed(key: KeyFound) -> KeyedCheck {
    KeyedCheck {
        key,
        ..KeyedCheck::default()
    }
}

fn with(mistral: KeyedCheck, mammouth: KeyedCheck) -> Detection {
    Detection {
        mistral,
        mammouth,
        ..Detection::default()
    }
}

fn row<'a>(view: &'a ProvidersView, id: &str) -> &'a ProviderStatus {
    let found = view.providers.iter().find(|p| p.id == id);
    assert!(found.is_some(), "no row {id}");
    found.unwrap_or(&view.providers[0])
}

fn listing(d: &Detection) -> ProvidersView {
    let decision = decide(None, None, d, false);
    view(&Listing {
        detection: d,
        decision: &decision,
        options: &[],
        detected_at: None,
        force: None,
        saved: None,
    })
}

#[test]
fn a_key_from_the_environment_or_the_secret_store_makes_it_available() {
    for (found, available, problem) in [
        (KeyFound::Env, true, None),
        (KeyFound::Secret, true, None),
        (KeyFound::None, false, Some(ProviderProblem::NoKey)),
        // Whether a key is saved is not known: a reason of its own, not `no-key`.
        (KeyFound::Locked, false, Some(ProviderProblem::Locked)),
    ] {
        assert_eq!(found.is_set(), available, "{found:?}");
        let d = with(keyed(found), keyed(found));
        assert_eq!(can_be_default(Picked::Mistral, &d, false), available);
        assert_eq!(can_be_default(Picked::Mammouth, &d, false), available);
        let state = if available {
            ProviderState::Available
        } else {
            ProviderState::NotConfigured
        };
        let listed = listing(&d);
        for id in ["mistral", "mammouth"] {
            let r = row(&listed, id);
            assert_eq!(r.state, state, "{id} {found:?}");
            assert_eq!(r.problem, problem, "{id} {found:?}");
            assert_eq!(r.kind, crate::choice::ProviderKind::Api);
        }
    }
}

#[test]
fn each_row_says_where_the_key_was_found_and_what_the_list_said() {
    let listed = vec![ModelOption::unnamed("mistral-small-latest", false); 2];
    let d = with(
        KeyedCheck {
            key: KeyFound::Env,
            listed: Some(listed),
            list_failed: None,
            key_refused: false,
        },
        KeyedCheck {
            key: KeyFound::Secret,
            listed: None,
            list_failed: Some("provider error: no answer in 10 s".into()),
            key_refused: false,
        },
    );
    let view = listing(&d);
    assert_eq!(
        row(&view, "mistral").detail,
        "MISTRAL_API_KEY is set; 2 models listed"
    );
    assert_eq!(row(&view, "mistral").label, "Mistral");
    assert_eq!(
        row(&view, "mammouth").detail,
        "the Mammouth plugin's API key is set; its model list failed: provider error: no answer in 10 s"
    );
    assert_eq!(
        (row(&view, "mammouth").state, row(&view, "mammouth").problem),
        (ProviderState::Available, None),
        "a listing that failed otherwise keeps the key usable"
    );
    assert_eq!(row(&view, "mammouth").label, "Mammouth");
    let unchecked = listing(&with(keyed(KeyFound::Env), keyed(KeyFound::Locked)));
    assert_eq!(
        row(&unchecked, "mistral").detail,
        "MISTRAL_API_KEY is set (not checked)"
    );
    assert_eq!(
        row(&unchecked, "mammouth").detail,
        "MAMMOUTH_API_KEY is not set and the secret store is locked"
    );
    assert_eq!(
        row(&unchecked, "mammouth").problem,
        Some(ProviderProblem::Locked)
    );
    let none = listing(&Detection::default());
    assert_eq!(
        row(&none, "mammouth").detail,
        "MAMMOUTH_API_KEY is not set, nor the Mammouth plugin's API key"
    );
}

#[test]
fn a_key_the_api_refused_is_not_usable_and_says_bad_key() {
    let refused = KeyedCheck {
        key: KeyFound::Env,
        listed: None,
        list_failed: Some("authentication failed: Unauthorized".into()),
        key_refused: true,
    };
    assert!(!refused.usable());
    let d = with(refused, keyed(KeyFound::Secret));
    assert!(!can_be_default(Picked::Mistral, &d, false));
    let decision = decide(None, None, &d, false);
    assert_eq!(decision.default, Picked::Mammouth, "Mistral is passed over");
    assert_eq!(decision.offered, [Picked::Mammouth]);
    // Saved as the default, it is skipped while its key is refused.
    let saved = decide(None, Some(Picked::Mistral), &d, false);
    assert_eq!(saved.default, Picked::Mammouth);
    let view = listing(&d);
    let mistral = row(&view, "mistral");
    assert_eq!(mistral.state, ProviderState::NotConfigured);
    assert_eq!(mistral.problem, Some(ProviderProblem::BadKey));
    assert_eq!(
        mistral.detail,
        "MISTRAL_API_KEY is set, but Mistral refused the key: authentication failed: Unauthorized"
    );
    assert_eq!(
        serde_json::to_value(ProviderProblem::BadKey).ok(),
        Some(serde_json::json!("bad-key"))
    );
}

#[test]
fn they_come_after_claude_code_mistral_before_mammouth() {
    let claude = Detection {
        claude: ClaudeCheck {
            path: Some("claude".into()),
            sign_in: Some("claude.ai".into()),
            ..ClaudeCheck::default()
        },
        ..with(keyed(KeyFound::Env), keyed(KeyFound::Env))
    };
    let d = decide(None, None, &claude, false);
    assert_eq!(d.default, Picked::ClaudeCode);
    assert_eq!(
        d.offered,
        [Picked::ClaudeCode, Picked::Mistral, Picked::Mammouth]
    );
    let both = with(keyed(KeyFound::Secret), keyed(KeyFound::Env));
    let d = decide(None, None, &both, false);
    assert_eq!(
        (d.default, d.reason.as_str()),
        (Picked::Mistral, "the Mistral plugin's API key is set")
    );
    let only_mammouth = with(keyed(KeyFound::Locked), keyed(KeyFound::Env));
    let d = decide(None, None, &only_mammouth, false);
    assert_eq!(
        (d.default, d.reason.as_str()),
        (Picked::Mammouth, "MAMMOUTH_API_KEY is set")
    );
    assert_eq!(d.offered, [Picked::Mammouth]);
    // The person's saved default wins while its key is there.
    let d = decide(None, Some(Picked::Mammouth), &both, false);
    assert_eq!(
        (d.default, d.reason.as_str()),
        (Picked::Mammouth, SAVED_REASON)
    );
}

#[test]
fn an_openai_key_comes_before_mistrals_and_its_row_says_where_it_was_found() {
    let d = Detection {
        openai: keyed(KeyFound::Secret),
        ..with(keyed(KeyFound::Env), keyed(KeyFound::Env))
    };
    let decision = decide(None, None, &d, false);
    assert_eq!(
        (decision.default, decision.reason.as_str()),
        (Picked::OpenAi, "the OpenAI plugin's API key is set")
    );
    assert_eq!(
        decision.offered,
        [Picked::OpenAi, Picked::Mistral, Picked::Mammouth]
    );
    let listed = listing(&d);
    let openai = row(&listed, "openai");
    assert_eq!(
        (openai.label.as_str(), openai.state, openai.is_default),
        ("OpenAI", ProviderState::Available, true)
    );
    assert_eq!(
        openai.detail,
        "the OpenAI plugin's API key is set (not checked)"
    );
    let refused = Detection {
        openai: KeyedCheck {
            key: KeyFound::Env,
            listed: None,
            list_failed: Some("authentication failed: Unauthorized".into()),
            key_refused: true,
        },
        ..Detection::default()
    };
    assert!(!can_be_default(Picked::OpenAi, &refused, false));
    let row_of = listing(&refused);
    assert_eq!(
        row(&row_of, "openai").problem,
        Some(ProviderProblem::BadKey)
    );
    assert_eq!(
        row(&listing(&Detection::default()), "openai").detail,
        "OPENAI_API_KEY is not set, nor the OpenAI plugin's API key"
    );
}

#[test]
fn the_rows_show_the_models_the_engine_offers() {
    let d = with(keyed(KeyFound::Env), KeyedCheck::default());
    let decision = decide(None, None, &d, false);
    let offered = crate::choice::ProviderOption {
        id: "mistral".into(),
        label: "Mistral".into(),
        kind: crate::choice::ProviderKind::Api,
        reason: None,
        default_model: "mistral-medium-latest".into(),
        models: vec![ModelOption::unnamed("mistral-medium-latest", false)],
        tier_defaults: Default::default(),
    };
    let view = view(&Listing {
        detection: &d,
        decision: &decision,
        options: &[offered],
        detected_at: None,
        force: None,
        saved: None,
    });
    let mistral = &view.providers[0];
    assert_eq!((mistral.id.as_str(), mistral.is_default), ("mistral", true));
    assert_eq!(mistral.models.len(), 1);
    assert!(row(&view, "mammouth").models.is_empty());
}
