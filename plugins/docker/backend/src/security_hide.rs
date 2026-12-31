//! The folders a scanner run does not see (the `run` op's `hide`): Security names the ones git
//! ignores (build output, dependencies, agents' worktrees), and each gets an empty read-only tmpfs
//! over it at `/src/<path>`. Through Docker Desktop's share of a Windows folder, a scanner that
//! walked them read millions of files and ran out of time (Papote's own repository: 1.4 million
//! files and 13 minutes for the walk alone, against 7,600 files and 4 seconds with them hidden).
//!
//! What it may name is checked here, whatever the caller sends: a folder under `/src` only, and
//! nothing `--mount` would read as one more option.

use serde_json::Value;

/// At most this many folders are hidden, their paths at most [`MAX_HIDDEN_BYTES`] in all: each is
/// one `--mount` on Docker's command line.
pub const MAX_HIDDEN: usize = 128;
pub const MAX_HIDDEN_BYTES: usize = 8 * 1024;

/// Whether `path` names a folder under `/src` and nothing else: relative, `/`-separated, no empty,
/// `.` or `..` part, and none of `,` `"` `\` or a control character, which `--mount` would read as
/// another option or a quote.
pub fn valid_hidden(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_HIDDEN_BYTES
        && !path.chars().any(|c| c.is_control() || matches!(c, ',' | '"' | '\\'))
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The `hide` argument of `run`: absent or null, else a list of folders [`valid_hidden`] accepts,
/// within the limits.
pub fn hide_of(args: &Value) -> Result<Vec<String>, String> {
    let list = match args.get("hide") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(list)) => list,
        Some(_) => return Err("hide must be a list of folders under /src".to_owned()),
    };
    if list.len() > MAX_HIDDEN {
        return Err(format!("hide names at most {MAX_HIDDEN} folders"));
    }
    let mut paths = Vec::with_capacity(list.len());
    for item in list {
        let path = item.as_str().ok_or("hide must be a list of folders under /src")?;
        if !valid_hidden(path) {
            return Err(format!("{path:?} is not a folder under /src that hide can name"));
        }
        paths.push(path.to_owned());
    }
    if paths.iter().map(String::len).sum::<usize>() > MAX_HIDDEN_BYTES {
        return Err(format!("hide's paths take at most {MAX_HIDDEN_BYTES} bytes in all"));
    }
    Ok(paths)
}

/// The `--mount` flags that hide `paths`: an empty tmpfs of 4 KiB over each, read-only, mode 0555.
pub fn mounts(paths: &[String]) -> Vec<String> {
    paths.iter().flat_map(|path| ["--mount".to_owned(), format!("type=tmpfs,dst=/src/{path},tmpfs-size=4096,tmpfs-mode=0555,readonly")]).collect()
}
