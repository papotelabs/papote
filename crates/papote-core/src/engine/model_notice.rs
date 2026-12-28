//! Agent files: what a turn tells the person when the agent file's model is not what runs
//! (wiki: Agent protocol › As built: agent files; Providers › Tiers).
//!
//! Checked before a person's turn takes its first step, for the conversation's agent:
//! - the file's exact `provider/model` is not available here (skipped whole), or its tier is not
//!   mapped on the provider and another tier stands in: a **notice line**, a `notification` card
//!   that waits for nobody, naming the model that runs;
//! - the file asks for a tier and **none** is mapped on the provider: a `turn-failed` card with
//!   reason `no-tier-mapped`, and the turn waits (**Switch model**, or **Stop**).
//!
//! Nothing is said when the person chose the model themselves, when a Settings default names
//! one, or when the file's model is what runs. A nested run is not checked. The notice line is
//! not repeated while the same words already stand in the conversation; the `no-tier-mapped`
//! card is raised for each turn that meets the gap (once within a turn).

use super::agent_label::label_in;
use super::drive::Run;
use super::{Engine, EngineError, wire};
use crate::agent_default::Resolved;
use crate::agent_file::{FileChoice, Tier};
use crate::card::{Card, CardBody, TurnFailedData, TurnFailedReason};
use crate::choice::ChoiceOptions;
use crate::notify::{BODY_MAX, NotificationData, TITLE_MAX};
use crate::store::ChangeSet;
use crate::tiers::TierUse;

/// What the agent file asked for that did not come true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Gap {
    /// Its exact model (`provider/model`, as written) is not available here.
    Unavailable { asked: String },
    /// Its tier is not mapped on the provider; `used` stands in.
    StoodIn { asked: Tier, used: Tier },
    /// Its tier is not mapped, nor any other, on the provider.
    NoTierMapped { asked: Tier },
}

/// The gap between what `file` asked for and what `resolved` found, if any.
fn gap_of(file: &FileChoice, resolved: &Resolved) -> Option<Gap> {
    gap(file, resolved.file_skipped, resolved.tier.as_ref())
}

fn gap(file: &FileChoice, file_skipped: bool, tier: Option<&TierUse>) -> Option<Gap> {
    if file_skipped {
        let patch = &file.patch;
        let asked = match (&patch.provider, &patch.model) {
            (Some(provider), Some(model)) => format!("{provider}/{model}"),
            (Some(only), None) | (None, Some(only)) => only.clone(),
            (None, None) => String::new(),
        };
        return Some(Gap::Unavailable { asked });
    }
    let tier = tier?;
    match tier.used {
        None => Some(Gap::NoTierMapped { asked: tier.asked }),
        Some(used) if used != tier.asked => Some(Gap::StoodIn {
            asked: tier.asked,
            used,
        }),
        Some(_) => None,
    }
}

/// Where the person maps tiers to models.
const TIERS_PAGE: &str = "Settings › Agents & models › Model tiers";

/// The agent, provider and model as the person reads them: their display labels, never their
/// ids. What the agent file asked for stays as written there.
#[derive(Debug, Clone, Copy)]
struct Shown<'a> {
    agent: &'a str,
    provider: &'a str,
    model: &'a str,
}

/// The notice line's title and body, for a gap that did not stop the turn.
fn notice_text(shown: Shown<'_>, gap: &Gap) -> Option<(String, String)> {
    let Shown {
        agent,
        provider,
        model,
    } = shown;
    let title = format!("{agent} ran on {model}");
    let body = match gap {
        Gap::Unavailable { asked } => format!(
            "The agent file asks for {asked}, which is not available here, so the usual \
             default applies: {model} on {provider}."
        ),
        Gap::StoodIn { asked, used } => format!(
            "The agent file asks for the {} tier, which is not mapped on {provider}; the {} \
             tier stood in: {model}. {TIERS_PAGE} maps tiers.",
            asked.as_str(),
            used.as_str()
        ),
        Gap::NoTierMapped { .. } => return None,
    };
    Some((cut(&title, TITLE_MAX), cut(&body, BODY_MAX)))
}

/// The `no-tier-mapped` card's message.
fn no_tier_text(shown: Shown<'_>, asked: Tier) -> String {
    format!(
        "{} asks for the {} tier, and no tier is mapped on {}. Map one in {TIERS_PAGE}, or \
         switch model.",
        shown.agent,
        asked.as_str(),
        shown.provider
    )
}

/// The display labels of `agent`, `provider` and its `model` in `options`; an id stands for a
/// provider or model `options` does not offer.
fn labels(options: &ChoiceOptions, agent: &str, provider: &str, model: &str) -> [String; 3] {
    let offered = options.provider(provider);
    let model = offered
        .and_then(|p| p.models.iter().find(|m| m.id == model))
        .map_or(model, |m| m.label.as_str());
    [
        label_in(options, agent),
        offered.map_or(provider, |p| p.label.as_str()).to_owned(),
        model.to_owned(),
    ]
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

impl Engine {
    /// Before the turn's first step: says what the agent file asked for that did not come true
    /// (module doc). `Ok(false)`: the turn waits on a `no-tier-mapped` card; stop driving.
    pub(super) async fn check_agent_model(&self, run: &mut Run) -> Result<bool, EngineError> {
        if run.turn.is_nested() || run.conv.model_chosen {
            return Ok(true);
        }
        let Some(slug) = run.conv.workspace.clone() else {
            return Ok(true);
        };
        let agent = run.choice.agent.clone();
        // The teacher's `best` is Papote's own, not a file's: it never blocks a turn.
        if agent == crate::learn::TEACHER {
            return Ok(true);
        }
        let file = self.file_choice(&slug, &agent).await?;
        if file.patch.model.is_none() && file.patch.provider.is_none() && file.tier.is_none() {
            return Ok(true);
        }
        let default = self.ports.store.agent_defaults(&slug).await?.remove(&agent);
        let general = self.ports.store.general_agent_default(&slug).await?;
        let options = self.choice_options_in(Some(&slug)).await?;
        let tiers = self.ports.providers.tiers();
        let resolved =
            options.resolve_default(&agent, &file, default.as_ref(), general.as_ref(), &tiers);
        let Some(gap) = resolved.and_then(|r| gap_of(&file, &r)) else {
            return Ok(true);
        };
        let provider = run.choice.provider.clone();
        let model = run.choice.model.clone();
        let [agent_label, provider_label, model_label] =
            labels(&options, &agent, &provider, &model);
        let shown = Shown {
            agent: &agent_label,
            provider: &provider_label,
            model: &model_label,
        };
        let before = self.ports.store.cards(&run.conv.id).await?;
        let mine: Vec<&Card> = before.iter().filter(|k| k.turn_id == run.turn.id).collect();
        if let Gap::NoTierMapped { asked } = gap {
            // Once per turn: a card answered or stopped is not raised again.
            let said = mine.iter().any(|k| {
                matches!(&k.body, CardBody::TurnFailed(d) if d.reason == TurnFailedReason::NoTierMapped)
            });
            if said {
                return Ok(true);
            }
            let message = no_tier_text(shown, asked);
            let fallback = format!(
                "Turn failed: {}. {message}",
                wire(&TurnFailedReason::NoTierMapped)
            );
            let data = TurnFailedData {
                reason: TurnFailedReason::NoTierMapped,
                provider,
                model,
                message,
                retry_after_seconds: None,
            };
            let card = self.new_card(&run.turn, None, CardBody::TurnFailed(data), fallback);
            self.wait_on(run, card).await?;
            return Ok(false);
        }
        let Some((title, body)) = notice_text(shown, &gap) else {
            return Ok(true);
        };
        // Once per conversation for the same words: later turns, and a turn resumed after a
        // card, do not repeat a line that stands above them.
        let said = before.iter().any(|k| {
            matches!(&k.body, CardBody::Notification(d)
                if k.tool_call_id.is_none() && d.title == title && d.body.as_deref() == Some(&body))
        });
        if said {
            return Ok(true);
        }
        let data = NotificationData {
            title,
            body: Some(body),
            action: None,
            mcp_link: None,
        };
        let text = crate::notify::fallback(&data);
        let mut card: Card = self.new_card(&run.turn, None, CardBody::Notification(data), text);
        // A line, not a card the person answers or is told of: no status, no bell, no toast.
        card.status = None;
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(&card);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choice::ChoicePatch;
    use crate::tiers::TierUse;

    fn resolved(tier: Option<TierUse>, file_skipped: bool) -> (bool, Option<TierUse>) {
        (file_skipped, tier)
    }

    fn gap_of(file: &FileChoice, r: &(bool, Option<TierUse>)) -> Option<Gap> {
        gap(file, r.0, r.1.as_ref())
    }

    fn use_of(asked: Tier, used: Option<Tier>) -> TierUse {
        TierUse {
            asked,
            provider: "p".into(),
            used,
        }
    }

    #[test]
    fn a_gap_is_what_the_file_asked_and_did_not_get() {
        let file = FileChoice {
            patch: ChoicePatch {
                provider: Some("ollama".into()),
                model: Some("qwen3".into()),
                ..Default::default()
            },
            tier: None,
        };
        assert_eq!(
            gap_of(&file, &resolved(None, true)),
            Some(Gap::Unavailable {
                asked: "ollama/qwen3".into()
            })
        );
        let tier = FileChoice {
            tier: Some(Tier::Fast),
            ..Default::default()
        };
        let stood = resolved(Some(use_of(Tier::Fast, Some(Tier::Balanced))), false);
        assert_eq!(
            gap_of(&tier, &stood),
            Some(Gap::StoodIn {
                asked: Tier::Fast,
                used: Tier::Balanced
            })
        );
        let none = resolved(Some(use_of(Tier::Best, None)), false);
        assert_eq!(
            gap_of(&tier, &none),
            Some(Gap::NoTierMapped { asked: Tier::Best })
        );
        let exact = resolved(Some(use_of(Tier::Best, Some(Tier::Best))), false);
        assert_eq!(gap_of(&tier, &exact), None);
        assert_eq!(gap_of(&tier, &resolved(None, false)), None);
    }

    const SHOWN: Shown<'static> = Shown {
        agent: "Model asker",
        provider: "Anthropic",
        model: "Sonnet 5.5",
    };

    #[test]
    fn the_notice_names_the_model_that_ran_by_its_labels() {
        let gap = Gap::Unavailable {
            asked: "ollama/qwen3".into(),
        };
        let (title, body) = notice_text(SHOWN, &gap).unwrap();
        assert_eq!(title, "Model asker ran on Sonnet 5.5");
        assert_eq!(
            body,
            "The agent file asks for ollama/qwen3, which is not available here, so the usual \
             default applies: Sonnet 5.5 on Anthropic."
        );
        let stood = Gap::StoodIn {
            asked: Tier::Fast,
            used: Tier::Balanced,
        };
        let (_, body) = notice_text(SHOWN, &stood).unwrap();
        assert_eq!(
            body,
            "The agent file asks for the fast tier, which is not mapped on Anthropic; the \
             balanced tier stood in: Sonnet 5.5. Settings › Agents & models › Model tiers maps \
             tiers."
        );
        assert!(notice_text(SHOWN, &Gap::NoTierMapped { asked: Tier::Fast }).is_none());
    }

    #[test]
    fn the_no_tier_message_names_the_agent_and_provider_by_their_labels() {
        assert_eq!(
            no_tier_text(SHOWN, Tier::Best),
            "Model asker asks for the best tier, and no tier is mapped on Anthropic. Map one \
             in Settings › Agents & models › Model tiers, or switch model."
        );
    }

    #[test]
    fn labels_come_from_the_options_and_ids_stand_for_what_is_not_offered() {
        use crate::choice::{AgentOption, ModelOption, ProviderKind, ProviderOption};
        let options = ChoiceOptions {
            agents: vec![AgentOption {
                name: "papote.workspace-configurator".into(),
                label: "Workspace configurator".into(),
            }],
            providers: vec![ProviderOption {
                id: "anthropic".into(),
                label: "Anthropic".into(),
                kind: ProviderKind::Api,
                reason: None,
                default_model: "claude-sonnet-5-5".into(),
                models: vec![ModelOption::new("claude-sonnet-5-5", "Sonnet 5.5")],
                tier_defaults: Default::default(),
            }],
        };
        assert_eq!(
            labels(
                &options,
                "papote.workspace-configurator",
                "anthropic",
                "claude-sonnet-5-5"
            ),
            ["Workspace configurator", "Anthropic", "Sonnet 5.5"]
        );
        assert_eq!(
            labels(&options, "model-asker", "anthropic", "claude-gone"),
            ["Model asker", "Anthropic", "claude-gone"]
        );
        assert_eq!(
            labels(&options, "model-asker", "demo", "demo"),
            ["Model asker", "demo", "demo"]
        );
    }
}
