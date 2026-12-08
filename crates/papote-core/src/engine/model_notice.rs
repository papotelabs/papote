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

use super::drive::Run;
use super::{Engine, EngineError, wire};
use crate::agent_default::Resolved;
use crate::agent_file::{FileChoice, Tier};
use crate::card::{Card, CardBody, TurnFailedData, TurnFailedReason};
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

/// The notice line's title and body, for a gap that did not stop the turn.
fn notice_text(agent: &str, provider: &str, model: &str, gap: &Gap) -> Option<(String, String)> {
    let title = format!("{agent} ran on {model}");
    let body = match gap {
        Gap::Unavailable { asked } => format!(
            "The agent file asks for {asked}, which is not available here, so the usual \
             default applies: {model} on {provider}."
        ),
        Gap::StoodIn { asked, used } => format!(
            "The agent file asks for the {} tier, which is not mapped on {provider}; the {} \
             tier stood in: {model}. Settings › Providers & models maps tiers.",
            asked.as_str(),
            used.as_str()
        ),
        Gap::NoTierMapped { .. } => return None,
    };
    Some((cut(&title, TITLE_MAX), cut(&body, BODY_MAX)))
}

/// The `no-tier-mapped` card's message.
fn no_tier_text(agent: &str, provider: &str, asked: Tier) -> String {
    format!(
        "{agent} asks for the {} tier, and no tier is mapped on {provider}. Map one in \
         Settings › Providers & models, or switch model.",
        asked.as_str()
    )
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
            let message = no_tier_text(&agent, &provider, asked);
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
        let Some((title, body)) = notice_text(&agent, &provider, &model, &gap) else {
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

    #[test]
    fn the_notice_names_the_model_that_ran() {
        let gap = Gap::Unavailable {
            asked: "ollama/qwen3".into(),
        };
        let (title, body) =
            notice_text("reviewer", "anthropic", "claude-sonnet-5-5", &gap).unwrap();
        assert_eq!(title, "reviewer ran on claude-sonnet-5-5");
        assert!(
            body.contains("ollama/qwen3") && body.contains("anthropic"),
            "{body}"
        );
        let stood = Gap::StoodIn {
            asked: Tier::Fast,
            used: Tier::Balanced,
        };
        let (_, body) = notice_text("reviewer", "anthropic", "claude-sonnet-5-5", &stood).unwrap();
        assert!(body.contains("fast") && body.contains("balanced"), "{body}");
        assert!(notice_text("a", "p", "m", &Gap::NoTierMapped { asked: Tier::Fast }).is_none());
    }
}
