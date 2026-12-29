//! One segment: one `gemini` process, from its start to its `result` line
//! ([`papote_provider_cli_common::segment`]). Starting one writes its settings and instructions
//! files, deleted with the segment.

use crate::Gemini;
use crate::command::{Setup, allowed_env, segment_spec, settings};
use crate::parse::Parser;
use papote_core::outside::SegmentRequest;
use papote_core::provider::ProviderError;
use papote_provider_cli_common::launch::{Ground, launch, prepare};
use papote_provider_cli_common::segment::{Segment, unavailable};
use papote_provider_cli_common::shared::Shared;

/// Starts a segment: the endpoint's route, the settings and instructions files, then the
/// process, the prompt on its stdin.
pub(crate) async fn start(
    shared: &Shared<Gemini>,
    request: SegmentRequest,
) -> Result<Segment<Gemini>, ProviderError> {
    let Some(program) = shared.config.program.clone() else {
        return Err(unavailable(
            "gemini was not found: install Gemini CLI (`npm install -g @google/gemini-cli`), \
             sign in once by running `gemini`, then press Detect in Settings › Providers & models",
        ));
    };
    let ground = prepare(shared, &request).await?;
    let settings_file = ground.runs.join(format!("{}.settings.json", ground.run));
    // Instructions hold no secret: a file in the app's folder, deleted with the settings.
    let system_file = ground.runs.join(format!("{}.system.md", ground.run));
    let config = settings(ground.endpoint.port(), &ground.run).to_string();
    ground
        .write_files(
            &request,
            &[(&system_file, &request.system), (&settings_file, &config)],
            "files",
        )
        .await?;

    let parser = Parser::new(request.tools.iter().map(|t| t.name.clone()).collect());
    let spec = |ground: &Ground<Gemini>, request: &SegmentRequest, credential: &str| {
        let env = allowed_env(std::env::vars_os());
        segment_spec(
            request,
            &Setup {
                program: &program,
                settings: &settings_file,
                system_file: &system_file,
                folder: &ground.folder,
                env: &env,
                credential,
            },
        )
    };
    let files = vec![settings_file.clone(), system_file.clone()];
    launch(ground, request, files, parser, spec).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::tests::request;
    use papote_core::outside::SessionStart;
    use papote_provider_cli_common::Config;

    #[tokio::test]
    async fn the_cli_runs_in_its_own_scratch_folder_even_when_the_request_names_one() {
        let data = tempfile::tempdir().unwrap();
        let repo = data.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let shared = Shared::<Gemini>::new(Config::new(None, data.path().to_owned()));
        let mut asked = request(SessionStart::New("s".into()), crate::DEFAULT_MODEL);
        asked.working_folder = Some(repo.to_string_lossy().into_owned());

        let ground = prepare(&shared, &asked).await.unwrap();
        let scratch = data.path().join(crate::PROVIDER).join("home");
        assert_eq!(ground.folder, scratch, "never the working folder");
        ground.write_files(&asked, &[], "files").await.unwrap();
        assert!(scratch.is_dir(), "the scratch folder is made for it");
    }
}
