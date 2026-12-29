//! A `papote.set_global_settings` call planned over settings written by hand: what it sets,
//! what it refuses and with which valid names, and how the card and the results word it.

use super::*;
use crate::agent_file::Tier;
use crate::global_settings_tool::parse_set;
use crate::global_settings_tool::tests::{now, options};
use serde_json::{Value, json};

fn planned(now: &GlobalSettingsNow, input: Value) -> Result<Plan, String> {
    plan(now, &options(), &parse_set(&input).unwrap())
}

/// The steps as `(name, now, after)`.
fn worded_steps(plan: &Plan) -> Vec<(&str, &str, &str)> {
    plan.steps
        .iter()
        .map(|s| (s.name.as_str(), s.now.as_str(), s.after.as_str()))
        .collect()
}

#[test]
fn only_the_features_that_differ_are_switched() {
    let input = json!({ "experimental": { "updates": true, "mcpServers": true,
        "remoteMarketplace": false } });
    let p = planned(&now(), input).unwrap();
    assert_eq!(worded_steps(&p), [("experimental.mcpServers", "off", "on")]);
    assert_eq!(p.steps[0].op, Op::Flag(ExperimentalFlag::McpServers, true));
    assert_eq!(p.areas(), [Area::Experimental]);
    assert!(p.notes.is_empty());

    let same = planned(&now(), json!({ "experimental": { "updates": true } })).unwrap();
    assert!(same.unchanged() && same.areas().is_empty());
}

#[test]
fn switching_a_feature_says_what_it_does_besides() {
    let input = json!({ "experimental": { "updates": false, "remoteMarketplace": true } });
    let p = planned(&now(), input).unwrap();
    assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
    assert!(p.notes[0].contains("over the network"));
    assert!(p.notes[1].contains("no longer looks for its own updates"));

    let mut on = now();
    on.flags = on.flags.with(ExperimentalFlag::McpServers, true);
    let p = planned(&on, json!({ "experimental": { "mcpServers": false } })).unwrap();
    assert_eq!(
        p.notes,
        ["Turning MCP servers off disconnects every MCP link; the links stay saved."]
    );
}

#[test]
fn the_default_provider_must_be_one_that_can_run_now() {
    let set = |id: &str| planned(&now(), json!({ "providers": { "default": id } }));
    assert_eq!(
        set("openai").unwrap_err(),
        "unknown provider \"openai\"; the providers that can be the default now: claude \
         (Claude), other (Other)"
    );
    assert_eq!(
        set("llamafile").unwrap_err(),
        "provider \"llamafile\" cannot be the default now (llamafile was looked for); those that \
         can: claude (Claude), other (Other)"
    );

    let p = set("other").unwrap();
    assert_eq!(
        worded_steps(&p),
        [("providers.default", "automatic (claude)", "other")]
    );
    assert_eq!(p.steps[0].op, Op::DefaultProvider(Some("other".into())));
    assert_eq!(p.areas(), [Area::Providers]);
    assert_eq!(p.notes.len(), 1, "new conversations only");

    // Automatic already: nothing to change.
    let auto = planned(&now(), json!({ "providers": { "default": null } })).unwrap();
    assert!(auto.unchanged());
    let mut saved = now();
    saved.providers.saved_default = Some("other".into());
    let p = planned(&saved, json!({ "providers": { "default": null } })).unwrap();
    assert_eq!(
        worded_steps(&p),
        [("providers.default", "other", "automatic")]
    );
}

#[test]
fn a_forced_default_cannot_be_changed() {
    let mut forced = now();
    forced.providers.forced_by = Some(ForcedBy::PapoteProvider);
    let err = planned(&forced, json!({ "providers": { "default": "other" } })).unwrap_err();
    assert_eq!(
        err,
        "the default provider is set by PAPOTE_PROVIDER: it cannot be changed until Papote is \
         started without it"
    );
    // A tier is not the default: still planned.
    let tier = json!({ "providers": { "tiers": [
        { "provider": "claude", "tier": "fast", "model": "claude-sonnet-5-5" } ] } });
    assert!(!planned(&forced, tier).unwrap().unchanged());
}

#[test]
fn a_tier_takes_a_model_its_provider_offers_or_goes_back_to_papotes_default() {
    let tiers = |rows: Value| planned(&now(), json!({ "providers": { "tiers": rows } }));
    assert_eq!(
        tiers(json!([ { "provider": "openai", "tier": "best", "model": "gpt-9" } ])).unwrap_err(),
        "unknown provider \"openai\"; the providers here: claude (Claude), other (Other)"
    );
    assert_eq!(
        tiers(json!([ { "provider": "other", "tier": "best", "model": "claude-opus-4-6" } ]))
            .unwrap_err(),
        "provider \"other\" has no model \"claude-opus-4-6\"; its models: other-big"
    );

    let p = tiers(json!([
        { "provider": "claude", "tier": "fast", "model": "claude-sonnet-5-5" },
        // The person's choice already.
        { "provider": "claude", "tier": "best", "model": "claude-sonnet-5-5" },
        { "provider": "other", "tier": "balanced", "model": "other-big" },
    ]))
    .unwrap();
    assert_eq!(
        worded_steps(&p),
        [
            (
                "providers.tiers.claude.fast",
                "Papote's default (claude-haiku-4-5)",
                "claude-sonnet-5-5"
            ),
            (
                "providers.tiers.other.balanced",
                "Papote's default (unmapped)",
                "other-big"
            ),
        ]
    );
    let Op::Tier(first) = &p.steps[0].op else {
        panic!("not a tier: {:?}", p.steps[0])
    };
    assert_eq!(
        (first.provider.as_str(), first.tier, first.model.as_deref()),
        ("claude", Tier::Fast, Some("claude-sonnet-5-5"))
    );

    // null removes the person's choice; where there is none, nothing changes.
    let p = tiers(json!([
        { "provider": "claude", "tier": "best", "model": null },
        { "provider": "claude", "tier": "fast", "model": null },
    ]))
    .unwrap();
    assert_eq!(
        worded_steps(&p),
        [(
            "providers.tiers.claude.best",
            "claude-sonnet-5-5",
            "Papote's default (claude-opus-4-6)"
        )]
    );
    // A choice left on a provider gone since can still be removed, unseen.
    let p = tiers(json!([ { "provider": "openai", "tier": "best", "model": null } ])).unwrap();
    assert_eq!(
        worded_steps(&p),
        [(
            "providers.tiers.openai.best",
            "gpt-9 (the provider is not offered now)",
            "Papote's default"
        )]
    );
    // Where it has none, or for a provider never heard of, nothing changes.
    for provider in ["openai", "mistral"] {
        let p = tiers(json!([ { "provider": provider, "tier": "fast", "model": null } ]));
        assert!(p.unwrap().unchanged(), "{provider}");
    }
}

#[test]
fn resetting_the_title_model_clears_a_saved_choice_even_of_the_default_model() {
    let reset = json!({ "general": { "autoTitleModel": null } });
    // Saved as `fast`, the default's own model: the reset still clears it.
    let mut saved = now();
    saved.saved_title_model = Some(DEFAULT_TITLE_MODEL);
    let p = planned(&saved, reset.clone()).unwrap();
    assert_eq!(
        worded_steps(&p),
        [("general.autoTitleModel", "fast", "Papote's default (fast)")]
    );
    assert_eq!(
        p.steps[0].op,
        Op::General(GeneralSetParams {
            auto_title_model: Some(None),
            ..Default::default()
        })
    );
    // Nothing saved: nothing to clear.
    assert!(planned(&now(), reset).unwrap().unchanged());
}

#[test]
fn general_changes_one_setting_a_step_and_checks_an_exact_title_model() {
    let general = |g: Value| planned(&now(), json!({ "general": g }));
    let p = general(json!({ "newWorkspacesFolder": "/work", "autoTitle": false,
        "autoTitleModel": "claude/claude-haiku-4-5" }))
    .unwrap();
    assert_eq!(
        worded_steps(&p),
        [
            (
                "general.newWorkspacesFolder",
                "the default (/home/me/Papote)",
                "/work"
            ),
            ("general.autoTitle", "on", "off"),
            ("general.autoTitleModel", "fast", "claude/claude-haiku-4-5"),
        ]
    );
    assert_eq!(p.areas(), [Area::General]);
    // Each step patches its own field alone.
    let Op::General(patch) = &p.steps[1].op else {
        panic!("not a patch: {:?}", p.steps[1])
    };
    assert_eq!(
        serde_json::to_value(patch).unwrap(),
        json!({ "autoTitle": false })
    );

    // The defaults already: null and the values in force change nothing.
    let same = general(json!({ "newWorkspacesFolder": null, "autoTitle": true,
        "autoTitleModel": null }))
    .unwrap();
    assert!(same.unchanged());
    assert!(
        general(json!({ "autoTitleModel": "fast" }))
            .unwrap()
            .unchanged()
    );

    assert_eq!(
        general(json!({ "autoTitleModel": "claude/claude-opus-3" })).unwrap_err(),
        "provider \"claude\" has no model \"claude-opus-3\"; its models: claude-haiku-4-5 \
         (Haiku 4.5), claude-sonnet-5-5 (Sonnet 5.5), claude-opus-4-6 (Opus 4.6)"
    );
    assert!(
        general(json!({ "autoTitleModel": "openai/gpt-9" }))
            .unwrap_err()
            .starts_with("unknown provider \"openai\"; the providers here: ")
    );
    // A tier is mapped when a title is written: always taken.
    let p = general(json!({ "autoTitleModel": "best" })).unwrap();
    assert_eq!(
        worded_steps(&p),
        [("general.autoTitleModel", "fast", "best")]
    );
}

#[test]
fn the_card_shows_every_step_and_the_results_say_what_changed() {
    let input = json!({
        "experimental": { "mcpServers": true },
        "providers": { "default": "other" },
        "general": { "autoTitle": false }
    });
    let p = planned(&now(), input).unwrap();
    assert_eq!(
        p.areas(),
        [Area::Experimental, Area::Providers, Area::General]
    );

    let data = confirmation(&p);
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::OutsideWorkspace);
    assert_eq!(data.tool.as_deref(), Some("papote.set_global_settings"));
    assert_eq!(data.action, "Change Papote's settings");
    assert!(
        data.details
            .starts_with("Papote's own settings, the same in every workspace of this computer."),
        "{}",
        data.details
    );
    for row in [
        "| experimental.mcpServers | off | on |",
        "| providers.default | automatic (claude) | other |",
        "| general.autoTitle | on | off |",
    ] {
        assert!(data.details.contains(row), "{row}: {}", data.details);
    }
    assert!(data.details.contains("those already started keep"));

    let changed = "Papote's settings changed: experimental.mcpServers off → on, \
        providers.default automatic (claude) → other, general.autoTitle on → off. New \
        conversations start with the provider changes; those already started keep what they \
        run on.";
    assert_eq!(changed_text(&p, true), changed);
    assert_eq!(
        changed_text(&p, false),
        format!("{changed} (Not asked: your approval level lets this through.)")
    );

    assert_eq!(
        failed_text(&p, 1, "provider \"other\" is not available now"),
        "providers.default was not changed: provider \"other\" is not available now. Changed \
         before it: experimental.mcpServers off → on. Not tried: general.autoTitle."
    );
    assert_eq!(
        failed_text(&p, 0, "the file could not be written."),
        "experimental.mcpServers was not changed: the file could not be written. Nothing was \
         changed. Not tried: providers.default, general.autoTitle."
    );
    assert_eq!(
        denied_text(&[Area::Experimental, Area::General]),
        "refused by the agent's approval level: it may not change Papote's experimental and \
         general settings"
    );
}

#[test]
fn a_cell_keeps_its_row_whole() {
    let input = json!({ "general": { "newWorkspacesFolder": "/work/a|b" } });
    let p = planned(&now(), input).unwrap();
    let details = confirmation(&p).details;
    assert!(details.contains("| /work/a\\|b |"), "{details}");
}
