//! What the gate's card and the result of `papote.set_prepared` say: never the raw call, but
//! the env variables the prompts read, by name, first; then what each edit does to the merged
//! list ([`super::describe`]), the fields it changes now and after (a field that falls back to
//! the plugin's, or a `hidden` cleared, included: an edit replaces the whole change); then the
//! new prompts in code blocks.
//!
//! Text the person or an agent wrote (titles, values, prompts) is made one line where it is a
//! line, shown with its hidden characters as escapes, and fenced ([`code_span`],
//! [`code_block`]) or escaped ([`markdown_text`]), so it cannot write the card's next lines.
//! The details fit [`DETAILS_MAX`]: long values are cut and the card says so, the prompts are
//! cut or left out when they do not all fit, and a call whose env names and edits alone do not
//! fit is refused ([`TOO_LONG`]) rather than shown cut. The details uncut, every value and
//! prompt whole, are the plan the card stands for.

use super::describe::{Described, Field, Verb};
use crate::card_text::{code_block, code_span, markdown_text};
use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData, DETAILS_MAX};
use crate::presets::PresetId;

pub use super::describe::{describe, env_names};

/// The line after the env variables, once.
pub const ENV_LINE: &str = "Each value is read on this machine when the conversation is \
started, and goes in the message.";

/// The error of a call whose card could not show its env names and its edits whole.
pub const TOO_LONG: &str = "invalid params: the edits of this call are too long for the card \
the person would read at this level: send fewer edits in one call";

/// Room kept for each prompt's label and fences, and for the line that says what is cut.
const PER_PROMPT: usize = 200;
const CUT_NOTE_ROOM: usize = 300;
/// A prompt shown in part gets at least this much; below it, the prompts are left out.
const MIN_SHOWN: usize = 80;

/// The heading of an edit on the card: bold, the title escaped so it cannot close the bold.
fn heading(d: &Described) -> String {
    match (d.verb, d.id.place()) {
        (Verb::Add, _) => format!("**Add “{}” as {}**", markdown_text(&d.title), d.id),
        (verb, Some(place)) => format!("**{} {}**", verb.word(), markdown_text(place)),
        (verb, None) => format!("**{} {} “{}”**", verb.word(), d.id, markdown_text(&d.title)),
    }
}

/// One field's line; `full`: every value whole (the plan), else as the card shows it, saying
/// when a value is cut, and when now and after differ only past the cut.
fn field_line(f: &Field, full: bool) -> String {
    let back = if f.plugins { " (the plugin's)" } else { "" };
    let after = f.after.shown(full);
    let cut = !full && (f.after.is_cut() || f.now.as_ref().is_some_and(|n| n.is_cut()));
    let cap = f
        .after
        .cap
        .min(f.now.as_ref().map_or(usize::MAX, |n| n.cap));
    match &f.now {
        None if cut => format!(
            "- {}: {after} (cut to {cap} characters on this card)\n",
            f.name
        ),
        None => format!("- {}: {after}\n", f.name),
        Some(now) => {
            let now = now.shown(full);
            let note = match (cut, now == after) {
                (true, true) => format!(" (they differ past the first {cap} characters)"),
                (true, false) => format!(" (cut to {cap} characters on this card)"),
                _ => String::new(),
            };
            format!("- {}: {now} → {after}{back}{note}\n", f.name)
        }
    }
}

/// The count, the env variables, then the edits; `full` as [`field_line`].
fn head(described: &[Described], full: bool) -> String {
    let plural = if described.len() == 1 { "" } else { "s" };
    let mut out = format!(
        "{} edit{plural} of this workspace's prepared conversations, all or none.\n",
        described.len()
    );
    let with_env: Vec<&Described> = described.iter().filter(|d| !d.env.is_empty()).collect();
    if !with_env.is_empty() {
        out.push_str("\n**Env variables**\n");
        for d in with_env {
            let names: Vec<String> = d
                .env
                .iter()
                .map(|n| code_span(&super::describe::one_line(n)))
                .collect();
            let title = markdown_text(&d.title);
            out.push_str(&format!("- {} “{title}”: {}\n", d.id, names.join(", ")));
        }
        out.push_str(&format!("{ENV_LINE}\n"));
    }
    for d in described {
        out.push_str(&format!("\n{}\n", heading(d)));
        for f in &d.fields {
            out.push_str(&field_line(f, full));
        }
        match (&d.prompt, d.verb) {
            (None, _) => {}
            (Some(_), Verb::Add) => out.push_str("- prompt: below\n"),
            (Some(_), _) if d.prompt_plugins => {
                out.push_str("- prompt: changed, below (the plugin's)\n")
            }
            (Some(_), _) => out.push_str("- prompt: changed, below\n"),
        }
    }
    out
}

/// The prompt blocks, each cut to at most its `caps` (`None`: whole).
fn prompts(described: &[&Described], caps: &[Option<usize>]) -> String {
    let mut out = String::from("\n**Prompts**\n");
    for (d, cap) in described.iter().zip(caps) {
        let text = d.prompt.as_deref().unwrap_or_default();
        let info = if d.jinja { "jinja" } else { "" };
        let block = code_block(text, info, cap.unwrap_or(usize::MAX));
        let title = markdown_text(&d.title);
        out.push_str(&format!("\n{} “{title}”:\n{block}\n", d.id));
    }
    out
}

/// The room left for the prompts, shared so that the short ones stay whole: each prompt's cap,
/// `None` for one shown whole.
fn shares(lengths: &[usize], room: usize) -> Vec<Option<usize>> {
    let mut order: Vec<usize> = (0..lengths.len()).collect();
    order.sort_by_key(|&i| lengths[i]);
    let mut caps = vec![None; lengths.len()];
    let mut left = room;
    for (k, &i) in order.iter().enumerate() {
        let share = left / (lengths.len() - k);
        if lengths[i] <= share {
            left -= lengths[i];
        } else {
            caps[i] = Some(share);
            left -= share;
        }
    }
    caps
}

/// The gate's card of a `papote.set_prepared` call, and its details uncut (every value and
/// prompt whole): the plan the card stands for, which the engine compares when the call
/// resumes. [`TOO_LONG`] when the env names and the edits alone do not fit the card (counted
/// as shown: every hidden character is an escape already).
pub fn set_confirmation(described: &[Described]) -> Result<(ConfirmationData, String), String> {
    let head_shown = head(described, false);
    if head_shown.chars().count() + CUT_NOTE_ROOM > DETAILS_MAX {
        return Err(TOO_LONG.to_owned());
    }
    let with_prompt: Vec<&Described> = described.iter().filter(|d| d.prompt.is_some()).collect();
    let all = vec![None; with_prompt.len()];
    let whole = format!("{}{}", head(described, true), prompts(&with_prompt, &all));
    let shown_whole = format!("{head_shown}{}", prompts(&with_prompt, &all));
    let details = if with_prompt.is_empty() {
        head_shown
    } else if shown_whole.chars().count() <= DETAILS_MAX {
        shown_whole
    } else {
        let used = head_shown.chars().count() + CUT_NOTE_ROOM + PER_PROMPT * with_prompt.len();
        let lengths: Vec<usize> = with_prompt
            .iter()
            .map(|d| d.prompt.as_deref().unwrap_or_default().chars().count())
            .collect();
        let caps = shares(&lengths, DETAILS_MAX.saturating_sub(used));
        let n = with_prompt.len();
        if caps.iter().flatten().any(|&c| c < MIN_SHOWN) {
            format!(
                "{head_shown}\nThe {n} prompts do not fit this card: none is shown. They are saved whole."
            )
        } else {
            let cut_count = caps.iter().filter(|c| c.is_some()).count();
            format!(
                "{head_shown}{}\n{cut_count} of the {n} prompts are cut to fit this card (each ends in …); they are saved whole.",
                prompts(&with_prompt, &caps)
            )
        }
    };
    let data = ConfirmationData {
        tool: Some(super::SET_PREPARED.into()),
        ..ConfirmationData::of(
            ConfirmSource::Gate,
            "Change this workspace's prepared conversations".into(),
            details,
            ConfirmWhy::ChangesWorkspace,
        )
    };
    Ok((data, whole))
}

/// The result of an applied `papote.set_prepared` call, `added` the ids the store gave.
pub fn set_result(described: &[Described], added: &[PresetId], asked: bool) -> String {
    let mut ids = added.iter();
    let parts: Vec<String> = described
        .iter()
        .map(|d| {
            let id = match d.verb {
                Verb::Add => ids.next().unwrap_or(&d.id),
                _ => &d.id,
            };
            let prompt = d.prompt.as_ref().map(|_| "prompt");
            let names: Vec<&str> = d.fields.iter().map(|f| f.name).chain(prompt).collect();
            let word = d.verb.word().to_lowercase();
            match (d.verb, id.place()) {
                (Verb::Add, _) => format!("added {id} “{}”", d.title),
                (Verb::Same, _) => format!("no change to {id}"),
                (_, Some(place)) => format!("{word} {place}"),
                _ => format!("{word} {id} “{}” ({})", d.title, names.join(", ")),
            }
        })
        .collect();
    let mut text = format!("Prepared conversations saved: {}.", parts.join("; "));
    if !asked {
        text.push_str(" (Not asked: your approval level lets this through.)");
    }
    text
}
