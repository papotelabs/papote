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
    /// Network entries **Allow once** lent the turn (`https://host`; `http://127.0.0.1:*` for a
    /// loopback host, whose refusals fold per host into one port glob).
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

    fn row(item: &str, state: State) -> Rule {
        Rule {
            item: Item::parse(item).unwrap(),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        }
    }

    #[test]
    fn every_shipped_level_that_asks_asks_about_a_host_no_row_names() {
        for preset in Preset::ALL {
            let expected = match preset {
                Preset::NeverAsk => HostVerdict::Allow,
                _ => HostVerdict::Ask,
            };
            assert_eq!(
                judge(preset).verdict("https://crates.io"),
                expected,
                "{preset:?}"
            );
        }
    }

    #[test]
    fn the_level_answers_each_host() {
        let mut j = judge(Preset::OnlyMostImportant);
        // As Always allow writes it: at index 0, above `network:*` → Ask.
        j.level
            .rules
            .insert(0, row("network:https://crates.io", State::Allow));
        j.level
            .rules
            .insert(0, row("network:https://*.evil.example", State::Deny));
        assert!(j.allows("https://crates.io"));
        assert_eq!(j.verdict("https://a.evil.example"), HostVerdict::Deny);
        assert_eq!(j.verdict("https://evil.example"), HostVerdict::Ask);
        assert_eq!(j.verdict("not a host"), HostVerdict::Deny);
        let mut open = judge(Preset::NeverAsk);
        open.level
            .rules
            .push(row("network:https://*.evil.example", State::Deny));
        assert!(open.allows("https://crates.io"), "a level without the row");
        assert_eq!(open.verdict("https://a.evil.example"), HostVerdict::Deny);
    }

    #[test]
    fn an_allow_row_with_a_port_glob_covers_every_port_of_that_host_and_scheme_only() {
        for host in ["127.0.0.1", "localhost", "[::1]"] {
            let mut j = judge(Preset::AskEvery);
            j.level
                .rules
                .insert(0, row(&format!("network:http://{host}:*"), State::Allow));
            for port in [1, 80, 5123, 54321, 65535] {
                assert!(j.allows(&format!("http://{host}:{port}")), "{host}:{port}");
            }
            assert!(j.allows(&format!("http://{host}")), "{host} on port 80");
            assert_eq!(
                j.verdict(&format!("https://{host}:5123")),
                HostVerdict::Ask,
                "another scheme"
            );
            assert_eq!(j.verdict("http://127.0.0.2:5123"), HostVerdict::Ask);
        }
    }

    #[test]
    fn a_deny_row_or_always_deny_wins_over_the_port_glob_allow() {
        let mut j = judge(Preset::AskEvery);
        j.level
            .rules
            .insert(0, row("network:http://127.0.0.1:*", State::Allow));
        j.level
            .rules
            .insert(0, row("network:http://127.0.0.1:*", State::Deny));
        assert_eq!(j.verdict("http://127.0.0.1:5123"), HostVerdict::Deny);
        let mut k = judge(Preset::AskEvery);
        k.level
            .rules
            .insert(0, row("network:http://[::1]:*", State::Allow));
        k.always_deny
            .push(Item::parse("network:http://[::1]:*").unwrap());
        k.lent.push("http://[::1]:*".into());
        assert_eq!(k.verdict("http://[::1]:5123"), HostVerdict::Deny);
    }

    #[test]
    fn a_lent_port_glob_covers_every_port_of_its_host() {
        let mut j = judge(Preset::AskEvery);
        j.lent.push("http://127.0.0.1:*".into());
        assert!(j.allows("http://127.0.0.1:5123"));
        assert!(j.allows("http://127.0.0.1:61997"));
        assert_eq!(j.verdict("https://127.0.0.1:5123"), HostVerdict::Ask);
        assert_eq!(j.verdict("http://localhost:5123"), HostVerdict::Ask);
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
