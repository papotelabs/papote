//! The find bar's regular expressions, written for JavaScript, as Rust's `regex` reads them
//! (wiki: Code editor widget, `.find`). The shell checks a query with `new RegExp(q, "gmu")`
//! before it sends it, as CodeMirror's search does; `editor.find` must find what the buffer's
//! bar finds, so the differences between the two dialects are translated here:
//!
//! - `\d`, `\w`, `\b` and their negations are ASCII in JavaScript and Unicode-aware in Rust:
//!   they become ASCII classes and `(?-u:\b)`.
//! - `\uXXXX`, `\u{X}`, `\cX` and `\0` become `\x{…}`; `\/` a plain `/`.
//! - Inside a class, `[`, `&` and `~` are literal in JavaScript but start nested classes and set
//!   operations in Rust, so they are escaped; `[]` (matches nothing) and `[^]` (anything) are
//!   written out.
//! - Look-ahead, look-behind and back-references have no Rust form: they are refused, with a
//!   message that says so (the shell's check lets them through).
//!
//! Anything else is passed as written: a JavaScript-valid expression in `u` mode is close to
//! Rust's syntax. `.` matches a lone `\r` in Rust, not in JavaScript; within a line it rarely
//! shows.

/// What `\d`, `\w` and their negations mean in JavaScript, as Rust class bodies.
const DIGIT: &str = "0-9";
const WORD: &str = "0-9A-Za-z_";

/// The expression as Rust's `regex` should read it, or why it cannot be.
pub fn translate(js: &str) -> Result<String, String> {
    let chars: Vec<char> = js.chars().collect();
    let mut out = String::with_capacity(js.len() + 8);
    let mut i = 0;
    let mut in_class = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            push_escape(&chars, &mut i, in_class, &mut out)?;
            continue;
        }
        i += 1;
        if in_class {
            in_class = push_class_char(c, &mut out);
        } else if c == '[' {
            in_class = open_class(&chars, &mut i, &mut out);
        } else if c == '(' && chars.get(i) == Some(&'?') {
            refuse_look_around(&chars, i)?;
            out.push('(');
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

/// A `\` and what follows it, as `escape` translates it; `i` is at the `\`, and moves past it.
fn push_escape(chars: &[char], i: &mut usize, in_class: bool, out: &mut String) -> Result<(), String> {
    let Some(&e) = chars.get(*i + 1) else {
        return Err("the expression ends with a lone \\".into());
    };
    *i += 2;
    match escape(e, chars, i, in_class)? {
        Some(s) => out.push_str(&s),
        None => {
            out.push('\\');
            out.push(e);
        }
    }
    Ok(())
}

/// A character inside a class: `[`, `&` and `~` are escaped. Answers whether the class goes on.
fn push_class_char(c: char, out: &mut String) -> bool {
    match c {
        ']' => {
            out.push(']');
            false
        }
        '[' | '&' | '~' => {
            out.push('\\');
            out.push(c);
            true
        }
        _ => {
            out.push(c);
            true
        }
    }
}

/// A `[` outside a class; `i` is past it. `[]` and `[^]` (JavaScript's empty class and its
/// negation) are written out; any other opens a class, which the answer says.
fn open_class(chars: &[char], i: &mut usize, out: &mut String) -> bool {
    let negated = chars.get(*i) == Some(&'^');
    let at = *i + usize::from(negated);
    if chars.get(at) == Some(&']') {
        out.push_str(if negated { r"[\s\S]" } else { r"[^\s\S]" });
        *i = at + 1;
        return false;
    }
    out.push('[');
    if negated {
        out.push('^');
        *i += 1;
    }
    true
}

/// A `(?` at `i - 1`: look-ahead and look-behind have no Rust form.
fn refuse_look_around(chars: &[char], i: usize) -> Result<(), String> {
    let next: String = chars[i + 1..chars.len().min(i + 3)].iter().collect();
    if next.starts_with('=') || next.starts_with('!') || next == "<=" || next == "<!" {
        return Err("no look-ahead or look-behind in a large file".into());
    }
    Ok(())
}

/// The Rust form of the escape `\e` (the cursor `i` past it, moved past what it takes), `None`
/// to keep it as written.
fn escape(e: char, chars: &[char], i: &mut usize, in_class: bool) -> Result<Option<String>, String> {
    let class = |body: &str, negated: bool| match (in_class, negated) {
        (true, false) => body.to_owned(),
        (_, true) => format!("[^{body}]"),
        (false, false) => format!("[{body}]"),
    };
    Ok(Some(match e {
        'd' => class(DIGIT, false),
        'D' => class(DIGIT, true),
        'w' => class(WORD, false),
        'W' => class(WORD, true),
        'b' if in_class => r"\x08".to_owned(),
        'b' => r"(?-u:\b)".to_owned(),
        'B' => r"(?-u:\B)".to_owned(),
        '1'..='9' => return Err("no back-references in a large file".into()),
        'k' if chars.get(*i) == Some(&'<') => {
            return Err("no back-references in a large file".into());
        }
        '0' => r"\x00".to_owned(),
        '/' => "/".to_owned(),
        '-' => r"\-".to_owned(),
        'c' => {
            let Some(letter) = chars.get(*i).filter(|l| l.is_ascii_alphabetic()) else {
                return Err(r"\c must be followed by a letter".into());
            };
            *i += 1;
            format!(r"\x{{{:x}}}", (*letter as u32) % 32)
        }
        'u' => {
            if chars.get(*i) == Some(&'{') {
                let end = chars[*i..].iter().position(|&c| c == '}').ok_or("an unclosed \\u{")?;
                let hex: String = chars[*i + 1..*i + end].iter().collect();
                *i += end + 1;
                format!(r"\x{{{hex}}}")
            } else {
                let hex: String = chars.get(*i..*i + 4).ok_or("\\u needs four hex digits")?.iter().collect();
                if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err("\\u needs four hex digits".into());
                }
                *i += 4;
                format!(r"\x{{{hex}}}")
            }
        }
        _ => return Ok(None),
    }))
}
