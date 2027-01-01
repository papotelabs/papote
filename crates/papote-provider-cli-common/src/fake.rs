//! A CLI for the tests: its lines are plain text, a line `call <id>` announces a tool call.

use crate::cli::Cli;
use crate::launch::{launch, prepare};
use crate::models::{ModelRow, price};
use crate::seen::Announced;
use crate::segment::{Segment, unavailable};
use crate::shared::Shared;
use crate::steps::{Flow, Out, Tracker};
use crate::stream::Parse;
use papote_core::outside::{SegmentRequest, SessionStart};
use papote_core::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use papote_process::{Io, Spec};
use serde_json::json;

pub(crate) struct Fake;

/// A request for a new session, with no tools, running in the scratch folder.
pub(crate) fn request() -> SegmentRequest {
    let ids = papote_core::fakes::CountingIds::default();
    SegmentRequest {
        run: papote_core::ids::RunId::generate(&ids),
        conversation: papote_core::ids::ConversationId::generate(&ids),
        agent: "assistant".into(),
        model: crate::DEFAULT_MODEL.into(),
        effort: None,
        system: String::new(),
        prompt: "hi".into(),
        images: Vec::new(),
        session: SessionStart::New("s".into()),
        working_folder: None,
        tools: Vec::new(),
        budget_micros: None,
        limits: Default::default(),
        slot_wait: Default::default(),
        secret: false,
    }
}

pub(crate) struct FakeParser;

impl Parse for FakeParser {
    type Parsed = String;

    fn line(&self, text: &str) -> Option<String> {
        (!text.trim().is_empty()).then(|| text.trim().to_owned())
    }

    fn announced(parsed: &String) -> Option<Announced> {
        parsed.strip_prefix("call ").map(|id| Announced {
            id: id.to_owned(),
            name: "files__read".to_owned(),
            input: json!({}),
        })
    }
}

#[derive(Default)]
pub(crate) struct FakeSteps {
    pub tracker: Tracker,
    pub started: bool,
    pub last_error: Option<String>,
}

impl Flow for FakeSteps {
    type Parsed = String;

    fn tracker(&mut self) -> &mut Tracker {
        &mut self.tracker
    }

    fn on_parsed(&mut self, parsed: String) -> Vec<Out> {
        let mut out = Vec::new();
        self.started = true;
        self.tracker.open_step(&mut out);
        out.push(Out::model(ProviderEvent::TextDelta(parsed)));
        out
    }

    fn started(&self) -> bool {
        self.started
    }

    fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
}

const FAKE_MODELS: &[ModelRow] = &[
    ("big", "Big", price(4.0, 8.0, 0.4)),
    ("small", "Small", price(1.0, 2.0, 0.1)),
];

impl Cli for Fake {
    const ID: &'static str = "fake-cli";
    const LABEL: &'static str = "Fake CLI";
    const BIN: &'static str = "fake";
    const MODELS: &'static [ModelRow] = FAKE_MODELS;
    const TAKES_EFFORT: bool = true;
    const LOST_SESSION: &'static [&'static str] = &["session not found"];

    type Parsed = String;
    type Parser = FakeParser;
    type Steps = FakeSteps;

    fn resume_id(session: &SessionStart) -> Option<&str> {
        match session {
            SessionStart::Resume(id) => Some(id),
            SessionStart::New(_) => None,
        }
    }

    fn steps(_: &SegmentRequest) -> FakeSteps {
        FakeSteps::default()
    }

    fn classify(words: &str) -> ProviderError {
        ProviderError::new(ProviderErrorKind::Other, words)
    }

    /// Writes one file and starts the configured program, with no arguments.
    async fn start(
        shared: &Shared<Self>,
        request: SegmentRequest,
    ) -> Result<Segment<Self>, ProviderError> {
        let program = shared
            .config
            .program
            .clone()
            .ok_or_else(|| unavailable("no program"))?;
        let ground = prepare(shared, &request).await?;
        let file = ground.runs.join(format!("{}.fake.md", ground.run));
        ground
            .write_files(&request, &[(&file, "text")], "files")
            .await?;
        let spec = |_: &_, _: &_, _: &_| {
            Spec::new(&program)
                .stdin(Io::Piped)
                .stdout(Io::Piped)
                .stderr(Io::Piped)
        };
        launch(ground, request, vec![file], FakeParser, spec).await
    }
}
