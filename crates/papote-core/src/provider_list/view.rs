//! The page's rows: the default first, then Anthropic, Claude Code, OpenAI, the unsupported
//! ones Detect found (Ollama, Codex), the demo last, and only when it is offered.

use super::{
    Decision, Detection, Force, KeyCheck, ProviderKeyStatus, ProviderProblem, ProviderState,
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
    // The providers Papote runs (the demo's row is made apart, below). A forced default that
    // cannot run is offered too, and its row says it is not configured.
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
            key_line("ANTHROPIC_API_KEY", d.anthropic_key),
        ),
        row(
            listing,
            Picked::ClaudeCode,
            state_of(Picked::ClaudeCode),
            d.claude.line(),
        ),
        row(
            listing,
            Picked::OpenAi,
            state_of(Picked::OpenAi),
            key_line("OPENAI_API_KEY", d.openai_key),
        ),
    ];
    if let Some(models) = &d.ollama {
        let mut ollama = unsupported(
            "ollama",
            "Ollama",
            ProviderKind::Api,
            "127.0.0.1:11434 answered".to_owned(),
        );
        ollama.detected_models = models.clone();
        rows.push(ollama);
    }
    if let Some(codex) = &d.codex {
        rows.push(unsupported(
            "codex",
            "Codex",
            ProviderKind::OutsideAgent,
            format!("codex at {} (not run)", codex.display()),
        ));
    }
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

/// The detail of a provider whose key comes from the variable `name` or the secret store:
/// where it comes from, never its value.
fn key_line(name: &str, key: KeyCheck) -> String {
    match (key.variable_set, key.saved) {
        (true, Some(true)) => {
            format!("{name} is set (not checked); it is used, not the key saved in Papote")
        }
        (true, _) => format!("{name} is set (not checked)"),
        (false, Some(true)) => "a key is saved in Papote (not checked)".to_owned(),
        (false, Some(false)) => format!("{name} is not set and no key is saved"),
        (false, None) => format!("{name} is not set and the secret store is locked"),
    }
}

/// The key of an API provider, for its row; `None` for the others.
fn key_of(p: Picked, d: &Detection) -> Option<ProviderKeyStatus> {
    let (variable, check) = match p {
        Picked::Anthropic => ("ANTHROPIC_API_KEY", d.anthropic_key),
        Picked::OpenAi => ("OPENAI_API_KEY", d.openai_key),
        Picked::ClaudeCode | Picked::Demo => return None,
    };
    Some(ProviderKeyStatus {
        variable: variable.to_owned(),
        check,
    })
}

/// Why a key is not there: none at all, or the store that may hold one is locked.
fn key_problem(key: KeyCheck) -> Option<ProviderProblem> {
    match (key.usable(), key.saved) {
        (true, _) => None,
        (false, None) => Some(ProviderProblem::KeyLocked),
        (false, Some(_)) => Some(ProviderProblem::NoKey),
    }
}

/// Why `p` is not usable; `None` when `state` says it is, and always for the demo.
fn problem(p: Picked, state: ProviderState, d: &Detection) -> Option<ProviderProblem> {
    if state == ProviderState::Available {
        return None;
    }
    match p {
        Picked::Anthropic => key_problem(d.anthropic_key),
        Picked::ClaudeCode => d.claude.problem_kind(),
        Picked::OpenAi => key_problem(d.openai_key),
        Picked::Demo => None,
    }
}

fn row(listing: &Listing<'_>, p: Picked, state: ProviderState, detail: String) -> ProviderStatus {
    let (label, kind) = match p {
        Picked::Anthropic => ("Anthropic API", ProviderKind::Api),
        Picked::ClaudeCode => ("Claude Code", ProviderKind::OutsideAgent),
        Picked::OpenAi => ("OpenAI API", ProviderKind::Api),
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
        key: key_of(p, listing.detection),
    }
}

fn unsupported(id: &str, label: &str, kind: ProviderKind, detail: String) -> ProviderStatus {
    ProviderStatus {
        id: id.to_owned(),
        label: label.to_owned(),
        kind,
        state: ProviderState::NotSupportedYet,
        detail,
        models: Vec::new(),
        detected_models: Vec::new(),
        is_default: false,
        default_reason: None,
        problem: None,
        key: None,
    }
}
