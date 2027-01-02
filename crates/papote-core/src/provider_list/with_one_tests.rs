//! [`Detection::with_one`]: one provider's fresh check over the last whole Detect, every other
//! provider kept as it was.

use super::*;

/// A detection where every provider has something to tell apart from [`Detection::default`].
fn held() -> Detection {
    Detection {
        claude: ClaudeCheck {
            version: Some("2.1.400".into()),
            ..ClaudeCheck::default()
        },
        anthropic_key: ApiKeyFound::Env,
        anthropic_check: ApiKeyCheck::Accepted,
        ollama: Some(vec!["old:1b".into()]),
        openai: KeyedCheck {
            key: KeyFound::Env,
            ..KeyedCheck::default()
        },
        mistral: KeyedCheck {
            key: KeyFound::Secret,
            ..KeyedCheck::default()
        },
        ..Detection::default()
    }
}

#[test]
fn only_the_provider_checked_changes() {
    let fresh = Detection {
        ollama: Some(vec!["new:7b".into(), "old:1b".into()]),
        ..Detection::default()
    };
    let merged = held().with_one(Picked::Ollama, &fresh);
    assert_eq!(merged.ollama, fresh.ollama);
    // Everything else is the held detection's, though `fresh` holds defaults there.
    assert_eq!(
        Detection {
            ollama: held().ollama,
            ..merged
        },
        held()
    );
}

#[test]
fn each_provider_takes_its_own_fields_and_the_demo_none() {
    let fresh = Detection::default();
    for provider in Picked::ALL {
        let merged = held().with_one(provider, &fresh);
        let changed = merged != held();
        let has_fields = !matches!(
            provider,
            Picked::Demo | Picked::Codex | Picked::GeminiCli | Picked::Mammouth
        );
        // Those whose held check is the default already look unchanged; the others changed.
        assert_eq!(changed, has_fields, "{provider}");
    }
    let anthropic = held().with_one(Picked::Anthropic, &fresh);
    assert_eq!(
        (anthropic.anthropic_key, &anthropic.anthropic_check),
        (ApiKeyFound::Missing, &ApiKeyCheck::NotChecked)
    );
    assert_eq!(anthropic.mistral.key, KeyFound::Secret, "another kept");
}
