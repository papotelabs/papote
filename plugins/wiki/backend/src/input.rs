//! A doc as the tab's handlers and the agent's tools send it: [`DocInput`] to create, [`DocEdit`]
//! to change the fields given. A source that is not one of the
//! three kinds is named by its place in the list; the old `files` array of paths is still taken as
//! file sources, ahead of `sources`.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::doc::{DocDetails, Source};
use crate::store::DocChange;

/// A doc to create. Only the name is required.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub dir: String,
    #[serde(default, deserialize_with = "sources_each_named")]
    pub sources: Vec<Source>,
    /// The old way to list sources, when they were only files: each is a file source, ahead of
    /// `sources`. Kept working for agents and prompts written for it.
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub documentation: String,
}

impl From<DocInput> for DocDetails {
    fn from(input: DocInput) -> Self {
        Self {
            name: input.name,
            description: input.description,
            dir: input.dir,
            sources: with_files(input.files, input.sources),
            documentation: input.documentation,
        }
    }
}

/// An edit: the fields present are changed, the ones absent (or null) kept. Unknown fields are
/// refused, so a misspelt field fails loudly instead of being an edit that changes nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocEdit {
    pub name: Option<String>,
    pub description: Option<String>,
    pub dir: Option<String>,
    #[serde(default, deserialize_with = "optional_sources_each_named")]
    pub sources: Option<Vec<Source>>,
    /// The old way to give sources: see [`DocInput::files`].
    pub files: Option<Vec<String>>,
    pub documentation: Option<String>,
}

impl From<DocEdit> for DocChange {
    fn from(edit: DocEdit) -> Self {
        // Either field replaces the list; naming neither keeps it.
        let sources = match (edit.files, edit.sources) {
            (None, None) => None,
            (files, sources) => Some(with_files(files.unwrap_or_default(), sources.unwrap_or_default())),
        };
        Self {
            name: edit.name,
            description: edit.description,
            dir: edit.dir,
            sources,
            documentation: edit.documentation,
        }
    }
}

/// `value` read as `T`, saying `invalid arguments: …` when it is not one.
pub fn parse<T: for<'de> Deserialize<'de>>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("invalid arguments: {error}"))
}

/// `files` as file sources, then `sources`.
fn with_files(files: Vec<String>, sources: Vec<Source>) -> Vec<Source> {
    files.into_iter().map(|path| Source::File { path }).chain(sources).collect()
}

/// Reads a list of sources one by one, so that a source that is not one of the three kinds is
/// named by its place in the list; `serde_json` alone would only say what it expected.
fn sources_each_named<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Source>, D::Error> {
    named(Vec::<Value>::deserialize(deserializer)?).map_err(D::Error::custom)
}

/// [`sources_each_named`] for a field that may be absent or null.
fn optional_sources_each_named<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<Source>>, D::Error> {
    Option::<Vec<Value>>::deserialize(deserializer)?
        .map(named)
        .transpose()
        .map_err(D::Error::custom)
}

fn named(values: Vec<Value>) -> Result<Vec<Source>, String> {
    values
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            serde_json::from_value(value).map_err(|error| {
                format!(
                    "source {} is not a file ({{\"kind\":\"file\",\"path\":…}}), a url ({{\"kind\":\"url\",\"url\":…}}) or a text ({{\"kind\":\"text\",\"text\":…}}): {error}",
                    index + 1
                )
            })
        })
        .collect()
}
