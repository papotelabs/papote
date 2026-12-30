//! The folders git ignores in the workspace (wiki: Security plugin › The scanners): build output,
//! dependencies, agents' worktrees under `.papote/work`. The scanners that walk the folder
//! (Gitleaks's files, Trivy's configuration scan, Semgrep) do not read them: Trivy skips them, and
//! their containers get an empty tmpfs over each (the Docker plugin's `hide`). Walking them through
//! Docker Desktop's share of a Windows folder is what made those three run out of time on Papote's
//! own repository: 9.8 million files under `.papote/work` against 7,360 tracked.

use std::collections::HashSet;

use crate::git::Git;

/// At most this many folders, their paths at most [`MAX_BYTES`] in all: the Docker plugin's own
/// limits (each folder is one mount on Docker's command line), and Trivy takes them in one argument.
pub const MAX_FOLDERS: usize = 128;
pub const MAX_BYTES: usize = 8 * 1024;

/// The ignored folders a scanner does not read, and the note to keep when some could not be named.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ignored {
    pub folders: Vec<String>,
    pub note: Option<String>,
}

/// The folders git ignores in the workspace, relative to it, from two listings: `ls-files` alone
/// names a folder whose files are each ignored (`out/*` gives `out/`); `status` alone names an
/// ignored folder inside an untracked one that also holds files git does not ignore (`new/` with
/// `new/src/a.js` and `new/node_modules/`). A failed listing is a note, the other's folders kept:
/// the scanner still runs, reading what neither named.
pub fn ignored(git: &mut Git) -> Ignored {
    let listings = [
        git.ok(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory", "--no-empty-directory"]).map(|listed| listed_folders(&listed)),
        git.ok(&["status", "--porcelain", "-z", "--no-renames", "--ignored=matching", "--untracked-files=all"]).map(|status| status_folders(&status)),
    ];
    let (mut folders, mut failed) = (Vec::new(), Vec::new());
    for listing in listings {
        match listing {
            Ok(listed) => folders.extend(listed),
            Err(why) => failed.push(super::first_line(&why)),
        }
    }
    let mut picked = pick(&folders);
    if !failed.is_empty() {
        let note = format!(
            "Security could not list every folder git ignores, so the scanner may have read some of them too, which can take long: {}",
            failed.join("; ")
        );
        picked.note = Some(picked.note.map_or_else(|| note.clone(), |limits| format!("{note} {limits}")));
    }
    picked
}

/// The entries of a `-z` listing that end with a NUL: the output may be cut at the host's cap, and
/// a cut path could name a parent folder git does not ignore.
fn terminated(listed: &str) -> impl Iterator<Item = &str> {
    listed.rsplit_once('\0').map_or("", |(whole, _cut)| whole).split('\0').filter(|entry| !entry.is_empty())
}

/// The folders of a `git ls-files -z --others --ignored --directory` listing: a folder ends with
/// `/`; an ignored file is left to the scanner.
pub fn listed_folders(listed: &str) -> Vec<String> {
    terminated(listed).filter_map(|entry| entry.strip_suffix('/')).map(str::to_owned).collect()
}

/// The folders of a `git status --porcelain -z --ignored=matching` listing: its `!! <path>/`.
pub fn status_folders(status: &str) -> Vec<String> {
    terminated(status).filter_map(|entry| entry.strip_prefix("!! ")?.strip_suffix('/')).map(str::to_owned).collect()
}

/// Whether `path` is `folder` or under it, by whole path parts: `a/b` is not under `a/bc`.
pub fn within(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether a folder can be named to Trivy's `--skip-dirs` (comma-separated globs) and to Docker's
/// `--mount`: none of `,` `"` `\`, a glob's `* ? [ ] { }`, or a control character.
fn nameable(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && !path.chars().any(|c| c.is_control() || ",\"\\*?[]{}".contains(c))
}

/// The ignored folders the scanner does not read, the shallowest first since they hold the most, as
/// many as the limits allow. A folder equal to or under one before it is left out, counted nowhere:
/// the one before covers it, or was left out for a reason that holds for it too.
pub fn pick(listed: &[String]) -> Ignored {
    let mut listed: Vec<&str> = listed.iter().map(String::as_str).collect();
    listed.sort_by_key(|path| (path.matches('/').count(), *path));
    let mut seen: HashSet<&str> = HashSet::new();
    listed.retain(|path| {
        let covered = path.match_indices('/').any(|(at, _)| seen.contains(&path[..at])) || seen.contains(path);
        seen.insert(path);
        !covered
    });
    let (mut folders, mut bytes, mut left) = (Vec::new(), 0, 0);
    for path in listed {
        if nameable(path) && folders.len() < MAX_FOLDERS && bytes + path.len() <= MAX_BYTES {
            bytes += path.len();
            folders.push(path.to_owned());
        } else {
            left += 1;
        }
    }
    let note = (left > 0).then(|| {
        format!(
            "{left} of the folders git ignores were read all the same: Security names at most {MAX_FOLDERS} of them, and none whose name holds , \" \\ * ? [ ] {{ }}."
        )
    });
    Ignored { folders, note }
}

/// Trivy's `--skip-dirs`: `base`, then the ignored folders.
pub fn skip_dirs(base: &str, folders: &[String]) -> String {
    std::iter::once(base).chain(folders.iter().map(String::as_str)).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    use super::{Ignored, MAX_BYTES, MAX_FOLDERS, listed_folders, pick, skip_dirs, status_folders, within};

    /// `pick` of a `ls-files` listing.
    fn pick_listed(listed: &str) -> Ignored {
        pick(&listed_folders(listed))
    }

    #[test]
    fn the_folders_come_shallowest_first_and_files_are_left_out() {
        let listed = "plugins/a/node_modules/\0.papote/work/\0target/\0.papote/security-allow.json\0x/y/z/\0";
        let picked = pick_listed(listed);
        assert_eq!(picked.folders, ["target", ".papote/work", "plugins/a/node_modules", "x/y/z"]);
        assert_eq!(picked.note, None);
        assert_eq!(pick(&[]), Ignored::default());
    }

    #[test]
    fn a_name_trivy_or_docker_would_misread_and_folders_past_the_limits_are_counted_in_a_note() {
        let picked = pick_listed("a,b/\0c*/\0d\"e/\0ok/\0");
        assert_eq!(picked.folders, ["ok"]);
        assert!(picked.note.unwrap().starts_with("3 of the folders git ignores were read all the same"));

        let many: String = (0..MAX_FOLDERS + 5).map(|n| format!("d{n:03}/\0")).collect();
        let picked = pick_listed(&many);
        assert_eq!(picked.folders.len(), MAX_FOLDERS);
        assert!(picked.note.unwrap().starts_with("5 of"));

        let long = "a".repeat(MAX_BYTES / 2);
        let picked = pick_listed(&format!("{long}1/\0{long}2/\0short/\0"));
        assert_eq!(picked.folders, vec![format!("{long}1"), "short".to_owned()], "the bytes in all stay within the limit");
    }

    #[test]
    fn status_names_its_ignored_folders_and_leaves_out_files_and_the_rest() {
        let status = "?? new/src/a.js\0!! new/node_modules/\0!! build.log\0!! new/deep/er/node_modules/\0 M src/lib.rs\0";
        assert_eq!(status_folders(status), ["new/node_modules", "new/deep/er/node_modules"]);
        assert_eq!(status_folders(""), Vec::<String>::new());
    }

    #[test]
    fn an_entry_cut_at_the_hosts_cap_is_left_out() {
        // The cap cut `new/node_modules/` to `new/`, which git does not ignore.
        assert_eq!(listed_folders("target/\0new/"), ["target"]);
        assert_eq!(status_folders("!! target/\0!! new/"), ["target"]);
        assert_eq!(status_folders("!! new/"), Vec::<String>::new());
    }

    #[test]
    fn the_two_listings_merge_and_a_folder_under_a_listed_one_uses_up_none_of_the_limit() {
        let mut listed = listed_folders("out/\0.papote/work/\0");
        listed.extend(status_folders("!! out/sub/\0!! .papote/work/\0!! new/node_modules/\0!! .papote/worker/\0"));
        let picked = pick(&listed);
        assert_eq!(picked.folders, ["out", ".papote/work", ".papote/worker", "new/node_modules"], "out/sub and the second .papote/work are left out");
        assert_eq!(picked.note, None);

        let mut many: Vec<String> = (0..MAX_FOLDERS).map(|n| format!("d{n:03}")).collect();
        many.extend((0..MAX_FOLDERS).map(|n| format!("d{n:03}/node_modules")));
        let picked_many = pick(&many);
        assert_eq!(picked_many.folders.len(), MAX_FOLDERS);
        assert_eq!(picked_many.note, None, "the nested folders are not counted as read");
    }

    #[test]
    fn a_folder_is_within_another_by_whole_path_parts() {
        assert!(within(".semgrep", ".semgrep"));
        assert!(within(".semgrep/local", ".semgrep"));
        assert!(!within(".semgrep-cache", ".semgrep"));
        assert!(!within("a/bc", "a/b"));
    }

    #[test]
    fn trivy_skips_its_own_folders_then_the_ignored_ones() {
        assert_eq!(skip_dirs("**/target", &[]), "**/target");
        assert_eq!(skip_dirs("**/target", &[".papote/work".to_owned(), "web/dist".to_owned()]), "**/target,.papote/work,web/dist");
    }
}
