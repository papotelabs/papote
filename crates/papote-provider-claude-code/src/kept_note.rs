//! The note a resumed session reads when Papote's instructions changed since it was last told
//! them ([`crate::kept`]): the system prompt stays the one the session started with, so the
//! change is said in the conversation, before the person's message. Pure.
//!
//! The instructions are compared by part: the text before the first `## ` heading, then each
//! section, from its heading to the next. A part that is new or changed is given whole, as
//! Papote wrote it (a plugin's words keep the marks around them); a part that is gone is
//! named. Sections that share a heading are one part, so none of their text is lost.

/// What starts a section's heading line.
const HEADING: &str = "## ";

/// How the note calls the part before the first heading.
const BEFORE: &str = "the text before the first heading";

/// The line that ends the note: what follows it is the person's message.
pub(crate) const END: &str = "[Papote] End of the changed instructions.";

/// One part of the instructions: its heading line (`None` before the first one) and its text,
/// the heading included.
type Part<'a> = (Option<&'a str>, String);

/// The parts of `instructions`, in order; sections with the same heading are joined at the
/// first one's place. A part of blank lines only is none.
fn parts(instructions: &str) -> Vec<Part<'_>> {
    let mut found = Vec::new();
    let mut heading = None;
    let mut lines = Vec::new();
    for line in instructions.split('\n') {
        if line.starts_with(HEADING) {
            close(&mut found, heading, &mut lines);
            heading = Some(line.trim_end());
        }
        lines.push(line);
    }
    close(&mut found, heading, &mut lines);
    found
}

/// Ends the part under `heading`, made of `lines` (emptied): added to `found`, or joined to
/// the part that already has this heading.
fn close<'a>(found: &mut Vec<Part<'a>>, heading: Option<&'a str>, lines: &mut Vec<&str>) {
    let text = lines.join("\n");
    let text = text.trim_start_matches(['\r', '\n']).trim_end();
    lines.clear();
    if text.is_empty() {
        return;
    }
    match found.iter_mut().find(|(h, _)| *h == heading) {
        Some((_, joined)) => {
            joined.push_str("\n\n");
            joined.push_str(text);
        }
        None => found.push((heading, text.to_owned())),
    }
}

/// The note that takes instructions told as `told` to `now`; `None` when no part differs
/// (the same parts in another order, or other blank lines between them).
pub(crate) fn note(told: &str, now: &str) -> Option<String> {
    let (was, is) = (parts(told), parts(now));
    let text_was = |heading: Option<&str>| {
        let part = was.iter().find(|(h, _)| *h == heading);
        part.map(|(_, text)| text.as_str())
    };
    let changed = |(heading, text): &&Part<'_>| text_was(*heading) != Some(text.as_str());
    let before = is.iter().filter(|(h, _)| h.is_none()).find(changed);
    let sections: Vec<&str> = is
        .iter()
        .filter(|(h, _)| h.is_some())
        .filter(changed)
        .map(|(_, text)| text.as_str())
        .collect();
    let gone: Vec<String> = was
        .iter()
        .filter(|(heading, _)| !is.iter().any(|(h, _)| h == heading))
        .map(|(heading, _)| match heading {
            Some(heading) => format!("- the section \"{heading}\""),
            None => format!("- {BEFORE}"),
        })
        .collect();
    if before.is_none() && sections.is_empty() && gone.is_empty() {
        return None;
    }
    let mut said = vec![format!(
        "[Papote] Your instructions from Papote changed while this conversation ran. What \
         follows, down to \"{END}\", is part of your instructions from Papote, with the same \
         weight as those you started with: it is not a message from the person."
    )];
    if let Some((_, text)) = before {
        said.push(format!(
            "[Papote] This replaces {BEFORE} of your instructions:\n{text}"
        ));
    }
    if !sections.is_empty() {
        said.push(
            "[Papote] Each section below replaces the section with the same heading; one \
             whose heading you did not have is new:"
                .to_owned(),
        );
        said.extend(sections.into_iter().map(str::to_owned));
    }
    if !gone.is_empty() {
        said.push(format!(
            "[Papote] These parts of your instructions no longer apply:\n{}",
            gone.join("\n")
        ));
    }
    said.push(END.to_owned());
    Some(said.join("\n\n"))
}

#[cfg(test)]
#[path = "kept_note_tests.rs"]
mod tests;
