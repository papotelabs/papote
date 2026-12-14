//! A `papote.set_agent_defaults` call planned over options written by hand: what it sets, what
//! it refuses and with which names, and how the card and the result word it.

use super::*;
use crate::agent_defaults_tool::parse_set;
use crate::agent_defaults_tool::tests::{default, options, row};
use crate::choice::ApprovalMode;
use serde_json::{Value, json};

fn rows() -> Vec<AgentDefaultView> {
    vec![
        row("assistant", None, ("claude", "claude-sonnet-5-5", None)),
        row(
            "rust.writer",
            Some(default(json!({
                "provider": "claude", "model": "claude-fable-5-2", "effort": "high",
                "approvalMode": "ask-every"
            }))),
            ("claude", "claude-fable-5-2", Some(Effort::High)),
        ),
    ]
}

fn planned(rows: &[AgentDefaultView], input: Value) -> Result<Plan, String> {
    plan(rows, &options(), &parse_set(&input).unwrap())
}

fn words(plan: &Plan) -> Vec<(&str, &str, &str)> {
    plan.changes
        .iter()
        .map(|c| (c.name, c.now.as_str(), c.after.as_str()))
        .collect()
}

#[test]
fn a_model_named_alone_takes_the_provider_the_agent_runs_on() {
    let p = planned(
        &rows(),
        json!({ "agent": "assistant", "model": "claude-fable-5-2", "effort": "max" }),
    )
    .unwrap();
    assert_eq!(
        p.after,
        default(json!({ "provider": "claude", "model": "claude-fable-5-2", "effort": "max" }))
    );
    assert_eq!(
        words(&p),
        [
            ("provider", "inherited (claude)", "claude"),
            (
                "model",
                "inherited (claude-sonnet-5-5)",
                "claude-fable-5-2 (Fable 5.2)"
            ),
            ("effort", "inherited (the provider's default)", "max"),
        ]
    );
    assert_eq!(
        p.notes,
        ["A model needs its provider: the provider is set to claude."]
    );

    // A model only another provider offers moves the agent there.
    let p = planned(
        &rows(),
        json!({ "agent": "assistant", "model": "other-big" }),
    )
    .unwrap();
    assert_eq!(p.after.provider.as_deref(), Some("other"));
}

#[test]
fn null_goes_back_to_inherited_and_the_approval_mode_is_kept() {
    let p = planned(&rows(), json!({ "agent": "rust.writer", "effort": null })).unwrap();
    assert_eq!(words(&p), [("effort", "high", "inherited")]);
    assert_eq!(p.after.approval_mode, Some(ApprovalMode::AskEvery));
    assert_eq!(p.after.model.as_deref(), Some("claude-fable-5-2"));

    // Without its provider a model cannot stay; what is left is the approval mode alone.
    let p = planned(&rows(), json!({ "agent": "rust.writer", "provider": null })).unwrap();
    assert_eq!(
        words(&p),
        [
            ("provider", "claude", "inherited"),
            ("model", "claude-fable-5-2 (Fable 5.2)", "inherited"),
        ]
    );
    assert_eq!(
        p.notes,
        ["A model needs its provider: the model is back to inherited."]
    );
    assert_eq!(
        p.after,
        default(json!({ "effort": "high", "approvalMode": "ask-every" }))
    );

    // Everything back to inherited on an agent with nothing else: the default is cleared.
    let own = default(json!({ "effort": "low" }));
    let rows = [row(
        "assistant",
        Some(own),
        ("claude", "claude-sonnet-5-5", Some(Effort::Low)),
    )];
    let p = planned(&rows, json!({ "agent": "assistant", "effort": null })).unwrap();
    assert!(p.after.is_empty());
    assert!(!p.unchanged());
}

#[test]
fn another_provider_keeps_the_model_only_when_it_offers_it() {
    let p = planned(
        &rows(),
        json!({ "agent": "rust.writer", "provider": "other" }),
    )
    .unwrap();
    assert_eq!(p.after.provider.as_deref(), Some("other"));
    assert_eq!(p.after.model, None);
    assert_eq!(
        p.notes,
        ["other has no model claude-fable-5-2: the model is back to inherited."]
    );

    let both = json!({ "agent": "rust.writer", "provider": "other", "model": "other-big" });
    let p = planned(&rows(), both).unwrap();
    assert_eq!(p.after.model.as_deref(), Some("other-big"));
    assert!(p.notes.is_empty());
}

#[test]
fn unknown_names_are_refused_with_the_valid_ones() {
    let err = |input: Value| planned(&rows(), input).unwrap_err();
    assert_eq!(
        err(json!({ "agent": "git.engineer", "effort": "low" })),
        "unknown agent \"git.engineer\"; the agents of this workspace: assistant, rust.writer"
    );
    assert_eq!(
        err(json!({ "agent": "assistant", "provider": "openai" })),
        "unknown provider \"openai\"; the providers here: claude (Claude), other (Other)"
    );
    assert_eq!(
        err(json!({ "agent": "assistant", "provider": "claude", "model": "Fable" })),
        "provider \"claude\" has no model \"Fable\"; its models: claude-sonnet-5-5 (Sonnet 5.5), \
         claude-fable-5-2 (Fable 5.2)"
    );
    assert_eq!(
        err(json!({ "agent": "assistant", "model": "gpt-9" })),
        "unknown model \"gpt-9\"; the models here: claude/claude-sonnet-5-5 (Sonnet 5.5), \
         claude/claude-fable-5-2 (Fable 5.2), other/other-big"
    );
    // The model of another provider than the one the default names.
    assert!(
        err(json!({ "agent": "rust.writer", "model": "other-big" }))
            .starts_with("provider \"claude\" has no model \"other-big\"; its models: ")
    );
}

#[test]
fn a_model_two_providers_offer_needs_its_provider_unless_the_agent_runs_on_one() {
    let mut options = options();
    let shared = options.providers[0].models[1].clone();
    options.providers[1].models.push(shared);
    let change = parse_set(&json!({ "agent": "assistant", "model": "claude-fable-5-2" })).unwrap();
    let p = plan(&rows(), &options, &change).unwrap();
    assert_eq!(p.after.provider.as_deref(), Some("claude"), "runs on it");

    options.providers[0].models.remove(0);
    let elsewhere = [row("assistant", None, ("gone", "gone-model", None))];
    assert_eq!(
        plan(&elsewhere, &options, &change).unwrap_err(),
        "several providers offer the model \"claude-fable-5-2\": give provider too (one of: \
         claude, other)"
    );
}

#[test]
fn the_same_values_change_nothing() {
    let same = json!({ "agent": "rust.writer", "provider": "claude", "effort": "high" });
    let p = planned(&rows(), same).unwrap();
    assert!(p.unchanged());
    assert_eq!(
        unchanged_text(&p),
        "Nothing to change: the defaults of rust.writer are already these."
    );
    let p = planned(&rows(), json!({ "agent": "assistant", "effort": null })).unwrap();
    assert!(p.unchanged(), "already inherited");
}

#[test]
fn a_default_gone_stale_must_be_fixed_in_the_same_call() {
    let gone = default(json!({ "provider": "openai", "model": "gpt-9" }));
    let mut stale = row(
        "assistant",
        Some(gone),
        ("claude", "claude-sonnet-5-5", None),
    );
    stale.default_unavailable = true;
    let rows = [stale];
    let err = planned(&rows, json!({ "agent": "assistant", "effort": "low" })).unwrap_err();
    assert_eq!(
        err,
        "this agent's saved default names the provider \"openai\", which is no longer \
         configured: give provider in the same call (one of: claude (Claude), other (Other)), \
         or null"
    );
    let fixed = json!({ "agent": "assistant", "provider": null, "effort": "low" });
    let p = planned(&rows, fixed).unwrap();
    assert_eq!(p.after, default(json!({ "effort": "low" })));
    assert_eq!(
        words(&p),
        [
            ("provider", "openai (not available)", "inherited"),
            ("model", "gpt-9 (not available)", "inherited"),
            ("effort", "inherited (the provider's default)", "low"),
        ]
    );

    // The provider stayed, its model went.
    let gone = default(json!({ "provider": "claude", "model": "claude-opus-1" }));
    let mut stale = row(
        "assistant",
        Some(gone),
        ("claude", "claude-sonnet-5-5", None),
    );
    stale.default_unavailable = true;
    let err = planned(&[stale], json!({ "agent": "assistant", "effort": "low" })).unwrap_err();
    assert!(
        err.starts_with(
            "this agent's saved default names the model \"claude-opus-1\", which claude no \
             longer offers: give model in the same call (one of: claude-sonnet-5-5 (Sonnet 5.5)"
        ),
        "{err}"
    );
}

#[test]
fn the_card_and_the_result_show_now_and_after() {
    let input = json!({ "agent": "assistant", "model": "claude-fable-5-2" });
    let p = planned(&rows(), input).unwrap();
    let data = confirmation(&p);
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::ChangesWorkspace);
    assert_eq!(data.tool.as_deref(), Some("papote.set_agent_defaults"));
    assert_eq!(data.action, "Change the defaults of the agent assistant");
    assert_eq!(
        data.details,
        "Agent `assistant` (Assistant), in this workspace.\n\n\
         | Default | Now | After |\n|---|---|---|\n\
         | provider | inherited (claude) | claude |\n\
         | model | inherited (claude-sonnet-5-5) | claude-fable-5-2 (Fable 5.2) |\n\
         \nA model needs its provider: the provider is set to claude.\n\
         \nNew conversations of this agent start with it; those already started keep what they \
         run on."
    );

    let runs_on = ResolvedChoice {
        provider: "claude".into(),
        model: "claude-fable-5-2".into(),
        effort: None,
    };
    assert_eq!(
        changed_text(&p, &runs_on, true),
        "Defaults of assistant changed: provider inherited (claude) → claude, model inherited \
         (claude-sonnet-5-5) → claude-fable-5-2 (Fable 5.2). A model needs its provider: the \
         provider is set to claude. A new conversation of it now runs on \
         claude/claude-fable-5-2, the provider's default effort."
    );
    let p = planned(&rows(), json!({ "agent": "rust.writer", "effort": "low" })).unwrap();
    let runs_on = ResolvedChoice {
        effort: Some(Effort::Low),
        ..runs_on
    };
    assert_eq!(
        changed_text(&p, &runs_on, false),
        "Defaults of rust.writer changed: effort high → low. A new conversation of it now runs \
         on claude/claude-fable-5-2, effort low. (Not asked: your approval level lets this \
         through.)"
    );
}
