//! The busy rule without a PTY, on every OS: the probe's answer, the prompt test, the wire.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::*;
use crate::emulator::{Emulator, TermSize};

fn ping() -> Vec<ForegroundProcess> {
    vec![ForegroundProcess {
        pid: 42,
        name: Some("ping.exe".into()),
    }]
}

/// The rule as Windows applies it: the probe sees child processes only.
fn on_windows(found: Vec<ForegroundProcess>, before_cursor: Option<&str>) -> Busy {
    Busy::judge(Ok(found), || before_cursor.map(str::to_owned), false)
}

#[test]
fn a_failed_probe_is_unknown_whatever_the_screen_shows() {
    for sees_all in [true, false] {
        let failed = Err(SessionError::Io(std::io::Error::other("probe")));
        let busy = Busy::judge(failed, || Some("C:\\x>".into()), sees_all);
        assert_eq!(busy, Busy::Unknown);
    }
}

#[test]
fn a_program_seen_is_running_and_the_screen_is_not_read() {
    let busy = Busy::judge(Ok(ping()), || unreachable!("not read"), false);
    assert_eq!(busy, Busy::Running(ping()));
}

#[test]
fn on_unix_no_program_seen_is_idle_without_reading_the_screen() {
    let busy = Busy::judge(Ok(Vec::new()), || unreachable!("not read"), true);
    assert_eq!(busy, Busy::Idle);
}

#[test]
fn on_windows_no_program_seen_is_idle_only_back_at_a_prompt() {
    // PowerShell's `Start-Sleep` leaves the cursor on an empty row.
    assert_eq!(on_windows(Vec::new(), Some("")), Busy::Unknown);
    assert_eq!(on_windows(Vec::new(), Some("PS C:\\x> ")), Busy::Idle);
    // No line to read: the alternate screen, or text after the cursor.
    assert_eq!(on_windows(Vec::new(), None), Busy::Unknown);
}

#[test]
fn a_wsl_session_running_a_linux_program_is_unknown_and_idle_at_its_prompt() {
    // `sleep 30` in WSL: no Windows process but wsl.exe's helpers, the cursor below the command.
    let mut emulator = Emulator::new(TermSize::new(80, 24), 100);
    emulator.feed(b"user@host:~$ sleep 30\r\n");
    assert_eq!(
        on_windows(Vec::new(), emulator.before_cursor().as_deref()),
        Busy::Unknown
    );
    emulator.feed(b"user@host:~$ ");
    assert_eq!(
        on_windows(Vec::new(), emulator.before_cursor().as_deref()),
        Busy::Idle
    );
}

#[test]
fn shells_prompts_are_prompts() {
    for prompt in [
        "PS C:\\Users\\me> ",
        "PS C:\\x>",
        "PS C:\\x>>> ",
        "PS /home/me> ",
        "C:\\x>",
        "C:\\>",
        "\\\\server\\share>",
        "user@host:~$ ",
        "user@host:~/a b$",
        "[user@host dir]$ ",
        "bash-5.2$ ",
        "$ ",
        "$",
        "root#",
        "root@host:/# ",
        "# ",
        "host% ",
        "user@host ~ % ",
        "%",
        "❯ ",
        "~/x on main ❯ ",
        "$  ",
    ] {
        assert!(looks_like_prompt(prompt), "{prompt:?}");
    }
}

#[test]
fn what_is_not_a_prompt_is_not() {
    for line in [
        "",
        "   ",
        "hello world",
        ">>> ",
        ">> ",
        "> ",
        "PS> ",
        "PS C:\\x> Start-Sleep 30",
        "C:\\x>dir",
        "C:\\x>>",
        "user@host:~$ sleep 30",
        "PS C:\\x> echo $",
        "####",
        "postgres=# ",
        "Downloading 45%",
        "Downloading 45 %",
        "Password: ",
        "Continue? [y/N] ",
        "Press any key to continue . . . ",
        "mysql> ",
        "$   ",
        "x>",
    ] {
        assert!(!looks_like_prompt(line), "{line:?}");
    }
}

#[test]
fn the_wire_says_true_false_or_null() {
    let wire = |busy: Busy| serde_json::to_value(busy).unwrap();
    assert_eq!(wire(Busy::Running(ping())), serde_json::json!(true));
    assert_eq!(wire(Busy::Idle), serde_json::json!(false));
    assert_eq!(wire(Busy::Unknown), serde_json::Value::Null);
}
