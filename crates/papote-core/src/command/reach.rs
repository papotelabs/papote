//! Which hosts one run of `papote.run_trimmed` may reach through the core proxy (spec:
//! Approval levels per workspace › Cards). Papote keeps no grant of its own: the conversation's
//! approval level, read with its workspace's Always deny list, answers each host as it answers
//! `network:<entry>`, and what **Allow once** lent the turn passes too. The proxy cannot ask in
//! the middle of a run, so a host the level would ask about is refused for this run and carded
//! after it ([`HostVerdict::Ask`]); the model retries once the person allowed it.

use crate::permission_items::{Act, ApprovalLevel, Item, RiskSizes, State};

/// What one run's judge says of a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostVerdict {
    /// It passes: the level allows it, or **Allow once** lent it this turn.
    Allow,
    /// Refused for this run, and the person is asked after it.
    Ask,
    /// Refused, with no card: the level or Always deny says so.
    Deny,
}

/// The judge of the hosts of one run, handed to the proxy with the run's credential. Pure data,
/// read when each connection is opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkJudge {
    /// The level the conversation runs on, as its workspace has it.
    pub level: ApprovalLevel,
    /// The workspace's Always deny list: above every rule of the level, never lent past.
    pub always_deny: Vec<Item>,
    /// The Risk sizes table, for a rule's size condition.
    pub sizes: RiskSizes,
    /// Network entries **Allow once** lent the turn (`https://host`).
    pub lent: Vec<String>,
}

impl NetworkJudge {
    /// What the judge says of `entry`, written as the proxy writes a refused host
    /// (`https://host`, `http://host:8080`, `tcp://host:5432`). An entry that is no item is
    /// refused with no card: nothing could allow it.
    pub fn verdict(&self, entry: &str) -> HostVerdict {
        let Ok(act) = Act::parse(&format!("network:{entry}")) else {
            return HostVerdict::Deny;
        };
        let verdict = self.level.decide(&act, &self.always_deny, &self.sizes);
        if verdict.state == State::Deny {
            return HostVerdict::Deny;
        }
        let lent = self.lent.iter().any(|l| {
            Item::parse(&format!("network:{l}")).is_ok_and(|item| item.covers(act.item()))
        });
        match verdict.state {
            _ if lent => HostVerdict::Allow,
            State::Allow => HostVerdict::Allow,
            State::Ask | State::Deny => HostVerdict::Ask,
        }
    }

    /// Whether `entry` passes now.
    pub fn allows(&self, entry: &str) -> bool {
        self.verdict(entry) == HostVerdict::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission_items::{Preset, Rule, SizeCondition};

    fn judge(preset: Preset) -> NetworkJudge {
        NetworkJudge {
            level: ApprovalLevel::preset(preset),
            always_deny: Vec::new(),
            sizes: RiskSizes::shipped(),
            lent: Vec::new(),
        }
    }

    #[test]
    fn the_level_answers_each_host() {
        assert!(judge(Preset::OnlyMostImportant).allows("https://crates.io"));
        assert_eq!(
            judge(Preset::AskEvery).verdict("https://crates.io"),
            HostVerdict::Ask
        );
        let mut deny = judge(Preset::NeverAsk);
        deny.level.rules.insert(
            0,
            Rule {
                item: Item::parse("network:https://*.evil.example").unwrap(),
                size: SizeCondition::Any,
                state: State::Deny,
                once_a_turn: false,
            },
        );
        assert_eq!(deny.verdict("https://a.evil.example"), HostVerdict::Deny);
        assert!(deny.allows("https://evil.example"));
        assert_eq!(deny.verdict("not a host"), HostVerdict::Deny);
    }

    #[test]
    fn a_lent_host_passes_an_ask_but_never_always_deny() {
        let mut j = judge(Preset::AskEvery);
        j.lent.push("https://crates.io".into());
        assert!(j.allows("https://crates.io"));
        assert_eq!(j.verdict("https://docs.rs"), HostVerdict::Ask);
        j.always_deny
            .push(Item::parse("network:https://crates.io").unwrap());
        assert_eq!(j.verdict("https://crates.io"), HostVerdict::Deny);
    }
}
