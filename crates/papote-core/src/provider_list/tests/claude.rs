use super::*;

fn with_claude_check(claude: ClaudeCheck) -> Detection {
    Detection {
        claude,
        ..nothing()
    }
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
