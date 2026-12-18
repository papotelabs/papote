use super::*;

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
