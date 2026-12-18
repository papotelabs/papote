use super::*;
use crate::choice::{ModelOption, ProviderKind, ProviderOption};
use std::path::PathBuf;

fn claude_ok() -> ClaudeCheck {
    ClaudeCheck {
        path: Some(PathBuf::from("C:\\c\\claude.exe")),
        version: Some("2.1.319".into()),
        sign_in: Some("claude.ai".into()),
        problem: None,
        ..ClaudeCheck::default()
    }
}

fn nothing() -> Detection {
    Detection {
        claude: ClaudeCheck::not_found(),
        gemini: GeminiCheck::default(),
        anthropic_key: ApiKeyFound::Missing,
        openai_key: false,
        ollama: None,
        codex: CodexCheck::default(),
    }
}

fn codex_ok() -> CodexCheck {
    CodexCheck {
        path: Some(PathBuf::from("C:\\x\\codex.exe")),
        version: Some("0.98.0".into()),
        sign_in: Some("ChatGPT".into()),
        failure: None,
    }
}

fn with_claude() -> Detection {
    Detection {
        claude: claude_ok(),
        ..nothing()
    }
}

fn with_key_and_claude() -> Detection {
    Detection {
        anthropic_key: ApiKeyFound::Env,
        ..with_claude()
    }
}

fn force(provider: Picked, by: ForcedBy) -> Force {
    Force {
        provider,
        by,
        reason: None,
    }
}

#[test]
fn the_claude_line_names_the_path_whenever_claude_was_found() {
    assert!(claude_ok().usable());
    assert_eq!(
        claude_ok().line(),
        "claude 2.1.319 at C:\\c\\claude.exe, signed in (claude.ai)"
    );
    let signed_out = ClaudeCheck {
        sign_in: None,
        problem: Some(ClaudeProblem::NotSignedIn),
        ..claude_ok()
    };
    assert!(!signed_out.usable());
    assert_eq!(
        signed_out.line(),
        "claude 2.1.319 at C:\\c\\claude.exe: not signed in"
    );
    let silent = ClaudeCheck {
        version: None,
        sign_in: None,
        problem: Some(ClaudeProblem::CheckFailed("--version timed out".into())),
        ..claude_ok()
    };
    assert_eq!(silent.line(), "C:\\c\\claude.exe: --version timed out");
    assert_eq!(ClaudeCheck::not_found().line(), "not found");
    assert!(!ClaudeCheck::not_found().usable());
}

#[test]
fn a_force_wins_over_everything_with_no_availability_check() {
    let forced = force(Picked::ClaudeCode, ForcedBy::PapoteProvider);
    let d = decide(Some(&forced), Some(Picked::Anthropic), &nothing(), false);
    assert_eq!(d.default, Picked::ClaudeCode);
    assert_eq!(d.reason, "PAPOTE_PROVIDER=claude-code");
    assert_eq!(d.offered, vec![Picked::ClaudeCode]);
    let flag = force(Picked::Demo, ForcedBy::ProviderFlag);
    assert_eq!(
        decide(Some(&flag), None, &with_key_and_claude(), false).reason,
        "--provider demo"
    );
    let told = Force {
        reason: Some("the app said so".into()),
        ..flag
    };
    assert_eq!(
        decide(Some(&told), None, &nothing(), false).reason,
        "the app said so"
    );
}

#[test]
fn the_saved_default_wins_when_it_is_available_now() {
    let d = decide(
        None,
        Some(Picked::ClaudeCode),
        &with_key_and_claude(),
        false,
    );
    assert_eq!(d.default, Picked::ClaudeCode);
    assert_eq!(d.reason, SAVED_REASON);
    assert_eq!(d.offered, vec![Picked::ClaudeCode, Picked::Anthropic]);
    // Not available: the usual order, the saved default kept for later.
    let d = decide(None, Some(Picked::Anthropic), &with_claude(), false);
    assert_eq!(d.default, Picked::ClaudeCode);
    assert!(d.reason.starts_with("claude 2.1.319 at "));
    // The demo can be the saved default only where it is offered: a debug build.
    assert_eq!(
        decide(None, Some(Picked::Demo), &with_claude(), true).default,
        Picked::Demo
    );
    assert_eq!(
        decide(None, Some(Picked::Demo), &with_claude(), false).default,
        Picked::ClaudeCode
    );
}

#[test]
fn then_the_key_then_claude_then_the_demo() {
    let d = decide(None, None, &with_key_and_claude(), false);
    assert_eq!(
        (d.default, d.reason.as_str()),
        (Picked::Anthropic, "ANTHROPIC_API_KEY is set")
    );
    assert_eq!(d.offered, vec![Picked::Anthropic, Picked::ClaudeCode]);
    assert_eq!(
        decide(None, None, &with_claude(), false).default,
        Picked::ClaudeCode
    );
    let d = decide(None, None, &nothing(), false);
    assert_eq!(d.default, Picked::Demo);
    assert_eq!(
        d.reason,
        "no Anthropic API key, no usable claude (not found), no usable codex (not found) and no usable gemini (not found)"
    );
    assert_eq!(
        decide(None, None, &with_claude(), true).offered,
        vec![Picked::ClaudeCode, Picked::Demo],
        "a debug build offers the demo too"
    );
}

#[test]
fn a_usable_codex_comes_after_claude_and_before_the_demo() {
    let codex = Detection {
        codex: codex_ok(),
        ..nothing()
    };
    let d = decide(None, None, &codex, false);
    assert_eq!(d.default, Picked::Codex);
    assert_eq!(
        d.reason,
        "codex 0.98.0 at C:\\x\\codex.exe, signed in (ChatGPT)"
    );
    assert_eq!(d.offered, vec![Picked::Codex]);
    let both = Detection {
        codex: codex_ok(),
        ..with_claude()
    };
    let d = decide(None, None, &both, false);
    assert_eq!(d.default, Picked::ClaudeCode);
    assert_eq!(d.offered, vec![Picked::ClaudeCode, Picked::Codex]);
    assert_eq!(
        decide(None, Some(Picked::Codex), &both, false).default,
        Picked::Codex,
        "the saved default wins when usable"
    );
    let signed_out = Detection {
        codex: CodexCheck {
            sign_in: None,
            ..codex_ok()
        },
        ..nothing()
    };
    assert!(!can_be_default(Picked::Codex, &signed_out, false));
    assert_eq!(decide(None, None, &signed_out, false).default, Picked::Demo);
}

#[test]
fn a_stored_key_counts_as_the_variable_does_and_a_locked_store_does_not() {
    let stored = Detection {
        anthropic_key: ApiKeyFound::Stored,
        ..with_claude()
    };
    let d = decide(None, None, &stored, false);
    assert_eq!(
        (d.default, d.reason.as_str()),
        (Picked::Anthropic, "an Anthropic API key is saved in Papote")
    );
    let row = |found: ApiKeyFound| {
        let det = Detection {
            anthropic_key: found,
            ..nothing()
        };
        let listed = view_of(&det, &decide(None, None, &det, false), None);
        let row = listed.providers.into_iter().find(|p| p.id == "anthropic");
        row.map(|r| (r.state, r.detail, r.problem))
    };
    assert_eq!(
        row(ApiKeyFound::Stored),
        Some((
            ProviderState::Available,
            "an API key is saved in Papote's secret store (not checked)".into(),
            None
        ))
    );
    assert_eq!(
        row(ApiKeyFound::Locked),
        Some((
            ProviderState::NotConfigured,
            "the secret store is locked and ANTHROPIC_API_KEY is not set".into(),
            Some(ProviderProblem::NoKey)
        ))
    );
    assert!(!ApiKeyFound::Locked.is_set() && !ApiKeyFound::Missing.is_set());
}

#[test]
fn only_an_available_provider_can_be_made_the_default() {
    let d = with_claude();
    assert!(can_be_default(Picked::ClaudeCode, &d, false));
    assert!(!can_be_default(Picked::Anthropic, &d, false));
    assert!(!can_be_default(Picked::Demo, &d, false));
    assert!(can_be_default(Picked::Demo, &d, true));
}

fn option(id: &str) -> ProviderOption {
    ProviderOption {
        id: id.into(),
        label: id.into(),
        kind: ProviderKind::Api,
        reason: None,
        default_model: "m".into(),
        models: vec![ModelOption::unnamed("m".to_owned(), false)],
    }
}

fn view_of(d: &Detection, decision: &Decision, force: Option<&Force>) -> ProvidersView {
    view(&Listing {
        detection: d,
        decision,
        options: &[],
        detected_at: None,
        force,
        saved: None,
    })
}

#[test]
fn the_rows_put_the_default_first_and_unsupported_ones_only_when_detected() {
    let found = Detection {
        openai_key: true,
        ollama: Some(vec!["llama3.3:70b".into()]),
        codex: CodexCheck {
            sign_in: None,
            ..codex_ok()
        },
        ..with_claude()
    };
    let decision = decide(None, None, &found, false);
    let listed = view(&Listing {
        detection: &found,
        decision: &decision,
        options: &[option("claude-code")],
        detected_at: Some(Timestamp(7)),
        force: None,
        saved: Some("anthropic"),
    });
    let ids: Vec<_> = listed.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "claude-code",
            "anthropic",
            "codex",
            "gemini-cli",
            "openai",
            "ollama"
        ]
    );
    let states: Vec<_> = listed.providers.iter().map(|p| p.state).collect();
    assert_eq!(
        states,
        [
            ProviderState::Available,
            ProviderState::NotConfigured,
            ProviderState::NotConfigured,
            ProviderState::NotConfigured,
            ProviderState::NotSupportedYet,
            ProviderState::NotSupportedYet,
        ]
    );
    let cc = &listed.providers[0];
    assert!(cc.is_default);
    assert_eq!(cc.kind, ProviderKind::OutsideAgent);
    assert_eq!(cc.models.len(), 1, "the chip's models");
    assert!(
        cc.default_reason
            .as_deref()
            .is_some_and(|r| r.starts_with("claude 2.1.319"))
    );
    let anthropic = &listed.providers[1];
    assert_eq!(
        anthropic.detail,
        "no API key saved in Papote and ANTHROPIC_API_KEY is not set"
    );
    assert!(anthropic.models.is_empty() && !anthropic.is_default);
    assert_eq!(anthropic.default_reason, None);
    let codex = &listed.providers[2];
    assert_eq!(
        codex.detail,
        "codex 0.98.0 at C:\\x\\codex.exe: not signed in"
    );
    assert_eq!(
        (codex.label.as_str(), codex.kind),
        ("Codex CLI", ProviderKind::OutsideAgent)
    );
    assert_eq!(codex.problem, Some(ProviderProblem::NotSignedIn));
    let gemini = &listed.providers[3];
    assert_eq!(gemini.detail, "not found");
    assert_eq!(gemini.kind, ProviderKind::OutsideAgent);
    assert_eq!(gemini.label, "Gemini CLI");
    assert_eq!(gemini.problem, Some(ProviderProblem::NotFound));
    assert_eq!(
        listed.providers[4].detail,
        "OPENAI_API_KEY is set (not checked)"
    );
    assert_eq!(listed.providers[5].detected_models, ["llama3.3:70b"]);
    assert_eq!(listed.providers[5].detail, "127.0.0.1:11434 answered");
    assert_eq!(listed.detected_at, Some(Timestamp(7)));
    assert_eq!(listed.saved_default.as_deref(), Some("anthropic"));
    assert_eq!(listed.forced_by, None);

    let none = nothing();
    let demo = decide(None, None, &none, false);
    let listed = view_of(
        &none,
        &demo,
        Some(&force(Picked::Demo, ForcedBy::ProviderFlag)),
    );
    let ids: Vec<_> = listed.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        ["demo", "anthropic", "claude-code", "codex", "gemini-cli"],
        "the demo is listed when offered"
    );
    assert_eq!(listed.providers[3].problem, Some(ProviderProblem::NotFound));
    assert_eq!(listed.providers[4].problem, Some(ProviderProblem::NotFound));
    assert_eq!(listed.providers[2].detail, "not found");
    assert_eq!(listed.forced_by, Some(ForcedBy::ProviderFlag));
}

#[test]
fn the_view_speaks_the_shells_words_and_never_a_key() {
    let d = Detection {
        anthropic_key: ApiKeyFound::Env,
        ..nothing()
    };
    let decision = decide(None, None, &d, false);
    let json = serde_json::to_value(view_of(
        &d,
        &decision,
        Some(&force(Picked::Anthropic, ForcedBy::PapoteProvider)),
    ))
    .unwrap_or_default();
    assert_eq!(json["forcedBy"], "PAPOTE_PROVIDER");
    assert_eq!(json["providers"][0]["state"], "available");
    assert_eq!(
        json["providers"][0]["detail"],
        "ANTHROPIC_API_KEY is set (not checked)"
    );
    assert_eq!(json["providers"][1]["state"], "not-configured");
    assert_eq!(json["providers"][0]["isDefault"], true);
    assert!(json["providers"][0].get("detectedModels").is_some());
    assert_eq!(json["detectedAt"], serde_json::Value::Null);
}

/// The `problem` of the row `id` in the automatic view of `d`.
fn problem_of(d: &Detection, id: &str) -> Option<ProviderProblem> {
    let decision = decide(None, None, d, false);
    let listed = view_of(d, &decision, None);
    listed
        .providers
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.problem)
}

fn with_claude_check(claude: ClaudeCheck) -> Detection {
    Detection {
        claude,
        ..nothing()
    }
}

#[test]
fn an_available_row_has_no_problem() {
    let d = Detection {
        codex: codex_ok(),
        gemini: gemini_ok(),
        ..with_key_and_claude()
    };
    let listed = view_of(&d, &decide(None, None, &d, true), None);
    assert!(listed.providers.iter().all(|p| p.problem.is_none()));
    assert_eq!(listed.providers.last().map(|p| p.id.as_str()), Some("demo"));
}

#[test]
fn each_reason_claude_or_the_key_is_not_usable_has_its_problem() {
    assert_eq!(
        problem_of(&nothing(), "claude-code"),
        Some(ProviderProblem::NotFound)
    );
    assert_eq!(
        problem_of(&nothing(), "anthropic"),
        Some(ProviderProblem::NoKey)
    );
    let too_old = ClaudeCheck {
        version: Some("2.1.200".into()),
        sign_in: None,
        problem: Some(ClaudeProblem::TooOld {
            minimum: "2.1.319".into(),
        }),
        ..claude_ok()
    };
    assert_eq!(
        too_old.line(),
        "claude 2.1.200 at C:\\c\\claude.exe: is older than 2.1.319"
    );
    let signed_out = ClaudeCheck {
        sign_in: None,
        problem: Some(ClaudeProblem::NotSignedIn),
        ..claude_ok()
    };
    let silent = ClaudeCheck {
        version: None,
        sign_in: None,
        problem: Some(ClaudeProblem::CheckFailed("--version timed out".into())),
        ..claude_ok()
    };
    let auth_failed = ClaudeCheck {
        sign_in: None,
        problem: Some(ClaudeProblem::CheckFailed("auth status timed out".into())),
        ..claude_ok()
    };
    for (check, expected) in [
        (too_old, ProviderProblem::TooOld),
        (signed_out, ProviderProblem::NotSignedIn),
        (silent, ProviderProblem::CheckFailed),
        (auth_failed, ProviderProblem::CheckFailed),
    ] {
        let d = with_claude_check(check);
        assert_eq!(problem_of(&d, "claude-code"), Some(expected));
    }
}

#[test]
fn a_forced_row_that_cannot_run_still_says_why() {
    let none = nothing();
    let forced = force(Picked::Anthropic, ForcedBy::PapoteProvider);
    let decision = decide(Some(&forced), None, &none, false);
    let listed = view_of(&none, &decision, Some(&forced));
    let first = &listed.providers[0];
    assert_eq!((first.id.as_str(), first.is_default), ("anthropic", true));
    assert_eq!(first.state, ProviderState::NotConfigured);
    assert_eq!(first.problem, Some(ProviderProblem::NoKey));
}

#[test]
fn the_unsupported_rows_have_no_problem_and_the_wire_is_kebab_case() {
    let d = Detection {
        openai_key: true,
        ollama: Some(Vec::new()),
        ..nothing()
    };
    let listed = view_of(&d, &decide(None, None, &d, false), None);
    for row in &listed.providers {
        if row.state == ProviderState::NotSupportedYet {
            assert_eq!(row.problem, None, "{}", row.id);
        }
    }
    let wire = |p: ProviderProblem| serde_json::to_value(p).unwrap_or_default();
    assert_eq!(wire(ProviderProblem::NotFound), "not-found");
    assert_eq!(wire(ProviderProblem::TooOld), "too-old");
    assert_eq!(wire(ProviderProblem::NotSignedIn), "not-signed-in");
    assert_eq!(wire(ProviderProblem::CheckFailed), "check-failed");
    assert_eq!(wire(ProviderProblem::NoKey), "no-key");
    let json = serde_json::to_value(&listed).unwrap_or_default();
    assert_eq!(json["providers"][0]["id"], "demo");
    assert_eq!(json["providers"][0]["problem"], serde_json::Value::Null);
    assert_eq!(json["providers"][1]["problem"], "no-key");
}
fn gemini_ok() -> GeminiCheck {
    GeminiCheck {
        path: Some(PathBuf::from("C:\\g\\gemini.cmd")),
        sign_in: Some("Google account".into()),
    }
}

mod gemini;
