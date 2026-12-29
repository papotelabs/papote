//! One segment: one `codex exec --json` process, from its start to its `turn.completed` line
//! ([`papote_provider_cli_common::segment`]). Starting one writes its instructions file, deleted
//! with the segment.

use crate::Codex;
use crate::command::{Setup, allowed_env, is_batch, segment_spec};
use crate::parse::Parser;
use papote_core::outside::SegmentRequest;
use papote_core::provider::ProviderError;
use papote_provider_cli_common::launch::{Ground, launch, prepare};
use papote_provider_cli_common::segment::{Segment, unavailable};
use papote_provider_cli_common::shared::Shared;

/// Starts a segment: the endpoint's route and the instructions file, then the process, the
/// prompt on its stdin.
pub(crate) async fn start(
    shared: &Shared<Codex>,
    request: SegmentRequest,
) -> Result<Segment<Codex>, ProviderError> {
    let Some(program) = shared.config.program.clone() else {
        return Err(unavailable(
            "codex was not found: install Codex CLI (`npm install -g @openai/codex`), sign in \
             once with `codex login`, then press Detect in Settings › Providers & models",
        ));
    };
    if is_batch(&program) {
        return Err(unavailable(format!(
            "{} is a batch launcher, which Papote does not start: set PAPOTE_CODEX_PATH to \
             codex.exe",
            program.display()
        )));
    }
    let ground = prepare(shared, &request).await?;
    // Instructions hold no secret: a file in the app's folder, deleted with the segment.
    let instructions = ground.runs.join(format!("{}.instructions.md", ground.run));
    ground
        .write_files(
            &request,
            &[(&instructions, &request.system)],
            "instructions",
        )
        .await?;

    let tools = request.tools.iter().map(|t| t.name.clone()).collect();
    let prefix = format!(
        "codex-{}-",
        papote_provider_cli_common::random_hex(6).unwrap_or_default()
    );
    let parser = Parser::new(tools, prefix);
    let spec = |ground: &Ground<Codex>, request: &SegmentRequest, credential: &str| {
        let env = allowed_env(std::env::vars_os());
        segment_spec(
            request,
            &Setup {
                program: &program,
                port: ground.endpoint.port(),
                run: &ground.run,
                instructions: &instructions,
                folder: &ground.folder,
                env: &env,
                credential,
            },
        )
    };
    launch(ground, request, vec![instructions.clone()], parser, spec).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::outside::SegmentEvent;
    use papote_core::provider::ProviderErrorKind;
    use papote_provider_cli_common::segment::early_end;

    fn early(
        resuming: bool,
        started: bool,
        last_error: Option<&str>,
        stderr: &str,
    ) -> Result<SegmentEvent, ProviderError> {
        let mut steps = crate::steps::Steps::default();
        steps.started = started;
        steps.last_error = last_error.map(str::to_owned);
        early_end::<Codex>(&steps, resuming, stderr)
    }

    #[test]
    fn a_resumed_thread_the_cli_lost_is_a_lost_session_before_it_starts_only() {
        let said = "Error: no rollout found for thread id 0199a213";
        assert!(matches!(
            early(true, false, None, said),
            Ok(SegmentEvent::SessionLost)
        ));
        let Err(e) = early(true, true, None, said) else {
            panic!("a started thread is not lost");
        };
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        let Err(e) = early(false, false, None, said) else {
            panic!("a new thread is not lost");
        };
        assert!(e.message.contains("no rollout found"), "{}", e.message);
    }

    #[test]
    fn an_early_end_says_the_last_stream_error_else_stderr() {
        let Err(e) = early(false, true, Some("You've hit your usage limit."), "noise") else {
            panic!("a failure");
        };
        assert_eq!(e.kind, ProviderErrorKind::RateLimit);
        assert_eq!(
            e.message,
            "Codex CLI ended without a result: You've hit your usage limit."
        );
        let Err(e) = early(false, false, None, "Error: Not logged in") else {
            panic!("a failure");
        };
        assert_eq!(e.kind, ProviderErrorKind::Authentication);
        let Err(e) = early(false, false, None, "") else {
            panic!("a failure");
        };
        assert_eq!(
            (e.kind, e.message.as_str()),
            (
                ProviderErrorKind::Unavailable,
                "Codex CLI ended without a result"
            )
        );
    }
}
