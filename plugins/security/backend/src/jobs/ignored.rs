//! The folders git ignores in the workspace (wiki: Security plugin › The scanners): build output,
//! dependencies, agents' worktrees under `.papote/work`. The scanners that walk the folder
//! (Gitleaks's files, Trivy's configuration scan, Semgrep) do not read them: Trivy skips them, and
//! their containers get an empty tmpfs over each (the Docker plugin's `hide`). Walking them through
//! Docker Desktop's share of a Windows folder is what made those three run out of time on Papote's
//! own repository: 9.8 million files under `.papote/work` against 7,360 tracked.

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

/// The folders git ignores in the workspace, relative to it. A failure is a note: the scanner
/// still runs, reading them.
pub fn ignored(git: &mut Git) -> Ignored {
    match git.ok(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory", "--no-empty-directory"]) {
        Ok(listed) => pick(&listed),
        Err(why) => Ignored {
            folders: Vec::new(),
            note: Some(format!(
                "Security could not list the folders git ignores, so the scanner read them too, which can take long: {}",
                super::first_line(&why)
            )),
        },
    }
}

/// Whether a folder can be named to Trivy's `--skip-dirs` (comma-separated globs) and to Docker's
/// `--mount`: none of `,` `"` `\`, a glob's `* ? [ ] { }`, or a control character.
fn nameable(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && !path.chars().any(|c| c.is_control() || ",\"\\*?[]{}".contains(c))
}

/// The folders of a `git ls-files -z --others --ignored --directory` listing (a folder ends with
/// `/`; an ignored file is left to the scanner), the shallowest first since they hold the most, as
/// many as the limits allow.
pub fn pick(listed: &str) -> Ignored {
    let mut listed: Vec<&str> = listed.split('\0').filter_map(|entry| entry.strip_suffix('/')).collect();
    listed.sort_by_key(|path| (path.matches('/').count(), *path));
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
    use super::{Ignored, MAX_BYTES, MAX_FOLDERS, pick, skip_dirs};

    #[test]
    fn the_folders_come_shallowest_first_and_files_are_left_out() {
        let listed = "plugins/a/node_modules/\0.papote/work/\0target/\0.papote/security-allow.json\0x/y/z/\0";
        let picked = pick(listed);
        assert_eq!(picked.folders, ["target", ".papote/work", "plugins/a/node_modules", "x/y/z"]);
        assert_eq!(picked.note, None);
        assert_eq!(pick(""), Ignored::default());
    }

    #[test]
    fn a_name_trivy_or_docker_would_misread_and_folders_past_the_limits_are_counted_in_a_note() {
        let picked = pick("a,b/\0c*/\0d\"e/\0ok/\0");
        assert_eq!(picked.folders, ["ok"]);
        assert!(picked.note.unwrap().starts_with("3 of the folders git ignores were read all the same"));

        let many: String = (0..MAX_FOLDERS + 5).map(|n| format!("d{n:03}/\0")).collect();
        let picked = pick(&many);
        assert_eq!(picked.folders.len(), MAX_FOLDERS);
        assert!(picked.note.unwrap().starts_with("5 of"));

        let long = "a".repeat(MAX_BYTES / 2);
        let picked = pick(&format!("{long}1/\0{long}2/\0short/\0"));
        assert_eq!(picked.folders, vec![format!("{long}1"), "short".to_owned()], "the bytes in all stay within the limit");
    }

    #[test]
    fn trivy_skips_its_own_folders_then_the_ignored_ones() {
        assert_eq!(skip_dirs("**/target", &[]), "**/target");
        assert_eq!(skip_dirs("**/target", &[".papote/work".to_owned(), "web/dist".to_owned()]), "**/target,.papote/work,web/dist");
    }
}
