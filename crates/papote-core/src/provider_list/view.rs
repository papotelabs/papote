//! The page's rows: the default first, then Anthropic, Claude Code, Codex, Gemini CLI, OpenAI,
//! Mistral, Mammouth, Ollama (always listed; not configured when nothing answered), the demo
//! last, and only when it is offered.

use super::decide::{key_names, ollama_line};
use super::{
    ApiKeyCheck, ApiKeyFound, Decision, Detection, Force, KeyFound, ProviderProblem, ProviderState,
    ProviderStatus, ProvidersView, can_be_default,
};
use crate::choice::{ProviderKind, ProviderOption};
use crate::provider_pick::Picked;
use crate::time::Timestamp;

/// What a view is made of.
pub struct Listing<'a> {
    /// The last detection.
    pub detection: &'a Detection,
    /// The default and the providers offered, made from it.
    pub decision: &'a Decision,
    /// The engine's options (its set), for the models of each provider it offers.
    pub options: &'a [ProviderOption],
    /// When the detection ended; `None` before the first.
    pub detected_at: Option<Timestamp>,
    /// The force in effect, if any.
    pub force: Option<&'a Force>,
    /// The person's saved default, as saved.
    pub saved: Option<&'a str>,
}

/// The view of `listing`.
pub fn view(listing: &Listing<'_>) -> ProvidersView {
    let d = listing.detection;
    let offered = |p: Picked| listing.decision.offered.contains(&p);
    // Anthropic, Claude Code, Codex and Gemini CLI (the demo's row is made apart, below). A forced
    // default that cannot run is offered too, and its row says it is not configured.
    let state_of = |p: Picked| {
        if can_be_default(p, d, false) {
            ProviderState::Available
        } else {
            ProviderState::NotConfigured
        }
    };
    let mut rows = vec![
        row(
            listing,
            Picked::Anthropic,
            state_of(Picked::Anthropic),
            anthropic(d),
        ),
        row(
            listing,
            Picked::ClaudeCode,
            state_of(Picked::ClaudeCode),
            d.claude.line(),
        ),
        row(
            listing,
            Picked::Codex,
            state_of(Picked::Codex),
            d.codex.line(),
        ),
        row(
            listing,
            Picked::GeminiCli,
            state_of(Picked::GeminiCli),
            d.gemini.line(),
        ),
    ];
    for keyed in [Picked::OpenAi, Picked::Mistral, Picked::Mammouth] {
        rows.push(row(listing, keyed, state_of(keyed), keyed_detail(keyed, d)));
    }
    rows.push(row(
        listing,
        Picked::Ollama,
        state_of(Picked::Ollama),
        ollama_line(d),
    ));
    if offered(Picked::Demo) {
        let detail = "the local stand-in: it echoes, with no key and no cost".to_owned();
        rows.push(row(listing, Picked::Demo, ProviderState::Available, detail));
    }
    if let Some(at) = rows.iter().position(|r| r.is_default) {
        let default = rows.remove(at);
        rows.insert(0, default);
    }
    ProvidersView {
        providers: rows,
        detected_at: listing.detected_at,
        forced_by: listing.force.map(|f| f.by),
        saved_default: listing.saved.map(str::to_owned),
    }
}

fn anthropic(d: &Detection) -> String {
    let found = match d.anthropic_key {
        ApiKeyFound::Stored => "an API key is saved in Papote's secret store",
        ApiKeyFound::Env => "ANTHROPIC_API_KEY is set",
        ApiKeyFound::Locked => {
            return "the secret store is locked and ANTHROPIC_API_KEY is not set".to_owned();
        }
        ApiKeyFound::Missing => {
            return "no API key saved in Papote and ANTHROPIC_API_KEY is not set".to_owned();
        }
    };
    match &d.anthropic_check {
        ApiKeyCheck::NotChecked => format!("{found} (not checked)"),
        ApiKeyCheck::Accepted => format!("{found}; the Anthropic API accepted it"),
        ApiKeyCheck::Refused(why) => {
            format!("{found}, but the Anthropic API refused the key: {why}")
        }
    }
}

/// The row line of a key-based provider on an OpenAI-compatible API, in the Anthropic row's
/// words: where its key was found (never the key), then what its model list said.
fn keyed_detail(p: Picked, d: &Detection) -> String {
    let (Some((variable, plugin)), Some(check)) = (key_names(p), d.keyed(p)) else {
        return String::new();
    };
    let found = match check.key {
        KeyFound::None => {
            return format!("{variable} is not set, nor the {plugin} plugin's API key");
        }
        KeyFound::Locked => {
            return format!("{variable} is not set and the secret store is locked");
        }
        KeyFound::Env => format!("{variable} is set"),
        KeyFound::Secret => format!("the {plugin} plugin's API key is set"),
    };
    match (&check.listed, &check.list_failed) {
        (None, Some(why)) if check.key_refused => {
            format!("{found}, but {plugin} refused the key: {why}")
        }
        (Some(models), _) => format!("{found}; {} models listed", models.len()),
        (None, Some(why)) => format!("{found}; its model list failed: {why}"),
        (None, None) => format!("{found} (not checked)"),
    }
}

/// Why `p` is not usable; `None` when `state` says it is, and always for the demo.
fn problem(p: Picked, state: ProviderState, d: &Detection) -> Option<ProviderProblem> {
    if state == ProviderState::Available {
        return None;
    }
    match p {
        Picked::Anthropic => Some(match d.anthropic_key {
            ApiKeyFound::Locked => ProviderProblem::Locked,
            ApiKeyFound::Missing => ProviderProblem::NoKey,
            ApiKeyFound::Stored | ApiKeyFound::Env => ProviderProblem::BadKey,
        }),
        Picked::ClaudeCode => d.claude.problem_kind(),
        Picked::Codex => d.codex.problem_kind(),
        Picked::GeminiCli => d.gemini.problem_kind(),
        Picked::OpenAi | Picked::Mistral | Picked::Mammouth => {
            d.keyed(p).and_then(|c| match c.key {
                KeyFound::Locked => Some(ProviderProblem::Locked),
                KeyFound::None => Some(ProviderProblem::NoKey),
                KeyFound::Env | KeyFound::Secret => {
                    c.key_refused.then_some(ProviderProblem::BadKey)
                }
            })
        }
        // Nothing answered at 127.0.0.1:11434 (not found), or it holds no model: not errors.
        Picked::Ollama if d.ollama.is_some() => Some(ProviderProblem::NoModel),
        Picked::Ollama => Some(ProviderProblem::NotFound),
        Picked::Demo => None,
    }
}

fn row(listing: &Listing<'_>, p: Picked, state: ProviderState, detail: String) -> ProviderStatus {
    let (label, kind) = match p {
        Picked::Anthropic => ("Anthropic API", ProviderKind::Api),
        Picked::ClaudeCode => ("Claude Code", ProviderKind::OutsideAgent),
        Picked::Codex => ("Codex CLI", ProviderKind::OutsideAgent),
        Picked::GeminiCli => ("Gemini CLI", ProviderKind::OutsideAgent),
        Picked::OpenAi => ("OpenAI", ProviderKind::Api),
        Picked::Mistral => ("Mistral", ProviderKind::Api),
        Picked::Mammouth => ("Mammouth", ProviderKind::Api),
        Picked::Ollama => ("Ollama", ProviderKind::Api),
        Picked::Demo => ("Demo", ProviderKind::Demo),
    };
    let is_default = listing.decision.default == p;
    ProviderStatus {
        id: p.id().to_owned(),
        label: label.to_owned(),
        kind,
        state,
        detail,
        models: listing
            .options
            .iter()
            .find(|o| o.id == p.id())
            .map(|o| o.models.clone())
            .unwrap_or_default(),
        detected_models: Vec::new(),
        is_default,
        default_reason: is_default.then(|| listing.decision.reason.clone()),
        problem: problem(p, state, listing.detection),
    }
}
