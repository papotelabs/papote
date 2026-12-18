//! Papote's default tier models, the person's choices over them, and the nearest-tier fallback.

use super::*;
use crate::choice::ProviderKind;

fn provider(id: &str, models: &[&str]) -> ProviderOption {
    ProviderOption {
        id: id.into(),
        label: id.into(),
        kind: ProviderKind::Api,
        reason: None,
        default_model: models[0].into(),
        models: models
            .iter()
            .map(|m| ModelOption::unnamed(*m, true))
            .collect(),
        tier_defaults: Default::default(),
    }
}

fn saved(provider: &str, tier: Tier, model: &str) -> SavedTier {
    SavedTier {
        provider: provider.into(),
        tier,
        model: model.into(),
    }
}

#[test]
fn with_tier_replaces_or_removes_one_choice_and_keeps_the_others() {
    let before = [
        saved("a", Tier::Best, "a-big"),
        saved("a", Tier::Fast, "a-small"),
        saved("gone", Tier::Best, "g-big"),
    ];
    let set = with_tier(&before, "a", Tier::Best, Some("a-huge"));
    assert_eq!(
        set,
        [
            saved("a", Tier::Fast, "a-small"),
            saved("gone", Tier::Best, "g-big"),
            saved("a", Tier::Best, "a-huge"),
        ]
    );
    let cleared = with_tier(&before, "gone", Tier::Best, None);
    assert_eq!(cleared, before[..2]);
    assert_eq!(with_tier(&before, "a", Tier::Balanced, None), before);
}

#[test]
fn openai_ids_map_mini_to_fast_max_to_best_and_plain_codex_to_balanced() {
    let codex = provider(
        "codex",
        &[
            "default",
            "gpt-5.3-codex",
            "gpt-5.2-codex",
            "gpt-5.1-codex-max",
            "gpt-5.2",
            "gpt-5.1-codex-mini",
        ],
    );
    let tier = |t| suggested_model(&codex.models, t);
    assert_eq!(tier(Tier::Fast).as_deref(), Some("gpt-5.1-codex-mini"));
    assert_eq!(tier(Tier::Balanced).as_deref(), Some("gpt-5.3-codex"));
    assert_eq!(tier(Tier::Best).as_deref(), Some("gpt-5.1-codex-max"));
    assert_eq!(tier_of("gpt-5.2"), None);
    assert_eq!(tier_of("claude-opus-5-5"), Some(Tier::Best));
}

#[test]
fn the_defaults_pick_each_family_by_name_newest_first() {
    let models = provider(
        "anthropic",
        &[
            "claude-opus-4-20250514",
            "claude-opus-4-1-20250805",
            "claude-sonnet-4-5",
            "claude-sonnet-5-5",
            "claude-3-5-haiku-20241022",
            "claude-haiku-4-5-20251001",
            "claude-fable-5-2",
        ],
    )
    .models;
    assert_eq!(
        suggested_model(&models, Tier::Best).as_deref(),
        Some("claude-opus-4-1-20250805"),
        "4.1 is newer than 4, whatever the dates"
    );
    assert_eq!(
        suggested_model(&models, Tier::Balanced).as_deref(),
        Some("claude-sonnet-5-5")
    );
    assert_eq!(
        suggested_model(&models, Tier::Fast).as_deref(),
        Some("claude-haiku-4-5-20251001")
    );
}

#[test]
fn claude_codes_aliases_map_and_ollama_has_no_default() {
    let cc = provider("claude-code", &["default", "opus", "sonnet", "haiku"]).models;
    assert_eq!(suggested_model(&cc, Tier::Fast).as_deref(), Some("haiku"));
    assert_eq!(
        suggested_model(&cc, Tier::Balanced).as_deref(),
        Some("sonnet")
    );
    assert_eq!(suggested_model(&cc, Tier::Best).as_deref(), Some("opus"));
    let ollama = provider("ollama", &["llama3.3:70b", "qwen3-coder:30b"]).models;
    for tier in Tier::ALL {
        assert_eq!(suggested_model(&ollama, tier), None);
    }
    // A word inside another is not the family: "magnum-opus-x" would be, "opusx" is not.
    let near = provider("x", &["opusx", "sonnets"]).models;
    assert_eq!(suggested_model(&near, Tier::Best), None);
    assert_eq!(suggested_model(&near, Tier::Balanced), None);
}

#[test]
fn a_provider_named_default_wins_while_offered_then_the_family_names_apply() {
    let mut mistral = provider(
        "mistral",
        &["mistral-small-latest", "mistral-medium-latest", "codestral"],
    );
    mistral.tier_defaults = [
        (Tier::Fast, "mistral-small-latest".to_owned()),
        (Tier::Balanced, "mistral-medium-latest".to_owned()),
        (Tier::Best, "mistral-large-latest".to_owned()),
    ]
    .into();
    assert_eq!(
        provider_default(&mistral, Tier::Fast).as_deref(),
        Some("mistral-small-latest")
    );
    // Not offered (the listing lacked it): no default, the nearest mapped tier stands in.
    assert_eq!(provider_default(&mistral, Tier::Best), None);
    let map = ProviderTierMap::new(&mistral, &[]);
    assert_eq!(
        map.resolve(Tier::Best),
        Some((Tier::Balanced, "mistral-medium-latest"))
    );
    let view = tiers_view(&[mistral], &[]);
    assert_eq!(
        view.providers[0].tiers[1].suggested.as_deref(),
        Some("mistral-medium-latest")
    );
    // A provider naming none keeps the family names.
    let mut named = provider("mammouth", &["claude-haiku-5-5", "claude-opus-5-5"]);
    assert_eq!(
        provider_default(&named, Tier::Best).as_deref(),
        Some("claude-opus-5-5")
    );
    named.tier_defaults = [(Tier::Best, "gone".to_owned())].into();
    assert_eq!(
        provider_default(&named, Tier::Best).as_deref(),
        Some("claude-opus-5-5")
    );
}

#[test]
fn gemini_maps_flash_lite_flash_and_pro_newest_first() {
    let gemini = provider(
        "gemini-cli",
        &[
            "default",
            "gemini-2.5-flash-lite",
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-3-flash-preview",
            "gemini-3-pro-preview",
        ],
    )
    .models;
    assert_eq!(
        suggested_model(&gemini, Tier::Fast).as_deref(),
        Some("gemini-2.5-flash-lite"),
        "flash-lite names both flash and lite: the cheaper tier wins"
    );
    assert_eq!(
        suggested_model(&gemini, Tier::Balanced).as_deref(),
        Some("gemini-3-flash-preview")
    );
    assert_eq!(
        suggested_model(&gemini, Tier::Best).as_deref(),
        Some("gemini-3-pro-preview")
    );
    // A word inside another is not the family: "prod" and "flashy" are not.
    let near = provider("x", &["prod-model", "flashy"]).models;
    assert_eq!(suggested_model(&near, Tier::Best), None);
    assert_eq!(suggested_model(&near, Tier::Balanced), None);
}

#[test]
fn a_saved_choice_wins_while_offered_and_the_default_returns_when_it_is_not() {
    let p = provider("anthropic", &["claude-opus-5-5", "claude-sonnet-5-5"]);
    let map = ProviderTierMap::new(&p, &[saved("anthropic", Tier::Best, "claude-sonnet-5-5")]);
    assert_eq!(map.mapped(Tier::Best), Some("claude-sonnet-5-5"));
    let gone = ProviderTierMap::new(&p, &[saved("anthropic", Tier::Best, "claude-opus-3")]);
    assert_eq!(gone.mapped(Tier::Best), Some("claude-opus-5-5"));
    let other = ProviderTierMap::new(&p, &[saved("ollama", Tier::Best, "claude-sonnet-5-5")]);
    assert_eq!(other.mapped(Tier::Best), Some("claude-opus-5-5"));
}

#[test]
fn an_unmapped_tier_uses_the_one_above_then_the_one_below() {
    let only_best = ProviderTierMap::new(&provider("p", &["opus"]), &[]);
    assert_eq!(only_best.resolve(Tier::Fast), Some((Tier::Best, "opus")));
    let fast_and_best = ProviderTierMap::new(&provider("p", &["haiku", "opus"]), &[]);
    assert_eq!(
        fast_and_best.resolve(Tier::Balanced),
        Some((Tier::Best, "opus"))
    );
    let fast_and_balanced = ProviderTierMap::new(&provider("p", &["haiku", "sonnet"]), &[]);
    assert_eq!(
        fast_and_balanced.resolve(Tier::Best),
        Some((Tier::Balanced, "sonnet"))
    );
    let only_fast = ProviderTierMap::new(&provider("p", &["haiku"]), &[]);
    assert_eq!(only_fast.resolve(Tier::Best), Some((Tier::Fast, "haiku")));
    let none = ProviderTierMap::new(&provider("ollama", &["llama3.3:70b"]), &[]);
    assert_eq!(none.resolve(Tier::Balanced), None);
    assert_eq!(
        TierTable::default().provider("gone").resolve(Tier::Fast),
        None
    );
}

#[test]
fn the_view_flags_the_gaps_and_keeps_a_choice_no_longer_offered() {
    let view = tiers_view(
        &[
            provider("anthropic", &["claude-opus-5-5", "claude-sonnet-5-5"]),
            provider("ollama", &["llama3.3:70b"]),
        ],
        &[
            saved("anthropic", Tier::Balanced, "claude-gone"),
            saved("ollama", Tier::Fast, "llama3.3:70b"),
        ],
    );
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "providers": [
            { "provider": "anthropic", "label": "anthropic", "noneMapped": false, "tiers": [
                { "tier": "fast", "model": null, "saved": null, "suggested": null,
                  "standsIn": "balanced" },
                { "tier": "balanced", "model": "claude-sonnet-5-5", "saved": "claude-gone",
                  "suggested": "claude-sonnet-5-5", "standsIn": null },
                { "tier": "best", "model": "claude-opus-5-5", "saved": null,
                  "suggested": "claude-opus-5-5", "standsIn": null },
            ]},
            { "provider": "ollama", "label": "ollama", "noneMapped": false, "tiers": [
                { "tier": "fast", "model": "llama3.3:70b", "saved": "llama3.3:70b",
                  "suggested": null, "standsIn": null },
                { "tier": "balanced", "model": null, "saved": null, "suggested": null,
                  "standsIn": "fast" },
                { "tier": "best", "model": null, "saved": null, "suggested": null,
                  "standsIn": "fast" },
            ]},
        ]})
    );
    let empty = tiers_view(&[provider("demo", &["demo"])], &[]);
    assert!(empty.providers[0].none_mapped);
    assert!(
        empty.providers[0]
            .tiers
            .iter()
            .all(|t| t.stands_in.is_none())
    );
}

#[test]
fn a_tier_choice_is_checked_against_the_offered_providers() {
    let offered = [provider("anthropic", &["claude-opus-5-5"])];
    assert_eq!(
        check_tier(&offered, "anthropic", Some("claude-opus-5-5")),
        Ok(())
    );
    assert_eq!(check_tier(&offered, "anthropic", None), Ok(()));
    assert_eq!(
        check_tier(&offered, "gone", None),
        Ok(()),
        "clearing is always allowed"
    );
    assert_eq!(
        check_tier(&offered, "ollama", Some("llama")),
        Err(TierError::UnknownProvider("ollama".into()))
    );
    assert_eq!(
        check_tier(&offered, "anthropic", Some("gpt")),
        Err(TierError::UnknownModel {
            provider: "anthropic".into(),
            model: "gpt".into(),
        })
    );
    assert_eq!(Tier::parse("best"), Some(Tier::Best));
    assert_eq!(Tier::parse("opus"), None);
}
