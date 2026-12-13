//! Running a checked command and making its result (wiki: Core tools and cards ›
//! `papote.run_trimmed` › Result; Token savings › 1–3). The raw output is **saved first** under
//! its output id, whatever happens next; then `rtk` gets it unless `raw` is set; the first line
//! says what the model reads, with the real exit code and the core's own line counts; anything
//! over the cap is cut to head and tail. A non-zero exit is not an error; what stopped the
//! program running (it could not start, its path is gone, the timeout) is. Hosts the proxy
//! refused the command raise `permission-refused` (network, plugin `papote`).
//!
//! This awaits the program while the turn stays `working`: the loop races it against Stop,
//! and dropping it kills the process tree.

use super::command::CommandPlan;
use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::Card;
use crate::command::compact::{
    Numbering, Shown, cut, first_line, judge, line_count, rtk_filter, thousands,
};
use crate::command::input::RUN_TRIMMED;
use crate::command::output::NewOutput;
use crate::command::runner::CommandFinished;
use crate::command::{CommandLimits, CommandPorts};
use crate::ids::ToolCallId;
use crate::message::CommandMeta;
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::names::GrantOwner;
use crate::plugin::refused::{Refusal, RefusedResource};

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
        let CommandPlan {
            request,
            argv,
            raw,
            limits,
            never_ask,
        } = plan;
        let timeout = request.timeout;
        let program = request.program.clone();
        let workspace = request.workspace.clone();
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
            match (finished.timed_out, never_ask) {
                (true, true) => Some("timed out; programs.never-ask".to_owned()),
                (true, false) => Some("timed out".to_owned()),
                (false, true) => Some("programs.never-ask".to_owned()),
                (false, false) => None,
            },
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
        let mut content = if finished.timed_out {
            format!(
                "[timed out after {} s: the process tree was killed · {} lines · output \
                 {output}]\n{}",
                timeout.as_secs(),
                thousands(line_count(&text)),
                cut(&text, output.as_str(), &limits, Numbering::Saved)
            )
        } else {
            let shown = self.shown(&ports, &argv, raw, &text).await;
            let (body, numbering) = match &shown {
                Shown::Compacted(c) => (c.as_str(), Numbering::Compacted),
                Shown::Raw(_) => (text.as_str(), Numbering::Saved),
            };
            let first = first_line(&shown, &text, finished.exit_code, output.as_str());
            let body = body.trim_end_matches(['\n', '\r']);
            let body = cut(body, output.as_str(), &limits, numbering);
            if body.is_empty() {
                first
            } else {
                format!("{first}\n{body}")
            }
        };
        let refusals: Vec<Refusal> = finished
            .refused_hosts
            .iter()
            .map(|host| Refusal {
                plugin: GrantOwner::core(),
                resource: RefusedResource::Network,
                target: host.clone(),
                access: None,
            })
            .filter(|r| r.addition().is_ok())
            .collect();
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

    /// What the model reads of `text`: `rtk`'s compaction when it has a filter and the core
    /// judges the result a real one; the raw text, and why, otherwise.
    async fn shown(&self, ports: &CommandPorts, argv: &[String], raw: bool, text: &str) -> Shown {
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
            Ok(compacted) => judge(program, text, &compacted),
            Err(e) => Shown::Raw(e.to_string()),
        }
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
