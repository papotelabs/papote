//! Text from outside (a program's output, an email) reaches an agent between two markers it
//! cannot forge: each plugin owns its markers, and this defuses the ones a text carries.

/// `text` with every forged marker's brackets turned to parentheses: a marker starts with one of
/// `stems`, matched without case, and ends at the next `]` of its line.
pub fn defuse(text: &str, stems: &[&str]) -> String {
    // ASCII lower-casing keeps every byte offset.
    let lower = text.to_ascii_lowercase();
    let mut starts: Vec<usize> = stems.iter().flat_map(|s| lower.match_indices(s).map(|(at, _)| at)).collect();
    if starts.is_empty() {
        return text.to_owned();
    }
    starts.sort_unstable();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for start in starts {
        if start < from {
            continue;
        }
        out.push_str(&text[from..start]);
        out.push('(');
        let rest = &text[start + 1..];
        let line_end = rest.find('\n').unwrap_or(rest.len());
        match rest[..line_end].find(']') {
            Some(close) => {
                out.push_str(&rest[..close]);
                out.push(')');
                from = start + 1 + close + 1;
            }
            None => from = start + 1,
        }
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
mod tests;
