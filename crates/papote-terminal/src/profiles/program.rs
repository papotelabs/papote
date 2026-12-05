//! Finding the program of a custom profile (wiki: Terminal plugin, Profiles): an absolute path,
//! or a bare name looked up on the server's `PATH` as the detected shells are.

use super::path_search::{is_absolute, join};
use super::{Platform, System};
use std::path::PathBuf;

/// The extensions tried for a bare name without one on Windows when `PATHEXT` is not set.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// The absolute path of `program`, when it names an executable file: an absolute path is
/// taken as it is, a bare name (no folder separator) is looked up in the absolute folders of
/// `PATH`, in order. On Windows a name without an extension is also tried with each of
/// `PATHEXT`'s (`node` finds `node.exe`), in each folder before the next, as Windows does. A
/// relative path with a folder (`bin/tool`) is never found: it would resolve against the
/// server's own folder, which the person does not choose.
pub async fn find_program(sys: &dyn System, program: &str, platform: Platform) -> Option<PathBuf> {
    let windows = platform == Platform::Windows;
    if program.is_empty() {
        return None;
    }
    let names = candidates(sys, program, windows);
    if is_absolute(program, windows) {
        for name in names {
            let path = PathBuf::from(name);
            if sys.is_executable_file(&path).await {
                return Some(path);
            }
        }
        return None;
    }
    if program.contains('/') || (windows && program.contains('\\')) {
        return None;
    }
    let path = sys.env_var("PATH")?;
    let separator = if windows { ';' } else { ':' };
    for dir in path.split(separator) {
        let dir = dir.trim().trim_matches('"');
        if dir.is_empty() || !is_absolute(dir, windows) {
            continue;
        }
        for name in &names {
            let candidate = join(dir, name, windows);
            if sys.is_executable_file(&candidate).await {
                return Some(candidate);
            }
        }
    }
    None
}

/// `program` itself, then, on Windows and when its file name has no extension, `program`
/// with each extension of `PATHEXT`.
fn candidates(sys: &dyn System, program: &str, windows: bool) -> Vec<String> {
    let mut names = vec![program.to_owned()];
    let file_name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    if windows && !file_name.contains('.') {
        let pathext = sys.env_var("PATHEXT");
        let pathext = pathext.as_deref().unwrap_or(DEFAULT_PATHEXT);
        names.extend(
            pathext
                .split(';')
                .map(str::trim)
                .filter(|ext| ext.starts_with('.') && ext.len() > 1)
                .map(|ext| format!("{program}{}", ext.to_ascii_lowercase())),
        );
    }
    names
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeSystem;
    use super::*;
    use std::path::Path;

    #[tokio::test]
    async fn an_absolute_path_is_taken_when_it_is_executable() {
        let sys = FakeSystem::default().exe("/opt/tool/run");
        let found = find_program(&sys, "/opt/tool/run", Platform::Linux).await;
        assert_eq!(found.as_deref(), Some(Path::new("/opt/tool/run")));
        assert_eq!(
            find_program(&sys, "/opt/tool/missing", Platform::Linux).await,
            None
        );
    }

    #[tokio::test]
    async fn a_bare_name_is_found_in_the_absolute_folders_of_path_in_order() {
        let sys = FakeSystem::default()
            .env("PATH", "bin:/usr/local/bin:/usr/bin")
            .exe("bin/htop")
            .exe("/usr/local/bin/htop")
            .exe("/usr/bin/htop");
        let found = find_program(&sys, "htop", Platform::Linux).await;
        assert_eq!(found.as_deref(), Some(Path::new("/usr/local/bin/htop")));
    }

    #[tokio::test]
    async fn a_relative_path_with_a_folder_is_never_found() {
        let sys = FakeSystem::default()
            .env("PATH", "/usr/bin")
            .exe("/usr/bin/bin/tool");
        assert_eq!(find_program(&sys, "bin/tool", Platform::Linux).await, None);
        assert_eq!(find_program(&sys, "", Platform::Linux).await, None);
    }

    #[tokio::test]
    async fn on_windows_a_name_without_extension_tries_pathext_folder_by_folder() {
        let sys = FakeSystem::default()
            .env("PATH", "C:\\First;C:\\Second")
            .env("PATHEXT", ".COM;.EXE;.CMD")
            .exe("C:\\First\\node.cmd")
            .exe("C:\\Second\\node.exe");
        let found = find_program(&sys, "node", Platform::Windows).await;
        assert_eq!(found.as_deref(), Some(Path::new("C:\\First\\node.cmd")));
        let exact = find_program(&sys, "node.exe", Platform::Windows).await;
        assert_eq!(exact.as_deref(), Some(Path::new("C:\\Second\\node.exe")));
    }

    #[tokio::test]
    async fn on_windows_an_absolute_path_without_extension_tries_pathext() {
        let sys = FakeSystem::default().exe("C:\\Tools\\tool.exe");
        let found = find_program(&sys, "C:\\Tools\\tool", Platform::Windows).await;
        assert_eq!(found.as_deref(), Some(Path::new("C:\\Tools\\tool.exe")));
    }
}
