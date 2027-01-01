//! Running a checked command and making its result (wiki: Core tools and cards ›
//! `papote.run_trimmed` › Result; Token savings › 1–3). The raw output is **saved first** under
//! its output id, whatever happens next; then, unless `raw` is set, a Vitest run is summed up by
//! the core itself and any other output goes to `rtk`; the first line says what the model
//! reads, with the real exit code and the core's own line counts; anything over the cap is cut
//! to head and tail, and colour codes are removed from whatever is shown. A non-zero exit is
//! not an error; what stopped the program running (it could not start, its path is gone, the
//! timeout) is. A failed run whose output says a program it started by name was not found gets
//! one hint line after its body ([`crate::command::missing`]), never saved with the output.
//!
//! Hosts the proxy refused the command: one the conversation's level would ask about raises
//! `permission-refused` (network, plugin `papote`) after the run, whose **Always allow** and
//! **Never** write the level and the Always deny list ([`super::level_answer`]); one the level
//! or Always deny refuses gets a line saying so, with no card. Refusals to the local machine
//! (`127.0.0.1`, `[::1]`, `localhost`) fold per scheme and host into one card whose item is the
//! port glob `network:<scheme>://<host>:*` ([`crate::plugin::loopback`]): a test server's port
//! changes at every run.
//!
//! This awaits the program while the turn stays `working`: the loop races it against Stop,
//! and dropping it kills the process tree.

use super::command::{CommandPlan, refused_text};
use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::Card;
use crate::command::ansi::strip;
use crate::command::compact::{
    Numbering, Shown, cut, first_line, guard, judge, line_count, rtk_filter, thousands,
};
use crate::command::input::RUN_TRIMMED;
use crate::command::missing::{missing_program_hint, same_program};
use crate::command::output::NewOutput;
use crate::command::reach::HostVerdict;
use crate::command::runner::CommandFinished;
use crate::command::vitest;
use crate::command::{CommandLimits, CommandPorts};
use crate::ids::ToolCallId;
use crate::message::CommandMeta;
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::loopback;
use crate::plugin::names::GrantOwner;
use crate::plugin::permissions::HostOs;
use crate::plugin::refused::{Refusal, RefusedResource};

/// What a secret conversation is told when it calls a command.
pub(super) const SECRET_REFUSED: &str = "commands are not available in a secret conversation: \
     their output would be saved on disk and their run recorded in Activity";

/// A command's result, with what the message keeps of it.
pub(super) struct Ran {
    pub content: String,
    pub is_error: bool,
    pub cards: Vec<Card>,
    pub meta: Option<CommandMeta>,
}

impl Engine {
    /// Runs `plan` for call `id` of `run`. A store failure is the engine's error; anything
    /// that went wrong with the program is the call's error result.
    pub(super) async fn run_command(
        &self,
        run: &Run,
        id: &ToolCallId,
        plan: CommandPlan,
    ) -> Result<Ran, EngineError> {
        let Some(ports) = self.commands.clone() else {
            return Ok(error(format!("unknown tool: {RUN_TRIMMED}")));
        };
        // A command's output is saved on disk and its run is an Activity entry: neither is
        // allowed for a secret conversation, which keeps nothing but in memory.
        if run.conv.secret {
            return Ok(error(SECRET_REFUSED.to_owned()));
        }
        let CommandPlan {
            request,
            argv,
            raw,
            limits,
        } = plan;
        let timeout = request.timeout;
        let program = request.program.clone();
        let workspace = request.workspace.clone();
        let hosts = request.hosts.clone();
        let finished = ports.runner.run(request).await;
        let report = |outcome, reason| {
            ports.runner.report(Activity::one(
                workspace.clone(),
                GrantOwner::core(),
                ActivityInterface::Process,
                program.clone(),
                outcome,
                0,
                reason,
            ));
        };
        let finished = match finished {
            Ok(f) => f,
            Err(e) => {
                report(ActivityOutcome::Failed, Some(e.to_string()));
                return Ok(error(e.to_string()));
            }
        };
        report(
            if finished.timed_out {
                ActivityOutcome::Failed
            } else {
                ActivityOutcome::Allowed
            },
            finished.timed_out.then(|| "timed out".to_owned()),
        );
        let text = saved_text(&finished, &limits);
        let output = ports
            .outputs
            .save_output(NewOutput {
                conversation: run.conv.id.clone(),
                argv: argv.clone(),
                exit_code: finished.exit_code,
                text: text.clone(),
                created_at: self.ports.clock.now(),
            })
            .await?;
        self.prune_outputs_logged(&workspace).await;
        // What the model reads never holds colour codes; the saved text keeps them.
        let plain = strip(&text);
        let mut content = if finished.timed_out {
            format!(
                "[timed out after {} s: the process tree was killed · {} lines · output \
                 {output}]\n{}",
                timeout.as_secs(),
                thousands(line_count(&text)),
                cut(&plain, output.as_str(), &limits, Numbering::Saved)
            )
        } else {
            let exit_code = finished.exit_code;
            let shown = match own_digest(raw, &plain, exit_code, output.as_str(), &limits) {
                Some(shown) => shown,
                None => self.shown(&ports, &argv, raw, &text, exit_code).await,
            };
            let (body, numbering) = match &shown {
                Shown::Compacted(c) => (c.as_str(), Numbering::Compacted),
                Shown::Raw(_) => (plain.as_ref(), Numbering::Saved),
            };
            let first = first_line(&shown, &text, finished.exit_code, output.as_str());
            let body = body.trim_end_matches(['\n', '\r']);
            let body = cut(body, output.as_str(), &limits, numbering);
            let mut content = if body.is_empty() {
                first
            } else {
                format!("{first}\n{body}")
            };
            // Read from the whole output, so neither compaction nor the cut hides it.
            if let Some(hint) = self.missing_hint(run, exit_code, &plain) {
                content.push('\n');
                content.push_str(&hint);
            }
            content
        };
        // A host the level refuses gets a line; one it would ask about, a card after the run.
        // Hosts of the local machine fold per scheme and host into one `:*` item, so a test
        // server on a random port raises one card, not one per port.
        let mut refusals: Vec<Refusal> = Vec::new();
        let mut denied: Vec<String> = Vec::new();
        let mut asked: Vec<&String> = Vec::new();
        for host in &finished.refused_hosts {
            if hosts.verdict(host) != HostVerdict::Deny {
                asked.push(host);
                continue;
            }
            let folded = loopback::fold([host]);
            if folded.iter().any(|f| denied.contains(f)) {
                continue;
            }
            // The line names the folded item (`:*`), not the one port that was met first.
            let shown_item = format!("network:{}", folded.first().unwrap_or(host));
            denied.extend(folded);
            let verdict = self.judge(run, &format!("network:{host}"));
            content.push('\n');
            let level = run.level_here();
            content.push_str(&refused_text(&level.level.name, &verdict, &shown_item));
        }
        for target in loopback::fold(asked) {
            let refusal = Refusal {
                plugin: GrantOwner::core(),
                resource: RefusedResource::Network,
                target,
                access: None,
            };
            if refusal.addition().is_ok() {
                refusals.push(refusal);
            }
        }
        let mut cards = Vec::new();
        if let Some((text, raised)) = self.refused_cards(run, id, RUN_TRIMMED, refusals).await? {
            content.push('\n');
            content.push_str(&text);
            cards = raised;
        }
        Ok(Ran {
            content,
            is_error: finished.timed_out,
            cards,
            meta: Some(CommandMeta {
                argv,
                exit_code: finished.exit_code,
                output,
            }),
        })
    }
    /// The hint for a run that ended with a non-zero `exit_code` and whose output `plain` says
    /// a program it started by name was not found, unless that program is one this
    /// conversation already ran (the hint would be wrong for it). Shown only, never saved.
    fn missing_hint(&self, run: &Run, exit_code: Option<i32>, plain: &str) -> Option<String> {
        if exit_code.is_none_or(|code| code == 0) {
            return None;
        }
        let ran = self.permits().core_programs(&run.conv.id);
        let os = HostOs::current();
        missing_program_hint(plain, |name| {
            ran.iter().any(|(done, _)| same_program(done, name, os))
        })
    }

    /// What the model reads of `text`: `rtk`'s compaction when it has a filter and the core
    /// judges the result a real one, and no pass when the program failed; the raw text, and
    /// why, otherwise.
    async fn shown(
        &self,
        ports: &CommandPorts,
        argv: &[String],
        raw: bool,
        text: &str,
        exit_code: Option<i32>,
    ) -> Shown {
        if raw {
            return Shown::Raw("raw output asked".into());
        }
        if text.trim().is_empty() {
            return Shown::Raw("no output".into());
        }
        let program = &argv[0];
        let Some(filter) = rtk_filter(argv) else {
            return Shown::Raw(format!("no rtk filter for \"{program}\""));
        };
        match ports.compactor.compact(filter, text).await {
            Ok(compacted) => {
                let judged = judge(program, text, &strip(&compacted));
                guard(judged, filter, program, exit_code)
            }
            Err(e) => Shown::Raw(e.to_string()),
        }
    }
}

/// What Papote's own reading of `plain` gives, before `rtk` is asked: the digest of a Vitest
/// run, or the raw output and why when the run cannot be summed up safely. `None` for any
/// other output, and when the raw output was asked.
fn own_digest(
    raw: bool,
    plain: &str,
    exit_code: Option<i32>,
    output: &str,
    limits: &CommandLimits,
) -> Option<Shown> {
    if raw {
        return None;
    }
    let budget = vitest::Budget {
        chars: limits.digest_chars(),
        lines: limits.result_lines,
    };
    let reader = format!("papote.read_output {output}");
    match vitest::read(plain, exit_code, &reader, budget) {
        vitest::Read::NotVitest => None,
        vitest::Read::Doubt(why) => Some(Shown::Raw(why)),
        vitest::Read::Digest(digest) => Some(Shown::Compacted(digest)),
    }
}

fn error(content: String) -> Ran {
    Ran {
        content,
        is_error: true,
        cards: Vec::new(),
        meta: None,
    }
}

/// The text saved for a run: standard output, then standard error, each as kept, with a line
/// saying how much the per-stream cap dropped.
fn saved_text(f: &CommandFinished, limits: &CommandLimits) -> String {
    let mut text = f.stdout.clone();
    let mut add = |part: &str| {
        if part.is_empty() {
            return;
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(part);
    };
    add(&f.stderr);
    let kept = size(limits.max_output);
    let (out, err) = f.dropped;
    if out > 0 {
        add(&format!(
            "[… {out} bytes of standard output dropped past the {kept} kept]"
        ));
    }
    if err > 0 {
        add(&format!(
            "[… {err} bytes of standard error dropped past the {kept} kept]"
        ));
    }
    text
}

/// `bytes` as the person reads a cap: whole MiB or KiB when it is one, else bytes.
fn size(bytes: usize) -> String {
    const KIB: usize = 1024;
    const MIB: usize = 1024 * KIB;
    if bytes >= MIB && bytes.is_multiple_of(MIB) {
        format!("{} MiB", bytes / MIB)
    } else if bytes >= KIB && bytes.is_multiple_of(KIB) {
        format!("{} KiB", bytes / KIB)
    } else {
        format!("{bytes} bytes")
    }
}

#[cfg(test)]
mod tests {
    use super::size;

    #[test]
    fn a_cap_under_a_mib_is_not_shown_as_0_mib() {
        assert_eq!(size(4 * 1024 * 1024), "4 MiB");
        assert_eq!(size(512 * 1024), "512 KiB");
        assert_eq!(size(1000), "1000 bytes");
        assert_eq!(size(3 * 1024 * 1024 / 2), "1536 KiB");
    }
}
