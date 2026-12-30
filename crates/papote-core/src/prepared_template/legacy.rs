//! The conversion of a `{fact}` template to MiniJinja (wiki: Prepared conversations, Migration
//! from `{fact}` to MiniJinja).

use crate::plugin::names::check_entry_id;

/// Words MiniJinja reads as an operator or a constant: `fact.if` may not parse, `fact["if"]`
/// does.
const RESERVED: [&str; 11] = [
    "true", "false", "none", "and", "or", "not", "in", "is", "if", "else", "elif",
];

/// The expression for the fact `name`: `fact.name` when it can be written so, else
/// `fact["name"]` (a name with `-`, one that starts with a digit, a reserved word).
fn fact_expr(name: &str) -> String {
    let dotted = name.starts_with(|c: char| c.is_ascii_lowercase())
        && !name.contains('-')
        && !RESERVED.contains(&name);
    if dotted {
        format!("{{{{ fact.{name} }}}}")
    } else {
        format!("{{{{ fact[\"{name}\"] }}}}")
    }
}

/// A legacy template as a MiniJinja template that renders the same text.
///
/// - `{name}` becomes `{{ fact.name }}`.
/// - `{{` (a literal `{` in the old syntax) becomes `{{ "{" }}`, and `}}` (a literal `}`)
///   becomes `}`: in Jinja a `}` outside a tag is text. So a `{%` or `{#` the old text wrote
///   through `{{%` or `{{#` stays text too.
/// - A brace the old reader refused (a lone `}`, a `{` that is not a name) is kept as text;
///   [`crate::plugin::prepared::placeholders`] is what reports it.
///
/// Converting runs once, on a template with no `syntax` marker ([`super::to_jinja`]); the result
/// is Jinja and is not a legacy template to convert again.
pub fn legacy_to_jinja(prompt: &str) -> String {
    let mut out = String::with_capacity(prompt.len());
    let mut rest = prompt;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let brace = &rest[i..=i];
        let after = &rest[i + 1..];
        if let Some(escaped) = after.strip_prefix(brace) {
            out.push_str(if brace == "{" { "{{ \"{\" }}" } else { "}" });
            rest = escaped;
        } else if brace == "}" {
            out.push('}');
            rest = after;
        } else if let Some(name) = placeholder_name(after) {
            out.push_str(&fact_expr(name));
            rest = &after[name.len() + 1..];
        } else {
            out.push_str("{{ \"{\" }}");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The name of the `{name}` placeholder whose text after the `{` is `after`: up to the first
/// brace, which must be a `}`, and a valid fact name.
fn placeholder_name(after: &str) -> Option<&str> {
    let end = after.find(['{', '}'])?;
    let name = after.get(..end).filter(|_| after[end..].starts_with('}'))?;
    check_entry_id(name).ok().map(|()| name)
}
