//! The order "conversation › agent default › launch default", over options written by hand.

use super::*;
use crate::agent_file::FileChoice;
use crate::choice::{ASSISTANT, AgentOption, ModelOption, ProviderKind, ProviderOption};
use crate::tiers::{SavedTier, TierTable, TierUse};
use serde_json::json;

fn options() -> ChoiceOptions {
    ChoiceOptions {
        agents: vec![AgentOption {
            name: ASSISTANT.into(),
            label: "Assistant".into(),
        }],
        providers: vec![
            ProviderOption {
                id: "anthropic".into(),
                label: "Anthropic".into(),
                kind: ProviderKind::Api,
                reason: None,
                default_model: "sonnet".into(),
                models: vec![
                    ModelOption::unnamed("sonnet", true),
                    ModelOption::unnamed("opus", true),
                ],
            },
            ProviderOption {
                id: "demo".into(),
                label: "Demo".into(),
                kind: ProviderKind::Api,
                reason: None,
                default_model: "demo".into(),
                models: vec![ModelOption::unnamed("demo", false)],
            },
        ],
    }
}

fn default(v: serde_json::Value) -> AgentDefault {
    serde_json::from_value(v).unwrap()
}

fn patch(v: serde_json::Value) -> ChoicePatch {
    serde_json::from_value(v).unwrap()
}

fn no_tiers() -> TierTable {
    TierTable::default()
}

fn exact(patch: ChoicePatch) -> FileChoice {
    FileChoice { patch, tier: None }
}

fn triple(c: &Choice) -> (&str, &str, Option<Effort>) {
    (c.provider.as_str(), c.model.as_str(), c.effort)
}

fn rd(o: &ChoiceOptions, file: &FileChoice, d: Option<&AgentDefault>) -> Resolved {
    o.resolve_default(ASSISTANT, file, d, &no_tiers()).unwrap()
}

fn rn(o: &ChoiceOptions, file: &FileChoice, d: Option<&AgentDefault>, p: &ChoicePatch) -> Choice {
    o.resolve_new(file, d, p, &no_tiers()).unwrap()
}

#[test]
fn without_a_default_an_agent_gets_the_launch_default() {
    let r = rd(&options(), &FileChoice::default(), None);
    assert_eq!(triple(&r.choice), ("anthropic", "sonnet", None));
    assert_eq!(r.choice.agent, ASSISTANT);
    assert!(!r.default_unavailable);
    assert_eq!(r.tier, None);
}

#[test]
fn the_agent_default_overrides_the_launch_default_field_by_field() {
    let o = options();
    let no_file = FileChoice::default();
    let d = default(json!({ "provider": "anthropic", "model": "opus", "effort": "max" }));
    let r = rd(&o, &no_file, Some(&d));
    assert_eq!(triple(&r.choice), ("anthropic", "opus", Some(Effort::Max)));

    let effort_only = default(json!({ "effort": "low" }));
    let r = rd(&o, &no_file, Some(&effort_only));
    assert_eq!(
        triple(&r.choice),
        ("anthropic", "sonnet", Some(Effort::Low))
    );

    let provider_only = default(json!({ "provider": "demo" }));
    let r = rd(&o, &no_file, Some(&provider_only));
    assert_eq!(triple(&r.choice), ("demo", "demo", None));
}

#[test]
fn the_agent_default_sets_a_new_conversations_approval_mode() {
    let o = options();
    let no_file = FileChoice::default();
    let none = rn(&o, &no_file, None, &ChoicePatch::default());
    assert_eq!(none.approval_mode, ApprovalMode::ImportantOnly);

    let d = default(json!({ "approvalMode": "never" }));
    assert!(!d.is_empty());
    let c = rn(&o, &no_file, Some(&d), &ChoicePatch::default());
    assert_eq!(c.approval_mode, ApprovalMode::Never);
    assert_eq!(triple(&c), ("anthropic", "sonnet", None));

    // It holds when the provider stored with it is gone.
    let stale = default(json!({ "provider": "gone", "approvalMode": "ask-every" }));
    let r = rd(&o, &no_file, Some(&stale));
    assert!(r.default_unavailable);
    assert_eq!(r.choice.approval_mode, ApprovalMode::AskEvery);

    // The conversation's own choice still wins.
    let c = rn(
        &o,
        &no_file,
        Some(&d),
        &patch(json!({ "approvalMode": "ask-every" })),
    );
    assert_eq!(c.approval_mode, ApprovalMode::AskEvery);
}

#[test]
fn the_conversation_choice_overrides_the_agent_default() {
    let o = options();
    let no_file = FileChoice::default();
    let d = default(json!({ "provider": "anthropic", "model": "opus", "effort": "high" }));
    let c = rn(&o, &no_file, Some(&d), &patch(json!({ "effort": "low" })));
    assert_eq!(triple(&c), ("anthropic", "opus", Some(Effort::Low)));
    let c = rn(
        &o,
        &no_file,
        Some(&d),
        &patch(json!({ "provider": "demo" })),
    );
    assert_eq!(triple(&c), ("demo", "demo", Some(Effort::High)));
    let c = rn(&o, &no_file, None, &ChoicePatch::default());
    assert_eq!(triple(&c), ("anthropic", "sonnet", None));
}

#[test]
fn a_default_gone_stale_is_skipped_whole() {
    let o = options();
    let gone = default(json!({ "provider": "openai", "model": "gpt", "effort": "low" }));
    let r = rd(&o, &FileChoice::default(), Some(&gone));
    assert_eq!(triple(&r.choice), ("anthropic", "sonnet", None));
    assert!(r.default_unavailable);
    let c = rn(
        &o,
        &FileChoice::default(),
        Some(&gone),
        &ChoicePatch::default(),
    );
    assert_eq!(triple(&c), ("anthropic", "sonnet", None));
}

#[test]
fn a_default_is_checked_like_a_conversation_choice() {
    let o = options();
    assert_eq!(
        o.check_default(ASSISTANT, &default(json!({ "provider": "openai" }))),
        Err(ChoiceError::UnknownProvider {
            provider: "openai".into(),
            available: "anthropic, demo".into(),
        })
    );
    assert_eq!(
        o.check_default(
            ASSISTANT,
            &default(json!({ "provider": "demo", "model": "opus" }))
        ),
        Err(ChoiceError::UnknownModel {
            provider: "demo".into(),
            model: "opus".into(),
            available: "demo".into(),
        })
    );
    assert_eq!(
        o.check_default(ASSISTANT, &default(json!({ "model": "opus" }))),
        Err(ChoiceError::ModelWithoutProvider)
    );
    assert!(matches!(
        o.check_default("reviewer", &default(json!({ "effort": "low" }))),
        Err(ChoiceError::UnknownAgent { .. })
    ));
    assert_eq!(
        o.check_default(
            ASSISTANT,
            &default(json!({ "provider": "anthropic", "model": "opus", "effort": "max" }))
        ),
        Ok(())
    );
}

#[test]
fn a_default_refuses_unknown_fields_and_says_when_it_is_empty() {
    assert!(serde_json::from_value::<AgentDefault>(json!({ "agent": "x" })).is_err());
    assert!(default(json!({})).is_empty());
    assert!(!default(json!({ "effort": "medium" })).is_empty());
    assert_eq!(
        serde_json::to_value(default(json!({ "provider": "demo" }))).unwrap(),
        json!({ "provider": "demo" })
    );
}

#[test]
fn the_agent_file_comes_between_the_default_and_the_launch_default() {
    let o = options();
    let file = exact(patch(
        json!({ "provider": "anthropic", "model": "opus", "effort": "high" }),
    ));
    let r = rd(&o, &file, None);
    assert_eq!(triple(&r.choice), ("anthropic", "opus", Some(Effort::High)));
    // The Settings default replaces the file's value, field by field.
    let effort_only = default(json!({ "effort": "low" }));
    let r = rd(&o, &file, Some(&effort_only));
    assert_eq!(triple(&r.choice), ("anthropic", "opus", Some(Effort::Low)));
    // The conversation's choice beats both.
    let c = rn(
        &o,
        &file,
        Some(&effort_only),
        &patch(json!({ "model": "sonnet" })),
    );
    assert_eq!(triple(&c), ("anthropic", "sonnet", Some(Effort::Low)));
    // A file naming a model not offered is skipped whole, its effort too.
    let gone = exact(patch(
        json!({ "provider": "anthropic", "model": "gone", "effort": "high" }),
    ));
    let r = rd(&o, &gone, None);
    assert_eq!(triple(&r.choice), ("anthropic", "sonnet", None));
    assert!(
        !r.default_unavailable,
        "only a stale Settings default is flagged"
    );
}

fn tier_file(tier: Tier, effort: Option<Effort>) -> FileChoice {
    FileChoice {
        patch: ChoicePatch {
            effort: effort.map(Some),
            ..Default::default()
        },
        tier: Some(tier),
    }
}

fn tier_use(asked: Tier, provider: &str, used: Option<Tier>) -> Option<TierUse> {
    Some(TierUse {
        asked,
        provider: provider.into(),
        used,
    })
}

#[test]
fn a_tier_runs_the_model_mapped_on_the_provider_the_steps_leave() {
    let o = options();
    let tiers = TierTable::new(&o.providers, &[]);
    let resolve = |file: &FileChoice, d: Option<&AgentDefault>| {
        o.resolve_default(ASSISTANT, file, d, &tiers).unwrap()
    };
    // Mapped: Papote's default for "best" on the launch provider is its opus.
    let r = resolve(&tier_file(Tier::Best, Some(Effort::High)), None);
    assert_eq!(triple(&r.choice), ("anthropic", "opus", Some(Effort::High)));
    assert_eq!(r.tier, tier_use(Tier::Best, "anthropic", Some(Tier::Best)));
    // "fast" is unmapped there (no haiku): the tier above stands in.
    let r = resolve(&tier_file(Tier::Fast, None), None);
    assert_eq!(triple(&r.choice), ("anthropic", "sonnet", None));
    assert_eq!(
        r.tier,
        tier_use(Tier::Fast, "anthropic", Some(Tier::Balanced))
    );
    // A default naming a provider only: the tier is mapped on that provider; the demo maps
    // none, so the step is skipped and said so.
    let r = resolve(
        &tier_file(Tier::Best, None),
        Some(&default(json!({ "provider": "demo" }))),
    );
    assert_eq!(triple(&r.choice), ("demo", "demo", None));
    assert_eq!(r.tier, tier_use(Tier::Best, "demo", None));
    // A default naming a model beats the file's tier.
    let model = default(json!({ "provider": "anthropic", "model": "sonnet" }));
    let r = resolve(&tier_file(Tier::Best, None), Some(&model));
    assert_eq!(triple(&r.choice), ("anthropic", "sonnet", None));
    assert_eq!(r.tier, None);
    // The person's own mapping wins over Papote's default.
    let saved = [SavedTier {
        provider: "anthropic".into(),
        tier: Tier::Best,
        model: "sonnet".into(),
    }];
    let mine = TierTable::new(&o.providers, &saved);
    let r = o
        .resolve_default(ASSISTANT, &tier_file(Tier::Best, None), None, &mine)
        .unwrap();
    assert_eq!(triple(&r.choice), ("anthropic", "sonnet", None));
}

#[test]
fn a_conversation_moved_to_another_provider_gets_the_tier_mapped_there() {
    let mut o = options();
    o.providers.reverse(); // the demo is the launch default
    let tiers = TierTable::new(&o.providers, &[]);
    let file = tier_file(Tier::Best, None);
    let c = o
        .resolve_new(&file, None, &ChoicePatch::default(), &tiers)
        .unwrap();
    assert_eq!(
        triple(&c),
        ("demo", "demo", None),
        "nothing mapped on the demo"
    );
    let c = o
        .resolve_new(
            &file,
            None,
            &patch(json!({ "provider": "anthropic" })),
            &tiers,
        )
        .unwrap();
    assert_eq!(
        triple(&c),
        ("anthropic", "opus", None),
        "not the provider's default model"
    );
    assert!(c.model_chosen);
    let c = o
        .resolve_new(
            &file,
            None,
            &patch(json!({ "provider": "anthropic", "model": "sonnet" })),
            &tiers,
        )
        .unwrap();
    assert_eq!(
        triple(&c),
        ("anthropic", "sonnet", None),
        "a model named wins"
    );
}
