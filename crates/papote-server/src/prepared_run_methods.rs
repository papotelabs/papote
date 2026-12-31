//! The params and results of `prepared.render`, `prepared.start` and `prepared.check`: a preset
//! rendered by the core for a start, a conversation made from it whose first message is the
//! rendered text, and the editor's live check of a draft. The calls are in
//! [`crate::prepared_run_calls`].
//!
//! `prepared.render` sends nothing: it answers the text and its parts, or the template's line
//! and message (a `status` of `rendered` or `failed`), so the Start dialog's preview, Test start
//! and Start give the same text. `prepared.start` renders, and when `expect` differs from that
//! text answers `changed` and creates nothing; else it creates the conversation with the
//! preset's setup (never an approval level; what the workspace lacks is left to its defaults)
//! and sends the text as its first message. Codes: `-32602` for a request that is wrong, an
//! input value that does not fit, or (for `prepared.start`) a required input left empty, a
//! draft, or a template that fails, its line and message in the text; `-32001` for an unknown
//! workspace.

use papote_core::choice::ChoicePatch;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::prepared::PlaceNeeds;
use papote_core::prepared_run::EnvUse;
use papote_core::prepared_template::{RenderPart, TemplateUses};
use papote_core::presets::merge::{PreparedPreset, SetupField};
use papote_core::presets::{PresetChange, PresetId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// `prepared.render` and `prepared.start` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PreparedRunParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The preset (`own.<n>` or `<plugin>.<entry>`). Required without `draft`; with one, the
    /// preset it edits (absent: a new one of the person's own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preset: Option<PresetId>,
    /// `prepared.render` only (Test start): the editor's unsaved preset, rendered in place of
    /// the stored one; its place need not be one of the draft's. `prepared.start` refuses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub draft: Option<PresetChange>,
    /// The place it is started from: one of the preset's `places`.
    pub place: String,
    /// The facts the place gives (`message`, `path`…); `workspace` and `plugin` are added when
    /// left out.
    #[serde(default)]
    #[ts(optional, as = "Option<BTreeMap<String, String>>")]
    pub facts: BTreeMap<String, String>,
    /// The values of the declared inputs, by name: a string (text, multi-line, choice), a
    /// boolean (yes/no) or a list of strings. A left-out input takes its default, else is empty.
    #[serde(default)]
    #[ts(type = "Record<string, unknown>", optional)]
    pub inputs: BTreeMap<String, Value>,
    /// `papote.selection`: the text selected in the open tab when started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selection: Option<String>,
    /// `papote.file`: the file open in the focused tab, relative to the workspace folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<String>,
    /// One-off values for `env.*` names the machine lacks, for this start only; never stored.
    #[serde(default)]
    #[ts(optional, as = "Option<BTreeMap<String, String>>")]
    pub env: BTreeMap<String, String>,
    /// The instant of `papote.date` and `papote.time`, as a former render answered it (`at`),
    /// so a start sends the text that render showed; absent: now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub at: Option<String>,
    /// `prepared.start` only: the text the person saw. When the text rendered now differs, the
    /// start answers `changed` and creates nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub expect: Option<String>,
}

/// `prepared.render` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "camelCase")]
#[ts(export)]
pub enum PreparedRenderResult {
    /// The template rendered.
    #[serde(rename_all = "camelCase")]
    Rendered {
        /// The text a start sends.
        text: String,
        /// The runs of `text` by source (env, Papote, the place, the person's input); joined,
        /// they are exactly `text`.
        parts: Vec<RenderPart>,
        /// The instant `papote.date` and `papote.time` were read at: give it back as `at`.
        at: String,
        /// The env names the template used, with whether the machine has each. Never their
        /// values (they are in `text`).
        env: Vec<EnvUse>,
        /// The `papote.*` values the template used.
        papote: BTreeMap<String, String>,
        /// The names of the inputs the template used.
        inputs: Vec<String>,
        /// The required inputs still empty, rendered empty: `prepared.start` refuses them.
        missing_inputs: Vec<String>,
    },
    /// The template failed: a syntax error, a value it reads that is undefined, or an env
    /// variable neither the machine nor the request has (its message names it).
    #[serde(rename_all = "camelCase")]
    Failed {
        /// The line of the template, from 1, when known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        line: Option<usize>,
        /// What is wrong, in a sentence. Never an env value.
        message: String,
        /// Every env name with no value that the template reads without `default`.
        missing_env: Vec<String>,
        /// The required inputs still empty.
        missing_inputs: Vec<String>,
        /// The best preview when only env values are missing (each an empty part marked
        /// `missing`); empty otherwise.
        parts: Vec<RenderPart>,
    },
}

/// `prepared.start` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "camelCase")]
#[ts(export)]
pub enum PreparedStartResult {
    /// The new conversation, its first message sent.
    #[serde(rename_all = "camelCase")]
    Started {
        /// The conversation.
        conversation: ConversationId,
    },
    /// `expect` differs from the text rendered now: nothing was created. Render again and
    /// show the new text.
    Changed,
}

/// `prepared.check` params: the editor's live check of a draft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PreparedCheckParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The preset the draft edits; absent: a new one of the person's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preset: Option<PresetId>,
    /// The preset as the editor has it.
    pub draft: PresetChange,
}

/// `prepared.check` result. It renders with sample values (inputs at their defaults, every
/// other value a placeholder), reads nothing from the machine and writes nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "camelCase")]
#[ts(export)]
pub enum PreparedCheckResult {
    /// It checks: Save and Test start may go.
    #[serde(rename_all = "camelCase")]
    Valid {
        /// The names the template spells out.
        uses: TemplateUses,
        /// Whether it opens the Start dialog (inputs, or an `env.*` name).
        needs_dialog: bool,
        /// The places that lack a fact it names.
        needs: Vec<PlaceNeeds>,
    },
    /// It does not: the line (when known) and what is wrong. A plugin's preset naming `env.*`
    /// is one.
    #[serde(rename_all = "camelCase")]
    Failed {
        /// The line of the template, from 1, when known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        line: Option<usize>,
        /// What is wrong, in a sentence.
        message: String,
    },
}

/// The preset's setup for a new conversation: never an approval level, and without what the
/// workspace lacks (`missing`), which then takes the workspace's default.
pub(crate) fn setup_of(preset: &PreparedPreset) -> ChoicePatch {
    let mut choice = preset.choice.clone().unwrap_or_default();
    choice.approval_mode = None;
    for m in &preset.missing {
        match m.field {
            SetupField::Agent => choice.agent = None,
            SetupField::Provider => choice.provider = None,
            SetupField::Model => choice.model = None,
        }
    }
    choice
}
