//! Ollama: available when `127.0.0.1:11434` answered with at least one model, last in the
//! default's order before the demo, and a plain not-configured row (not an error) otherwise.

use super::*;

fn answered(models: &[&str]) -> Detection {
    Detection {
        ollama: Some(models.iter().map(|m| (*m).to_owned()).collect()),
        ..Detection::default()
    }
}

fn listing(d: &Detection, saved: Option<&str>) -> ProvidersView {
    let decision = decide(None, saved.and_then(Picked::parse), d, false);
    view(&Listing {
        detection: d,
        decision: &decision,
        options: &[],
        detected_at: None,
        force: None,
        saved,
    })
}

fn ollama_row(view: &ProvidersView) -> &ProviderStatus {
    let found = view.providers.iter().find(|p| p.id == "ollama");
    assert!(found.is_some(), "no ollama row");
    found.unwrap_or(&view.providers[0])
}

#[test]
fn ollama_is_available_when_it_answered_with_a_model() {
    let d = answered(&["llama3.3:70b", "qwen3-coder:30b"]);
    assert!(can_be_default(Picked::Ollama, &d, false));
    let listed = listing(&d, None);
    let row = ollama_row(&listed);
    assert_eq!(row.state, ProviderState::Available);
    assert_eq!(row.kind, ProviderKind::Api);
    assert_eq!(row.label, "Ollama");
    assert_eq!(row.problem, None);
    assert_eq!(row.detail, "127.0.0.1:11434 answered; 2 models pulled");
    // Nothing else is usable: Ollama is the default, ahead of the demo.
    assert!(row.is_default);
    assert_eq!(listed.providers[0].id, "ollama");
}

#[test]
fn ollama_comes_after_the_keyed_providers_in_the_default_order() {
    let d = Detection {
        mammouth: KeyedCheck {
            key: KeyFound::Env,
            ..KeyedCheck::default()
        },
        ..answered(&["llama3.3:70b"])
    };
    let decision = decide(None, None, &d, false);
    assert_eq!(decision.default, Picked::Mammouth);
    assert_eq!(decision.offered, [Picked::Mammouth, Picked::Ollama]);
    let saved = decide(None, Some(Picked::Ollama), &d, false);
    assert_eq!(
        (saved.default, saved.reason.as_str()),
        (Picked::Ollama, SAVED_REASON)
    );
}

#[test]
fn ollama_that_does_not_answer_or_holds_no_model_is_unavailable_in_plain_words() {
    use ProviderProblem::{NoModel, NotFound};
    for (d, says, problem) in [
        (Detection::default(), "Ollama is not running", NotFound),
        (
            answered(&[]),
            "127.0.0.1:11434 answered, but no model is pulled yet",
            NoModel,
        ),
    ] {
        assert!(!can_be_default(Picked::Ollama, &d, false));
        let decision = decide(None, None, &d, false);
        assert_eq!(decision.default, Picked::Demo);
        assert!(!decision.offered.contains(&Picked::Ollama));
        let listed = listing(&d, Some("ollama"));
        let row = ollama_row(&listed);
        assert_eq!(row.state, ProviderState::NotConfigured);
        assert_eq!(row.problem, Some(problem), "{says}");
        assert!(row.detail.contains(says), "{}", row.detail);
        assert!(!row.is_default && row.models.is_empty());
    }
}
