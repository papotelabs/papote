//! The Files tab's tree (wiki: Files plugin › The tab): one folder's entries at a time, the
//! `exclude` globs and `.gitignore` marked rather than hidden (decision 12: dimmed in the tree),
//! and what the tab needs to know of a file before it opens it.

use crate::ignore::{Gitignores, Rule};
use crate::image;
use crate::index;
use crate::limits::Limits;
use crate::pdf;
use crate::workspace::{Workspace, binary_type, head, io_error, is_binary};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// Entries answered for one folder; the rest are counted in `more`. Not a setting: it keeps one
/// answer well under the 4 MiB line of the plugin channel (about 100 bytes an entry).
pub const MAX_ENTRIES: usize = 20_000;

/// Why a path is dimmed in the tree: matched by an `exclude` glob, or by a `.gitignore`.
struct Skips {
    exclude: Vec<Rule>,
    ignores: Gitignores,
}

impl Skips {
    /// The skips of the folder `rel`: the `exclude` globs, and the `.gitignore` of the folder itself
    /// and of every folder above it when the settings respect them.
    fn of(ws: &Workspace, limits: &Limits, rel: &str) -> Self {
        let exclude = limits.exclude.iter().filter_map(|e| Rule::parse(e)).collect();
        let mut ignores = Gitignores::default();
        if limits.respect_gitignore {
            ignores.load(&ws.root, "");
            let mut base = String::new();
            for seg in rel.split('/').filter(|s| !s.is_empty()) {
                base = if base.is_empty() { seg.to_owned() } else { format!("{base}/{seg}") };
                ignores.load(&ws.root, &base);
            }
        }
        Self { exclude, ignores }
    }

    fn why(&self, rel: &str, is_dir: bool) -> Option<&'static str> {
        if self.exclude.iter().any(|r| r.hits(rel, is_dir)) {
            Some("exclude")
        } else if self.ignores.ignores(rel, is_dir) {
            Some("gitignore")
        } else {
            None
        }
    }
}

/// One row of a folder's listing, sortable (folders first, then by lower-case name); `None` for
/// what the tree leaves out: `.git`, and an entry that cannot be read at all.
fn list_row(entry: &std::fs::DirEntry, rel: &str, skips: &Skips, inherited: Option<&'static str>) -> Option<(bool, String, Value)> {
    let name = entry.file_name().to_string_lossy().into_owned();
    if name == ".git" {
        return None;
    }
    // A link is shown as what it points to; one that leads nowhere reachable, as a file.
    let meta = std::fs::metadata(entry.path()).or_else(|_| entry.metadata()).ok()?;
    let is_dir = meta.is_dir();
    let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
    let mut row = json!({ "name": name, "dir": is_dir });
    if !is_dir {
        row["size"] = json!(meta.len());
    }
    if let Some(reason) = inherited.or_else(|| skips.why(&path, is_dir)) {
        row["excluded"] = json!(reason);
    }
    Some((is_dir, name.to_lowercase(), row))
}

/// `tree.list { path? }`: the entries of a folder of the workspace (the folder itself when
/// `path` is empty), folders first. `.git` is left out, as the search's walk leaves it.
pub fn list(ws: &Workspace, limits: &Limits, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path"], "this tool")?;
    let t = ws.resolve(args.opt_string("path")?.unwrap_or_default())?;
    let shown = if t.rel.is_empty() { "the workspace folder" } else { t.rel.as_str() };
    let meta = std::fs::metadata(&t.abs).map_err(|e| io_error(shown, &e))?;
    if !meta.is_dir() {
        return Err(format!("{shown} is not a folder"));
    }
    let skips = Skips::of(ws, limits, &t.rel);
    // A folder skipped, or inside one that is, skips all it holds: its children are dimmed too.
    let inherited = prefixes(&t.rel).find_map(|p| skips.why(p, true));
    let mut entries: Vec<(bool, String, Value)> = std::fs::read_dir(&t.abs)
        .map_err(|e| io_error(shown, &e))?
        .filter_map(Result::ok)
        .filter_map(|entry| list_row(&entry, &t.rel, &skips, inherited))
        .collect();
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let more = entries.len().saturating_sub(MAX_ENTRIES);
    let rows: Vec<Value> = entries.into_iter().take(MAX_ENTRIES).map(|(_, _, row)| row).collect();
    let mut answer = json!({ "path": t.rel, "entries": rows });
    if more > 0 {
        answer["more"] = json!(more);
    }
    Ok(answer)
}

/// `a`, `a/b`, `a/b/c` for `a/b/c`: the folder itself and each one above it, none for the workspace.
fn prefixes(rel: &str) -> impl Iterator<Item = &str> {
    rel.match_indices('/').map(|(i, _)| &rel[..i]).chain((!rel.is_empty()).then_some(rel))
}

/// `file.info { path }`: its size, whether it is binary (decision 6) and of what type, and
/// whether it passes `maxOpenMB` (decision 1), so the tab knows what to draw before it opens it.
/// An image (from its first bytes, an SVG too) adds `image: true`, `mime`, and `version` when
/// within [`image::MAX_IMAGE_BYTES`]; a PDF (`%PDF-`) adds `pdf: true`, and `version` when within
/// [`pdf::MAX_PDF_BYTES`].
/// A folder answers `{ path, dir: true }` (a `file:` link may name one: the tab reveals it).
pub fn info(ws: &Workspace, limits: &Limits, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    let rel = t.rel.as_str();
    let meta = std::fs::metadata(&t.abs).map_err(|e| io_error(rel, &e))?;
    if meta.is_dir() {
        return Ok(json!({ "path": rel, "dir": true }));
    }
    let first = head(&t.abs).map_err(|e| io_error(rel, &e))?;
    let binary = is_binary(&first);
    let mut answer = json!({
        "path": rel,
        "size": meta.len(),
        "binary": binary,
        "tooLarge": meta.len() > limits.max_open_bytes(),
        "maxOpenMB": limits.max_open_mb,
    });
    if binary {
        answer["type"] = json!(binary_type(&first, &t.abs));
    }
    // An image the tab previews (`file.image`): its type, and its version for `ui-image`'s `rev`
    // while it is small enough to preview (no whole read of a file that is not shown).
    if let Some(mime) = image::mime_of(&first) {
        answer["image"] = json!(true);
        answer["mime"] = json!(mime);
        if meta.len() <= image::MAX_IMAGE_BYTES {
            answer["version"] = json!(index::index(&t.abs).map_err(|e| io_error(rel, &e))?.version);
        }
    }
    // A PDF the tab shows (`file.pdf`, a slice at a time): its version for `ui-pdf`'s `rev`, while
    // within the cap `ui-pdf` reads.
    if pdf::is_pdf(&first) {
        answer["pdf"] = json!(true);
        if meta.len() <= pdf::MAX_PDF_BYTES
            && let Some(version) = pdf::version(&t.abs, pdf::MAX_PDF_BYTES).map_err(|e| io_error(rel, &e))?
        {
            answer["version"] = json!(version);
        }
    }
    Ok(answer)
}
