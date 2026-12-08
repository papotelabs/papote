//! The detection tables, the default and the session environment, on a fake machine.

use super::fake::FakeSystem;
use super::*;
use std::ffi::OsString;

const PS: &str = "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe";
const CMD: &str = "C:\\Windows\\system32\\cmd.exe";
const WSL: &str = "C:\\Windows\\System32\\wsl.exe";
const VSWHERE: &str = "C:\\PF86\\Microsoft Visual Studio\\Installer\\vswhere.exe";

fn windows_base() -> FakeSystem {
    FakeSystem::default()
        .env("SystemRoot", "C:\\Windows")
        .env("ComSpec", CMD)
        .env("ProgramFiles", "C:\\PF")
        .env("ProgramFiles(x86)", "C:\\PF86")
        .exe(PS)
        .exe(CMD)
}

fn ids(found: &Detected) -> Vec<&str> {
    found.profiles.iter().map(|p| p.id.as_str()).collect()
}

fn utf16le(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[tokio::test]
async fn a_bare_windows_has_powershell_and_cmd() {
    let found = detect(&windows_base(), Platform::Windows).await;
    assert_eq!(ids(&found), ["powershell", "cmd"]);
    assert_eq!(found.profiles[0].argv, [PS, "-NoLogo"]);
    assert_eq!(found.profiles[1].argv, [CMD]);
    assert!(found.login_shell.is_none());
    assert!(
        found
            .profiles
            .iter()
            .all(|p| p.source == ProfileSource::Detected)
    );
}

#[tokio::test]
async fn pwsh_is_found_on_path_first() {
    let sys = windows_base()
        .env("PATH", "relative;C:\\Tools\\pwsh;C:\\PF\\PowerShell\\7")
        .exe("relative\\pwsh.exe")
        .exe("C:\\Tools\\pwsh\\pwsh.exe")
        .exe("C:\\PF\\PowerShell\\7\\pwsh.exe");
    let found = detect(&sys, Platform::Windows).await;
    let pwsh = found.profiles.iter().find(|p| p.id.as_str() == "pwsh");
    let argv = pwsh.map(|p| p.argv.clone()).unwrap_or_default();
    assert_eq!(argv, ["C:\\Tools\\pwsh\\pwsh.exe", "-NoLogo"]);
}

#[tokio::test]
async fn pwsh_falls_back_to_the_newest_program_files_folder() {
    let sys = windows_base()
        .dir("C:\\PF\\PowerShell", &["6", "7-preview", "7"])
        .exe("C:\\PF\\PowerShell\\6\\pwsh.exe")
        .exe("C:\\PF\\PowerShell\\7\\pwsh.exe")
        .exe("C:\\PF\\PowerShell\\7-preview\\pwsh.exe");
    let found = detect(&sys, Platform::Windows).await;
    assert_eq!(ids(&found), ["powershell", "pwsh", "cmd"]);
    assert_eq!(found.profiles[1].argv[0], "C:\\PF\\PowerShell\\7\\pwsh.exe");
}

#[tokio::test]
async fn git_bash_is_beside_git_on_path_never_system32_bash() {
    let sys = windows_base()
        .env("PATH", "C:\\Windows\\System32;C:\\Git\\cmd")
        .exe("C:\\Windows\\System32\\bash.exe")
        .exe("C:\\Git\\cmd\\git.exe")
        .exe("C:\\Git\\bin\\bash.exe");
    let found = detect(&sys, Platform::Windows).await;
    let bash = found.profiles.iter().find(|p| p.id.as_str() == "gitbash");
    let bash = bash.cloned().map(|p| (p.argv, p.env));
    let (argv, env) = bash.unwrap_or_default();
    assert_eq!(argv, ["C:\\Git\\bin\\bash.exe", "--login", "-i"]);
    assert_eq!(env.get("CHERE_INVOKING").map(String::as_str), Some("1"));
}

#[tokio::test]
async fn git_bash_from_mingw64_git_and_from_program_files() {
    let mingw = windows_base()
        .env("PATH", "C:\\Git\\mingw64\\bin")
        .exe("C:\\Git\\mingw64\\bin\\git.exe")
        .exe("C:\\Git\\bin\\bash.exe");
    assert!(ids(&detect(&mingw, Platform::Windows).await).contains(&"gitbash"));

    let program_files = windows_base().exe("C:\\PF\\Git\\bin\\bash.exe");
    let found = detect(&program_files, Platform::Windows).await;
    assert_eq!(ids(&found), ["powershell", "cmd", "gitbash"]);
}

#[tokio::test]
async fn one_profile_per_wsl_distribution() {
    let sys = windows_base()
        .exe(WSL)
        .probe_output(WSL, &utf16le("Ubuntu\r\ndocker-desktop\r\nDebian\r\n"));
    let found = detect(&sys, Platform::Windows).await;
    assert_eq!(
        ids(&found),
        ["powershell", "cmd", "wsl:Ubuntu", "wsl:Debian"]
    );
    assert_eq!(found.profiles[2].argv, [WSL, "-d", "Ubuntu"]);
    assert_eq!(found.profiles[2].name, "Ubuntu");
    assert_eq!(sys.probed(), [format!("{WSL} -l -q")]);
}

#[tokio::test]
async fn wsl_that_fails_lists_no_distribution() {
    // wsl.exe exists but WSL is not installed: the probe fails.
    let sys = windows_base().exe(WSL);
    assert_eq!(
        ids(&detect(&sys, Platform::Windows).await),
        ["powershell", "cmd"]
    );
}

#[tokio::test]
async fn visual_studio_gives_a_cmd_and_a_powershell_per_install() {
    let json = br#"[{"instanceId":"654ea0d4","installationPath":"C:\\VS 2019 (x86)",
        "displayName":"Build Tools 2019"},
        {"instanceId":"bad id;","installationPath":"C:\\VS2","displayName":"Odd"}]"#;
    let sys = windows_base()
        .exe(VSWHERE)
        .probe_output(VSWHERE, json)
        .file("C:\\VS 2019 (x86)\\Common7\\Tools\\VsDevCmd.bat", "")
        .file(
            "C:\\VS 2019 (x86)\\Common7\\Tools\\Microsoft.VisualStudio.DevShell.dll",
            "",
        )
        .file("C:\\VS2\\Common7\\Tools\\VsDevCmd.bat", "")
        .file(
            "C:\\VS2\\Common7\\Tools\\Microsoft.VisualStudio.DevShell.dll",
            "",
        );
    let found = detect(&sys, Platform::Windows).await;
    assert_eq!(
        ids(&found),
        [
            "powershell",
            "cmd",
            "vs:654ea0d4:cmd",
            "vs:bad id;:cmd",
            "vs:654ea0d4:powershell"
        ]
    );
    let dev_cmd = &found.profiles[2];
    assert_eq!(dev_cmd.name, "Developer Command Prompt (Build Tools 2019)");
    assert_eq!(
        dev_cmd.argv,
        [CMD, "/k", "C:\\VS 2019 (x86)\\Common7\\Tools\\VsDevCmd.bat"]
    );
    let dev_ps = &found.profiles[4];
    assert_eq!(
        dev_ps.argv,
        [
            PS,
            "-NoLogo",
            "-NoExit",
            "-Command",
            "& { Import-Module 'C:\\VS 2019 (x86)\\Common7\\Tools\\Microsoft.VisualStudio.DevShell.dll'; \
             Enter-VsDevShell 654ea0d4 -SkipAutomaticLocation }"
        ]
    );
    assert_eq!(
        sys.probed(),
        [format!(
            "{VSWHERE} -products * -prerelease -format json -utf8 -nologo"
        )]
    );
}

#[tokio::test]
async fn no_vswhere_no_probe() {
    let sys = windows_base();
    detect(&sys, Platform::Windows).await;
    assert!(sys.probed().is_empty());
}

#[tokio::test]
async fn a_shell_found_twice_is_listed_once() {
    // pwsh on PATH is a link to Program Files' one; Windows PowerShell resolves to cmd's file.
    let sys = windows_base()
        .env("PATH", "C:\\Links")
        .exe("C:\\Links\\pwsh.exe")
        .link("C:\\Links\\pwsh.exe", "C:\\PF\\PowerShell\\7\\pwsh.exe")
        .exe("C:\\PF\\PowerShell\\7\\pwsh.exe")
        .link(PS, CMD);
    let found = detect(&sys, Platform::Windows).await;
    // The PowerShell that resolves to cmd's file came first, so cmd is the one dropped.
    assert_eq!(ids(&found), ["powershell", "pwsh"]);
}

#[tokio::test]
async fn unix_reads_etc_shells_and_marks_shell() {
    let sys = FakeSystem::default()
        .file(
            "/etc/shells",
            "# comment\n/bin/sh\n/bin/bash\n/usr/bin/bash\n\n/usr/sbin/nologin\n/bin/false\nzsh\n/bin/zsh\n/opt/bin/bash\n/missing/fish\n",
        )
        .exe("/bin/sh")
        .exe("/bin/bash")
        .exe("/usr/bin/bash")
        .link("/usr/bin/bash", "/bin/bash")
        .exe("/usr/sbin/nologin")
        .exe("/bin/false")
        .exe("/bin/zsh")
        .exe("/opt/bin/bash")
        .env("SHELL", "/usr/bin/bash");
    let found = detect(&sys, Platform::Linux).await;
    assert_eq!(ids(&found), ["sh", "bash", "zsh", "bash:/opt/bin/bash"]);
    assert_eq!(found.profiles[3].name, "bash (/opt/bin/bash)");
    assert_eq!(found.profiles[1].argv, ["/bin/bash"]);
    assert_eq!(found.login_shell, Some(ProfileId::new("bash")));
}

#[tokio::test]
async fn macos_starts_login_shells_and_adds_shell_not_in_etc_shells() {
    let sys = FakeSystem::default()
        .file("/etc/shells", "/bin/zsh\n")
        .exe("/bin/zsh")
        .exe("/opt/homebrew/bin/fish")
        .env("SHELL", "/opt/homebrew/bin/fish");
    let found = detect(&sys, Platform::MacOs).await;
    assert_eq!(ids(&found), ["zsh", "fish"]);
    assert_eq!(found.profiles[1].argv, ["/opt/homebrew/bin/fish", "-l"]);
    assert_eq!(found.login_shell, Some(ProfileId::new("fish")));
}

#[tokio::test]
async fn unix_without_etc_shells_or_shell_finds_nothing() {
    let found = detect(&FakeSystem::default(), Platform::Linux).await;
    assert_eq!(found, Detected::default());
}

fn profile(id: &str) -> Profile {
    Candidate::new(id, id, "terminal", vec![id.to_owned()], id.into()).profile
}

#[test]
fn default_is_the_choice_then_shell_then_pwsh_then_powershell() {
    let all = [profile("cmd"), profile("powershell"), profile("pwsh")];
    let none = Detected::default();
    let pick = |chosen: Option<&str>, detected: &Detected| {
        let chosen = chosen.map(ProfileId::new);
        let d = default_profile(&all, detected, chosen.as_ref());
        (
            d.profile.map(|p| p.id.as_str().to_owned()),
            d.chosen_missing,
        )
    };
    assert_eq!(pick(Some("cmd"), &none), (Some("cmd".into()), false));
    assert_eq!(pick(None, &none), (Some("pwsh".into()), false));
    assert_eq!(pick(Some(""), &none), (Some("pwsh".into()), false));
    assert_eq!(pick(Some("gone"), &none), (Some("pwsh".into()), true));
    let with_shell = Detected {
        profiles: Vec::new(),
        login_shell: Some(ProfileId::new("cmd")),
    };
    assert_eq!(pick(None, &with_shell), (Some("cmd".into()), false));

    let only_ps = [profile("cmd"), profile("powershell")];
    let d = default_profile(&only_ps, &none, None);
    assert_eq!(d.profile.map(|p| p.id.as_str()), Some("powershell"));
    let d = default_profile(&[], &none, None);
    assert!(d.profile.is_none());
}

fn os(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect()
}

/// The id the counting id source gives the `n`th session.
fn session_id(n: u64) -> papote_core::ids::TerminalSessionId {
    let ids = papote_core::fakes::CountingIds::default();
    (1..n).for_each(|_| drop(papote_core::ids::IdGen::ulid(&ids)));
    papote_core::ids::TerminalSessionId::generate(&ids)
}

#[test]
fn session_env_drops_papote_names_and_sets_the_terminal_ones() {
    let mut p = profile("bash");
    p.env.insert("TERM".into(), "xterm".into());
    p.env.insert("EDITOR".into(), "vim".into());
    let inherited = os(&[
        ("PATH", "/usr/bin"),
        ("PAPOTE_TOKEN_DIR", "/x"),
        ("papote_lower", "kept on unix"),
        ("TERM", "dumb"),
    ]);
    let env = session_env(inherited, &session_id(7), &p, false);
    assert_eq!(
        env,
        os(&[
            ("PATH", "/usr/bin"),
            ("papote_lower", "kept on unix"),
            ("TERM", "xterm"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "Papote"),
            ("PAPOTE_TERMINAL_SESSION", "t_00000000000000000000000007"),
            ("EDITOR", "vim"),
        ])
    );
}

#[test]
fn session_env_names_ignore_case_on_windows() {
    let mut p = profile("cmd");
    p.env.insert("PATH".into(), "C:\\Mine".into());
    let inherited = os(&[("Path", "C:\\Windows"), ("Papote_X", "1"), ("term", "x")]);
    let env = session_env(inherited, &session_id(1), &p, true);
    assert_eq!(
        env,
        os(&[
            ("Path", "C:\\Mine"),
            ("term", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "Papote"),
            ("PAPOTE_TERMINAL_SESSION", "t_00000000000000000000000001"),
        ])
    );
}

#[test]
fn a_profiles_env_cannot_set_papote_names() {
    let mut p = profile("bash");
    p.env
        .insert("PAPOTE_TERMINAL_SESSION".into(), "t_someone_else".into());
    p.env.insert("PAPOTE_TOKEN_DIR".into(), "/x".into());
    p.env.insert("EDITOR".into(), "vim".into());
    let env = session_env(os(&[]), &session_id(2), &p, false);
    assert_eq!(
        env,
        os(&[
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "Papote"),
            ("PAPOTE_TERMINAL_SESSION", "t_00000000000000000000000002"),
            ("EDITOR", "vim"),
        ])
    );
    let mut w = profile("cmd");
    w.env.insert("papote_x".into(), "1".into());
    let env = session_env(os(&[]), &session_id(1), &w, true);
    assert!(!env.iter().any(|(name, _)| name == "papote_x"), "{env:?}");
}

#[test]
fn profile_serializes_in_the_wiki_shape() {
    let json = serde_json::to_value(profile("pwsh")).unwrap_or_default();
    assert_eq!(
        json,
        serde_json::json!({
            "id": "pwsh", "name": "pwsh", "icon": "terminal", "argv": ["pwsh"],
            "env": {}, "source": "detected"
        })
    );
}
