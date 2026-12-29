//! On Windows a program is its name without the extension it is started by: `pwsh.exe` is
//! `pwsh` for Always deny, the rules and the sizes.

use super::target::strip_pathext;
use super::*;
use crate::plugin::permissions::HostOs;

const WIN: HostOs = HostOs::Windows;

fn win(text: &str) -> Item {
    Item::parse_for(text, WIN).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn an_extension_is_stripped_whatever_its_case_and_count() {
    assert_eq!(win("program:PWSH.EXE").target(), "pwsh");
    assert_eq!(win("program:cmd.bat").target(), "cmd");
    assert_eq!(win("program:pwsh.exe.cmd").target(), "pwsh");
    // Not an extension of a program, or nothing left of the name.
    assert_eq!(win("program:python3.12").target(), "python3.12");
    assert_eq!(win("program:.exe").target(), ".exe");
    assert_eq!(strip_pathext("a.b"), "a.b");
    // Unix keeps the name as written.
    let unix = Item::parse_for("program:pwsh.exe", HostOs::Unix).unwrap();
    assert_eq!(unix.target(), "pwsh.exe");
}

#[test]
fn a_rule_on_the_bare_name_covers_the_name_with_its_extension() {
    for deny in ["program:pwsh", "program:pwsh.exe"] {
        for acted in ["program:pwsh.exe", "program:PWSH.EXE", "program:pwsh"] {
            assert!(win(deny).covers(&win(acted)), "{deny} covers {acted}");
        }
    }
}

#[test]
fn a_shell_with_its_extension_is_large_and_denied() {
    let sizes = RiskSizes::shipped_for(WIN);
    for name in [
        "pwsh.exe",
        "docker.exe",
        "cmd.exe",
        "powershell.EXE",
        "bash.exe",
    ] {
        let item = win(&format!("program:{name}"));
        assert_eq!(sizes.size_of(&item), Size::Large, "{name}");
    }
    assert_eq!(sizes.size_of(&win("program:ffmpeg.exe")), Size::Medium);
    // Build tools and versioned interpreters are large too.
    for name in ["wsl.exe", "mshta", "python3.12.exe", "node22"] {
        let item = win(&format!("program:{name}"));
        assert_eq!(sizes.size_of(&item), Size::Large, "{name}");
    }
    // Build tools are large in the table too, with their extension.
    for name in ["cargo.exe", "git.exe", "npm.cmd"] {
        assert_eq!(sizes.size_of(&win(&format!("program:{name}"))), Size::Large);
    }

    let level = ApprovalLevel::preset(Preset::AskForShells);
    let act = Act::parse_for("program:pwsh.exe", WIN).unwrap();
    let denied = [win("program:pwsh")];
    let verdict = level.decide(&act, &denied, &sizes);
    assert_eq!(verdict.state, State::Deny, "Always deny on the bare name");
    let verdict = level.decide(&act, &[], &sizes);
    assert_eq!(verdict.state, State::Ask, "the shell asks");
}
