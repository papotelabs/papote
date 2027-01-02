//! `review.ahead { base }`: how many commits each branch has that `base` has not, for the rows of
//! the Review pane's Branches group. One `git for-each-ref` with `%(ahead-behind:<base>)` counts
//! every local and remote-tracking branch in a single walk of the history, however many there are,
//! within the call's time as every git run. The base is resolved to its commit as `compare` does
//! (`compare::resolve`: the branch before a tag of its name, else the one `origin/<name>`), so the
//! count is against the base the review would use. That field is Git 2.41's: an older git (said
//! so), a base the repository has not or the time running out answers `failed`, and the rows say
//! they were not counted.

use papote_plugin_sdk::Args;
use serde_json::{Map, Value, json};

use crate::compare::{ref_name, resolve};
use crate::git::Git;

/// What an older git says of the field: its words are never shown.
const OLD_GIT: &str = "Git counts the commits of every branch at once from version 2.41: update Git to see them";

/// `review.ahead`: the commits of each branch not in the base.
pub const AHEAD: &str = "review.ahead";
/// The most branches answered, so the answer stays small in a repository with very many.
pub const AHEAD_MAX: usize = 5_000;

/// The branch a ref names, as the views list it: `main` for `refs/heads/main`, `origin/x` for a
/// remote-tracking one; None for any other ref.
fn branch_of(refname: &str) -> Option<&str> {
    refname.strip_prefix("refs/heads/").or_else(|| refname.strip_prefix("refs/remotes/"))
}

/// `<refname> <ahead> <behind>` lines: each branch with its commits ahead. A local branch comes
/// first, so it keeps its name when a remote-tracking ref spells the same.
pub fn parse(text: &str) -> Map<String, Value> {
    let mut out = Map::new();
    for line in text.lines() {
        let mut fields = line.rsplitn(3, ' ');
        let (Some(_behind), Some(ahead), Some(refname)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let (Some(name), Ok(ahead)) = (branch_of(refname), ahead.parse::<u64>()) else { continue };
        if out.len() >= AHEAD_MAX {
            break;
        }
        out.entry(name.to_owned()).or_insert(json!(ahead));
    }
    out
}

/// `review.ahead { base }`: `{ state: "ok", base, ahead: { <branch>: n } }`, or `{ state: "failed", message }`.
pub fn ahead(git: &mut Git, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["base"])?;
    let base = ref_name(args.string("base")?)?;
    let failed = |message: String| Ok(json!({ "state": "failed", "message": message }));
    // A hash: the format holds no name of the person's, so no `)` can end its atom early.
    let commit = match resolve(git, &base) {
        Ok(Some(resolved)) => resolved.commit,
        Ok(None) => return failed(format!("{base} is not in this repository: fetch it first")),
        Err(message) => return failed(message),
    };
    let format = format!("--format=%(refname) %(ahead-behind:{commit})");
    match git.ok(&["for-each-ref", "--sort=refname", &format, "refs/heads", "refs/remotes"]) {
        Ok(raw) => Ok(json!({ "state": "ok", "base": base, "ahead": parse(&String::from_utf8_lossy(&raw)) })),
        Err(message) if older_git(&message) => failed(OLD_GIT.to_owned()),
        Err(message) => failed(message),
    }
}

/// Whether git's failure says it does not know the `ahead-behind` field (before 2.41).
pub fn older_git(message: &str) -> bool {
    message.contains("unknown field name") || message.contains("ahead-behind")
}
