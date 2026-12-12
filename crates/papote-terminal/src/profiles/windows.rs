//! The Windows rows of the wiki's table: Windows PowerShell 5.1, pwsh, cmd, Git Bash, the WSL
//! distributions and the Visual Studio developer shells.
//!
//! Paths are handled as strings with `\`, so the table is tested on any OS.

use super::path_search::{find_on_path, join};
use super::{Candidate, PROBE_TIMEOUT, System, vswhere, wsl};
use std::path::{Path, PathBuf};

/// Every Windows row, in the table's order. The two probes (`wsl`, `vswhere`) run at once.
pub(crate) async fn detect(sys: &dyn System) -> Vec<Candidate> {
    let system_root = sys
        .env_var("SystemRoot")
        .unwrap_or_else(|| "C:\\Windows".to_owned());
    let powershell = windows_powershell_path(&system_root);
    let comspec = sys.env_var("ComSpec").unwrap_or_else(|| {
        join(&system_root, "System32\\cmd.exe", true)
            .display()
            .to_string()
    });

    let mut out = Vec::new();
    let has_powershell = sys.is_executable_file(&powershell).await;
    if has_powershell && let Some(c) = shell(&powershell, "powershell", "Windows PowerShell") {
        out.push(c);
    }
    if let Some(pwsh) = find_pwsh(sys).await
        && let Some(c) = shell(&pwsh, "pwsh", "PowerShell")
    {
        out.push(c);
    }
    let comspec = PathBuf::from(comspec);
    let has_cmd = sys.is_executable_file(&comspec).await;
    if has_cmd && let Some(c) = cmd(&comspec) {
        out.push(c);
    }
    if let Some(bash) = find_git_bash(sys).await
        && let Some(c) = git_bash(&bash)
    {
        out.push(c);
    }
    let wsl_exe = join(&system_root, "System32\\wsl.exe", true);
    let (distros, installs) = tokio::join!(
        wsl::distributions(sys, &wsl_exe),
        vswhere::installs(sys, PROBE_TIMEOUT)
    );
    out.extend(distros);
    if has_cmd {
        out.extend(vswhere::dev_cmd_profiles(sys, &installs, &comspec).await);
    }
    if has_powershell {
        out.extend(vswhere::dev_powershell_profiles(sys, &installs, &powershell).await);
    }
    out
}

/// `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`.
pub(crate) fn windows_powershell_path(system_root: &str) -> PathBuf {
    join(
        system_root,
        "System32\\WindowsPowerShell\\v1.0\\powershell.exe",
        true,
    )
}

/// `pwsh.exe` on `PATH`, else the highest version folder of `%ProgramFiles%\PowerShell`.
async fn find_pwsh(sys: &dyn System) -> Option<PathBuf> {
    if let Some(found) = find_on_path(sys, &["pwsh.exe"], true).await {
        return Some(found);
    }
    let program_files = sys.env_var("ProgramFiles")?;
    let root = join(&program_files, "PowerShell", true);
    let mut versions = sys.read_dir_names(&root).await;
    // "7" before "7-preview"; numerically, so "10" comes before "7".
    versions.sort_by_key(|name| std::cmp::Reverse(version_key(name)));
    for version in versions {
        let candidate = join(
            &root.display().to_string(),
            &format!("{version}\\pwsh.exe"),
            true,
        );
        if sys.is_executable_file(&candidate).await {
            return Some(candidate);
        }
    }
    None
}

/// Sorts `7.4` above `7-preview` above `6`: the leading number, then a release before a
/// preview of the same number.
fn version_key(name: &str) -> (u32, bool) {
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    (digits.parse().unwrap_or(0), !name.contains("preview"))
}

/// `bash.exe` beside the `git.exe` of `PATH` (`git.exe\..\..\bin\bash.exe`, as Git for
/// Windows puts `git.exe` in `cmd\`; one folder higher for `mingw64\bin\git.exe`), else
/// `%ProgramFiles%\Git\bin\bash.exe`. Never `System32\bash.exe`, which is WSL's.
async fn find_git_bash(sys: &dyn System) -> Option<PathBuf> {
    if let Some(git) = find_on_path(sys, &["git.exe"], true).await {
        let git = git.display().to_string();
        for up in [2, 3] {
            if let Some(root) = ancestor(&git, up) {
                let bash = join(root, "bin\\bash.exe", true);
                if sys.is_executable_file(&bash).await {
                    return Some(bash);
                }
            }
        }
    }
    let program_files = sys.env_var("ProgramFiles")?;
    let bash = join(&program_files, "Git\\bin\\bash.exe", true);
    sys.is_executable_file(&bash).await.then_some(bash)
}

/// The folder `up` levels above the file `path` (1 is the file's own folder).
fn ancestor(path: &str, up: usize) -> Option<&str> {
    let mut end = path.len();
    for _ in 0..up {
        end = path[..end].rfind(['\\', '/'])?;
    }
    (end > 0).then(|| &path[..end])
}

/// A PowerShell profile, started with `-NoLogo`.
fn shell(program: &Path, id: &str, name: &str) -> Option<Candidate> {
    let exe = super::path_str(program)?;
    let argv = vec![exe, "-NoLogo".to_owned()];
    Some(Candidate::new(
        id,
        name,
        "square-chevron-right",
        argv,
        program.into(),
    ))
}

fn cmd(comspec: &Path) -> Option<Candidate> {
    let argv = vec![super::path_str(comspec)?];
    Some(Candidate::new(
        "cmd",
        "Command Prompt",
        "square-terminal",
        argv,
        comspec.into(),
    ))
}

/// Git Bash as a login, interactive shell. `CHERE_INVOKING=1` keeps the session's start
/// folder: without it Git for Windows' `/etc/profile` changes to `$HOME`.
fn git_bash(bash: &Path) -> Option<Candidate> {
    let argv = vec![
        super::path_str(bash)?,
        "--login".to_owned(),
        "-i".to_owned(),
    ];
    let mut c = Candidate::new("gitbash", "Git Bash", "git-branch", argv, bash.into());
    c.profile
        .env
        .insert("CHERE_INVOKING".to_owned(), "1".to_owned());
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ancestor_walks_up_folders() {
        let git = "C:\\Program Files\\Git\\cmd\\git.exe";
        assert_eq!(ancestor(git, 1), Some("C:\\Program Files\\Git\\cmd"));
        assert_eq!(ancestor(git, 2), Some("C:\\Program Files\\Git"));
        assert_eq!(ancestor("git.exe", 1), None);
    }

    #[test]
    fn versions_sort_release_first_then_numerically() {
        let mut v = vec!["6", "7-preview", "7", "10"];
        v.sort_by_key(|n| std::cmp::Reverse(version_key(n)));
        assert_eq!(v, ["10", "7", "7-preview", "6"]);
    }
}
