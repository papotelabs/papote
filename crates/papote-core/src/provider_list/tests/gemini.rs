use super::*;

#[test]
fn gemini_is_usable_found_and_signed_in_and_says_why_not() {
    assert!(gemini_ok().usable());
    assert_eq!(
        gemini_ok().line(),
        "gemini at C:\\g\\gemini.cmd, signed in (Google account)"
    );
    let signed_out = GeminiCheck {
        sign_in: None,
        ..gemini_ok()
    };
    assert!(!signed_out.usable());
    assert_eq!(
        signed_out.line(),
        "gemini at C:\\g\\gemini.cmd: not signed in"
    );
    assert_eq!(
        signed_out.problem_kind(),
        Some(ProviderProblem::NotSignedIn)
    );
    let none = GeminiCheck::default();
    assert_eq!(none.line(), "not found");
    assert_eq!(none.problem_kind(), Some(ProviderProblem::NotFound));
    assert_eq!(gemini_ok().problem_kind(), None);
    let d = Detection {
        gemini: signed_out,
        ..nothing()
    };
    assert_eq!(
        problem_of(&d, "gemini-cli"),
        Some(ProviderProblem::NotSignedIn)
    );
}

#[test]
fn gemini_comes_after_claude_and_before_the_demo() {
    let only_gemini = Detection {
        gemini: gemini_ok(),
        ..nothing()
    };
    let d = decide(None, None, &only_gemini, false);
    assert_eq!(d.default, Picked::GeminiCli);
    assert!(d.reason.starts_with("gemini at "));
    assert_eq!(d.offered, vec![Picked::GeminiCli]);
    let both = Detection {
        gemini: gemini_ok(),
        ..with_claude()
    };
    let d = decide(None, None, &both, true);
    assert_eq!(d.default, Picked::ClaudeCode);
    assert_eq!(
        d.offered,
        vec![Picked::ClaudeCode, Picked::GeminiCli, Picked::Demo]
    );
    let saved = decide(None, Some(Picked::GeminiCli), &both, false);
    assert_eq!(
        (saved.default, saved.reason.as_str()),
        (Picked::GeminiCli, SAVED_REASON)
    );
    let listed = view_of(&both, &saved, None);
    let first = &listed.providers[0];
    assert_eq!((first.id.as_str(), first.is_default), ("gemini-cli", true));
    assert_eq!(first.state, ProviderState::Available);
    assert_eq!(first.problem, None);
}
