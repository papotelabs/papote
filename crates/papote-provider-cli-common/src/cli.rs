//! What differs between the CLIs that [`crate::CliProvider`] runs: a [`Cli`] says the names,
//! the models, how the CLI's lines are read and how its segment starts. The endpoint they
//! share matches a call to the stream by order ([`ByOrder`]).

use crate::mcp::{Answer, Dialect, Endpoint, Route, result_reply};
use crate::models::ModelRow;
use crate::seen::{Seen, call_by_order};
use crate::segment::Segment;
use crate::shared::Shared;
use crate::steps::Flow;
use crate::stream::{Item, Parse};
use hyper::Response;
use papote_core::outside::{SegmentRequest, SessionStart, ToolRequest};
use papote_core::provider::ProviderError;
use serde_json::Value;
use std::future::Future;
use std::marker::PhantomData;
use std::sync::Arc;

/// An outside agent CLI run per segment, its stream carrying no call id.
pub trait Cli: Sized + Send + Sync + 'static {
    /// The provider id, as in `codex/<model>`; also the name of the CLI's folder in the data
    /// folder and its name in logs.
    const ID: &'static str;
    /// The provider's display name.
    const LABEL: &'static str;
    /// The program's name.
    const BIN: &'static str;
    /// The models offered, most expensive first: the first prices any model not listed.
    const MODELS: &'static [ModelRow];
    /// The models take an effort.
    const TAKES_EFFORT: bool;
    /// Words of the CLI's complaint about a session to resume that it does not have
    /// (lowercase).
    const LOST_SESSION: &'static [&'static str];
    /// The CLI runs in the request's working folder. A CLI that reads files of the folder it
    /// runs in which Papote's settings do not override (and so lets a cloned repository steer
    /// it) turns this off: it then always runs in its scratch folder
    /// (`<data_dir>/<ID>/home`), and Papote's tools still act on the working folder.
    const RUNS_IN_WORKING_FOLDER: bool = true;

    /// What a stdout line says.
    type Parsed: Send + 'static;
    /// The reader of the stdout lines.
    type Parser: Parse<Parsed = Self::Parsed>;
    /// The steps read from what the lines say.
    type Steps: Flow<Parsed = Self::Parsed>;

    /// The session to resume: none for a new one, nor for the stand-in id of a session the
    /// CLI never named ([`crate::PENDING`]).
    fn resume_id(session: &SessionStart) -> Option<&str>;

    /// The steps of the segment `request` starts.
    fn steps(request: &SegmentRequest) -> Self::Steps;

    /// The kind of a failure the CLI reported, from its words.
    fn classify(words: &str) -> ProviderError;

    /// Starts a segment: [`crate::launch::prepare`], the CLI's own files, then
    /// [`crate::launch::launch`].
    fn start(
        shared: &Shared<Self>,
        request: SegmentRequest,
    ) -> impl Future<Output = Result<Segment<Self>, ProviderError>> + Send;
}

/// The endpoint's dialect for a CLI that sends no id of its own with a call: the call is
/// matched to the stream by order ([`crate::seen`]).
pub struct ByOrder<C>(PhantomData<fn() -> C>);

impl<C> Default for ByOrder<C> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

/// What a route holds besides the shared part.
#[derive(Default)]
pub struct Extras {
    /// The calls announced on its stream.
    pub seen: Arc<Seen>,
}

/// The endpoint of a CLI.
pub type CliEndpoint<C> = Endpoint<ByOrder<C>>;

/// One live segment's route.
pub type CliRoute<C> = Route<ByOrder<C>>;

impl<C: Cli> Dialect for ByOrder<C> {
    type Extra = Extras;
    type Event = Item<C::Parsed>;
    const CLI: &'static str = C::ID;

    fn request(request: ToolRequest) -> Self::Event {
        Item::Request(request)
    }

    async fn tools_call(
        &self,
        route: Arc<CliRoute<C>>,
        id: Value,
        params: Value,
        _streams: bool,
    ) -> Response<Answer> {
        result_reply(&id, call_by_order(&route, &route.seen, &params).await)
    }
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
