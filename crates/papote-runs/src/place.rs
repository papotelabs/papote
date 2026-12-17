//! Where a run starts and what it starts: the folder inside the workspace, and the program
//! found as a shell would find it (wiki: Runner plugin, Security, "The core checks what the
//! plugin sends"). Blocking: both read the file system.

use crate::RunError;
use crate::env;
use papote_process::which;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// The folder a run starts in: `cwd` (relative to `workspace`, `None` or empty for the
/// workspace itself) joined to the workspace folder.
///
/// Refused: a `cwd` that is absolute, has a drive or `..` in it, or leads out of the workspace
/// through a link or junction; a workspace folder that is not a local path (a network share:
/// `cmd.exe`, which starts a `.cmd` launcher, cannot run in one); a folder that does not exist.
/// The path returned is the canonical one, the one checked: a link inside the workspace that is
/// retargeted between this check and the spawn is not followed again. On Windows it is given
/// back as `C:\…`, not `\\?\C:\…`, which a launcher's `cmd.exe` cannot start in; one on a network
/// share is refused.
pub fn resolve_cwd(workspace: &Path, cwd: Option<&str>) -> Result<PathBuf, RunError> {
    let root = local_root(workspace)?;
    let rel = cwd.unwrap_or_default();
    let outside = || RunError::CwdOutside(rel.to_owned());
    if !Path::new(rel)
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(outside());
    }
    let folder = root.join(rel);
    let shown = if rel.is_empty() {
        "the workspace folder"
    } else {
        rel
    };
    if !std::fs::metadata(&folder).is_ok_and(|m| m.is_dir()) {
        return Err(RunError::CwdMissing(shown.to_owned()));
    }
    let real_root =
        std::fs::canonicalize(&root).map_err(|_| RunError::CwdMissing(shown.to_owned()))?;
    let real =
        std::fs::canonicalize(&folder).map_err(|_| RunError::CwdMissing(shown.to_owned()))?;
    if !real.starts_with(&real_root) {
        return Err(outside());
    }
    local_root(&real)
}

/// The workspace folder as a local, absolute path: `\\?\C:\…` given back as `C:\…`.
#[cfg(windows)]
fn local_root(workspace: &Path) -> Result<PathBuf, RunError> {
    use std::path::Prefix;
    let network = || RunError::NotLocal(workspace.display().to_string());
    match workspace.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(_) if workspace.is_absolute() => Ok(workspace.to_owned()),
            Prefix::VerbatimDisk(_) => {
                let text = workspace.to_str().ok_or_else(network)?;
                Ok(PathBuf::from(text.trim_start_matches(r"\\?\")))
            }
            _ => Err(network()),
        },
        _ => Err(network()),
    }
}

/// The workspace folder, which must be absolute.
#[cfg(not(windows))]
fn local_root(workspace: &Path) -> Result<PathBuf, RunError> {
    if workspace.is_absolute() {
        Ok(workspace.to_owned())
    } else {
        Err(RunError::NotLocal(workspace.display().to_string()))
    }
}

/// The program `program` names, for a run with environment `vars` starting in `cwd`.
///
/// A bare name is searched in the run's own `PATH` (the script's `env` may change it); a name
/// with a folder (`./gradlew`, `node_modules/.bin/vite`, `C:\tools\x.exe`) is taken from
/// `cwd`. On Windows a name without extension is tried with those of the run's `PATHEXT` that
/// `CreateProcessW` starts (`.com`, `.exe`, `.bat`, `.cmd`), never bare: npm's folder has an
/// extensionless `sh` script beside `npm.cmd`.
pub fn resolve_program(
    program: &str,
    cwd: &Path,
    vars: &[(OsString, OsString)],
) -> Result<PathBuf, RunError> {
    if program.trim().is_empty() {
        return Err(RunError::EmptyCommand);
    }
    let windows = cfg!(windows);
    let exts = if windows {
        which::launchable_exts(env::get(vars, "PATHEXT", true))
    } else {
        Vec::new()
    };
    let has_folder = program.contains('/') || (windows && program.contains('\\'));
    if has_folder || Path::new(program).is_absolute() {
        return which::runnable_as(&cwd.join(program), &exts)
            .ok_or_else(|| RunError::ProgramMissing(program.to_owned()));
    }
    which::find_in_path(program, env::get(vars, "PATH", windows), &exts)
        .ok_or_else(|| RunError::NotOnPath(program.to_owned()))
}

/// Whether `path` is `folder` or lies below it, compared component by component (so
/// `.papote/work/ab` does not hold `.papote/work/abc`), without case on Windows, whose file
/// names are compared so. Both should be canonical, as [`resolve_cwd`] gives them: nothing is
/// read from the disk here.
pub fn is_within(path: &Path, folder: &Path) -> bool {
    within(path, folder, cfg!(windows))
}

fn within(path: &Path, folder: &Path, windows: bool) -> bool {
    let mut parts = path.components();
    folder.components().all(|f| {
        parts.next().is_some_and(|p| {
            let (p, f) = (p.as_os_str(), f.as_os_str());
            if windows {
                p.to_string_lossy().to_lowercase() == f.to_string_lossy().to_lowercase()
            } else {
                p == f
            }
        })
    })
}

/// The command line as the log's first line shows it: each part quoted when it has a space.
pub(crate) fn shown_command(program: &Path, args: &[String]) -> String {
    let quote = |s: &str| {
        if s.is_empty() || s.contains(' ') {
            format!("\"{s}\"")
        } else {
            s.to_owned()
        }
    };
    std::iter::once(quote(&program.display().to_string()))
        .chain(args.iter().map(|a| quote(a)))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // a failing unwrap is a failing test
    use super::*;

    /// `path` as `resolve_cwd` gives it: canonical, and plain on Windows.
    fn real(path: &Path) -> PathBuf {
        local_root(&std::fs::canonicalize(path).unwrap()).unwrap()
    }

    #[test]
    fn a_folder_inside_the_workspace_is_taken_as_its_real_path() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("web/src")).unwrap();
        let root = real(tmp.path());
        assert_eq!(resolve_cwd(tmp.path(), None).unwrap(), root);
        assert_eq!(
            resolve_cwd(tmp.path(), Some("web/src")).unwrap(),
            root.join("web").join("src")
        );
        assert_eq!(
            resolve_cwd(tmp.path(), Some("./web")).unwrap(),
            root.join("web")
        );
    }

    /// A link (a junction on Windows, which needs no privilege) at `link` to `target`.
    fn link(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            let spec = papote_process::Spec::new("cmd").args([
                std::ffi::OsStr::new("/D"),
                "/C".as_ref(),
                "mklink".as_ref(),
                "/J".as_ref(),
                link.as_os_str(),
                target.as_os_str(),
            ]);
            let limits = papote_process::Limits {
                timeout: std::time::Duration::from_secs(20),
                max_output: 4096,
            };
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let done = runtime
                .block_on(papote_process::run(&spec, limits))
                .unwrap();
            assert!(done.status.is_some_and(|s| s.success()), "{done:?}");
        }
    }

    #[test]
    fn a_link_out_of_the_workspace_is_refused_and_one_inside_is_resolved() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(ws.join("web")).unwrap();
        std::fs::create_dir_all(tmp.path().join("outside")).unwrap();
        link(&tmp.path().join("outside"), &ws.join("away"));
        link(&ws.join("web"), &ws.join("alias"));
        let got = resolve_cwd(&ws, Some("away"));
        assert!(matches!(got, Err(RunError::CwdOutside(_))), "{got:?}");
        // The folder checked is the one the run gets: the link is not followed again later.
        assert_eq!(
            resolve_cwd(&ws, Some("alias")).unwrap(),
            real(&ws.join("web"))
        );
    }

    #[test]
    fn a_folder_out_of_the_workspace_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("ws/web")).unwrap();
        let ws = tmp.path().join("ws");
        let abs = tmp.path().display().to_string();
        let mut refused = vec!["..", "web/../..", "web/..", abs.as_str(), "/"];
        if cfg!(windows) {
            refused.extend([r"\\server\share", "C:x", r"web\..\.."]);
        }
        for cwd in refused {
            let got = resolve_cwd(&ws, Some(cwd));
            assert!(
                matches!(got, Err(RunError::CwdOutside(_))),
                "{cwd}: {got:?}"
            );
        }
        let missing = resolve_cwd(&ws, Some("nope")).unwrap_err();
        assert_eq!(missing.to_string(), "the folder nope does not exist");
    }

    #[cfg(windows)]
    #[test]
    fn a_network_workspace_is_refused_and_a_verbatim_one_made_plain() {
        let got = resolve_cwd(Path::new(r"\\server\share\ws"), None);
        assert!(matches!(got, Err(RunError::NotLocal(_))), "{got:?}");
        let tmp = tempfile::tempdir().unwrap();
        let verbatim = PathBuf::from(format!(r"\\?\{}", tmp.path().display()));
        let got = resolve_cwd(&verbatim, None).unwrap();
        assert!(!got.to_string_lossy().starts_with(r"\\?\"), "{got:?}");
    }

    #[test]
    fn a_program_is_found_on_the_runs_own_path() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let file = if cfg!(windows) { "tool.cmd" } else { "tool" };
        std::fs::write(bin.join(file), "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join(file), std::fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        let vars = vec![(OsString::from("PATH"), bin.clone().into_os_string())];
        assert_eq!(
            resolve_program("tool", tmp.path(), &vars).unwrap(),
            bin.join(file)
        );
        let err = resolve_program("tool", tmp.path(), &[]).unwrap_err();
        assert_eq!(err.to_string(), "tool was not found on your PATH");
        let local = format!("bin/{}", if cfg!(windows) { "tool" } else { file });
        assert_eq!(
            resolve_program(&local, tmp.path(), &vars).unwrap(),
            tmp.path().join(format!("bin/{file}"))
        );
        assert!(matches!(
            resolve_program("bin/nope", tmp.path(), &vars),
            Err(RunError::ProgramMissing(_))
        ));
        assert!(matches!(
            resolve_program(" ", tmp.path(), &vars),
            Err(RunError::EmptyCommand)
        ));
    }

    #[test]
    fn a_path_is_within_its_folder_by_whole_names_and_without_case_on_windows() {
        let work = Path::new("/ws/.papote/work/ab");
        for inside in ["/ws/.papote/work/ab", "/ws/.papote/work/ab/web/src"] {
            assert!(within(Path::new(inside), work, false), "{inside}");
        }
        for outside in [
            "/ws",
            "/ws/.papote/work",
            "/ws/.papote/work/abc",
            "/ws/.papote/work/abc/web",
            "/ws/.papote/work/a",
            "/other/.papote/work/ab",
        ] {
            assert!(!within(Path::new(outside), work, false), "{outside}");
        }
        assert!(!within(Path::new("/WS/.papote/work/AB"), work, false));
        assert!(within(Path::new("/WS/.papote/work/AB/x"), work, true));
        assert!(!within(Path::new("/WS/.papote/work/ABC"), work, true));
    }

    #[test]
    fn the_shown_command_quotes_what_has_spaces() {
        let line = shown_command(Path::new("C:/a b/pnpm.cmd"), &["run".into(), "x y".into()]);
        assert_eq!(line, r#""C:/a b/pnpm.cmd" run "x y""#);
    }
}
