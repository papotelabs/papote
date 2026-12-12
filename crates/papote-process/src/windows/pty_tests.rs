//! What the Terminal plugin's design left unverified about ConPTY and Job objects, proved on
//! the machine: who is in the job, and what ends when this process drops the terminal or dies.

// A broken setup panics: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::pty::{Pty, PtySize, spawn};
use crate::{Io, Spec};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::JobObjects::IsProcessInJob;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    TerminateProcess, WaitForSingleObject,
};
use windows::core::BOOL;

/// Set in the environment of the helper the crash test starts.
const HELPER: &str = "PAPOTE_PTY_CRASH_HELPER";

fn cmd() -> Spec {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    Spec::new(format!(r"{root}\System32\cmd.exe")).args(["/D", "/Q", "/K"])
}

const SIZE: PtySize = PtySize { cols: 80, rows: 25 };

/// The processes whose parent is `parent`, with their executable's name in lower case.
fn children(parent: u32) -> Vec<(u32, String)> {
    // SAFETY: a snapshot of every process; the handle is closed by the `OwnedHandle`.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.unwrap();
    // SAFETY: the call succeeded: the handle is new and ours.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
    let snap = HANDLE(snapshot.as_raw_handle());
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    // SAFETY: the snapshot is open and `entry` is sized as the call asks.
    let mut more = unsafe { Process32FirstW(snap, &mut entry) }.is_ok();
    while more {
        if entry.th32ParentProcessID == parent {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            found.push((entry.th32ProcessID, name));
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snap, &mut entry) }.is_ok();
    }
    found
}

/// Polls for the child of `parent` named `name` (lower case), for up to 10 s.
fn child_named(parent: u32, name: &str) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let hit = children(parent).into_iter().find(|(_, n)| n == name);
        if let Some((pid, _)) = hit {
            return pid;
        }
        assert!(Instant::now() < deadline, "no {name} under {parent}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The console hosts under this process: `conhost.exe`, or `OpenConsole.exe`. A process
/// started without a console window (the crash helper) has one of its own already.
fn console_hosts() -> Vec<u32> {
    children(std::process::id())
        .into_iter()
        .filter(|(_, n)| n == "conhost.exe" || n == "openconsole.exe")
        .map(|(pid, _)| pid)
        .collect()
}

fn open(pid: u32) -> OwnedHandle {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
    // SAFETY: opening a process by id; the handle is closed by the `OwnedHandle`.
    let handle = unsafe { OpenProcess(access, false, pid) }.unwrap();
    // SAFETY: the call succeeded: the handle is new and ours.
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}

fn in_job(process: &OwnedHandle, job: &OwnedHandle) -> bool {
    let mut result = BOOL(0);
    // SAFETY: both handles are open; `result` is a valid place to write.
    unsafe {
        IsProcessInJob(
            HANDLE(process.as_raw_handle()),
            Some(HANDLE(job.as_raw_handle())),
            &mut result,
        )
    }
    .unwrap();
    result.as_bool()
}

fn ends_within(process: &OwnedHandle, limit: Duration) -> bool {
    let ms = u32::try_from(limit.as_millis()).unwrap();
    // SAFETY: the handle is open and was opened with SYNCHRONIZE.
    let waited = unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), ms) };
    waited == WAIT_OBJECT_0
}

/// Starts `cmd` on a terminal running `ping` (a grandchild of nothing but the shell), with its
/// output drained. Returns the terminal and the ids of the shell, of `ping` and of the
/// terminal's console host.
async fn shell_running_ping() -> (Pty, u32, u32, u32) {
    let before = console_hosts();
    let mut pty = spawn(&cmd(), SIZE).unwrap();
    let new: Vec<u32> = console_hosts()
        .into_iter()
        .filter(|pid| !before.contains(pid))
        .collect();
    assert_eq!(
        new.len(),
        1,
        "the terminal started one console host, under this process"
    );
    let mut output = pty.take_reader().unwrap();
    tokio::spawn(async move { tokio::io::copy(&mut output, &mut tokio::io::sink()).await });
    let mut input = pty.take_writer().unwrap();
    input.write_all(b"ping -n 60 127.0.0.1\r").await.unwrap();
    input.flush().await.unwrap();
    // The writer stays open in the task: dropping it would end the shell's input.
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(120)).await;
        drop(input);
    });
    let shell = pty.id().unwrap();
    let ping = tokio::task::spawn_blocking(move || child_named(shell, "ping.exe"))
        .await
        .unwrap();
    (pty, shell, ping, new[0])
}

#[tokio::test]
async fn the_tree_is_in_the_job_and_killed_with_it_and_the_console_host_is_not_in_it() {
    let _counting = super::super::CONSOLE_HOSTS_COUNTED.lock().await;
    let (mut pty, shell, ping, host) = shell_running_ping().await;
    let host = open(host);
    let (shell, ping) = (open(shell), open(ping));
    let job = pty.raw().job();
    assert!(
        in_job(&shell, job),
        "the shell, started suspended, is in the job"
    );
    assert!(in_job(&ping, job), "what the shell starts is in the job");
    assert!(
        !in_job(&host, job),
        "the console host is this process's child, not the job's"
    );
    let hosts = super::super::pty_host::hosts_job().unwrap();
    assert!(
        in_job(&host, hosts),
        "the console host is in the job that ends it with this process"
    );

    pty.kill().await.unwrap();
    let limit = Duration::from_secs(10);
    // `kill` waits for the shell; the job ends the rest of the tree a moment later.
    assert!(
        ends_within(&shell, Duration::ZERO),
        "kill waits for the shell"
    );
    assert!(
        ends_within(&ping, limit),
        "and the job ends what it started"
    );
    assert!(
        ends_within(&host, limit),
        "and the console, once closed, its host"
    );
}

/// Run only by [`the_console_host_and_the_tree_end_when_this_process_dies`], as its helper
/// process: opens a terminal, prints the ids, then waits to be killed.
#[tokio::test]
#[ignore = "a helper process of the crash test, run by it"]
async fn crash_helper() {
    if std::env::var_os(HELPER).is_none() {
        return;
    }
    let (_pty, shell, ping, host) = shell_running_ping().await;
    println!("pids {shell} {ping} {host}");
    tokio::time::sleep(Duration::from_secs(60)).await;
}

#[tokio::test]
async fn the_console_host_and_the_tree_end_when_this_process_dies() {
    let helper = Spec::new(std::env::current_exe().unwrap())
        .args([
            "windows::pty::tests::crash_helper",
            "--exact",
            "--ignored",
            "--nocapture",
        ])
        .env(HELPER, "1")
        .stdout(Io::Piped);
    let mut helper = crate::spawn(&helper).unwrap();
    let mut lines = BufReader::new(helper.take_stdout().unwrap()).lines();
    let pids = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(line) = lines.next_line().await.unwrap() {
            if let Some(pids) = line.strip_prefix("pids ") {
                return pids.split(' ').map(|p| p.parse().unwrap()).collect();
            }
        }
        Vec::<u32>::new()
    })
    .await
    .unwrap();
    assert_eq!(pids.len(), 3, "the helper printed its pids");
    let opened: Vec<OwnedHandle> = pids.iter().map(|pid| open(*pid)).collect();

    // A crash: the helper alone ends, with no chance to close anything. Its job (an outer one,
    // this test's) stays open, so what ends below ends by the helper's death alone.
    let me = open(helper.id().unwrap());
    // SAFETY: the handle is open and was opened with PROCESS_TERMINATE.
    unsafe { TerminateProcess(HANDLE(me.as_raw_handle()), 9) }.unwrap();
    for (process, what) in opened.iter().zip(["shell", "ping", "console host"]) {
        assert!(
            ends_within(process, Duration::from_secs(10)),
            "the {what} ends when its terminal's owner dies"
        );
    }
}

/// Ctrl C typed in the terminal (byte 0x03) interrupts what runs in front, even when this
/// process was started ignoring it, as a parent that starts it in a new process group (Node's
/// `detached`, `start /b`) leaves it: the console's programs inherit that state.
#[tokio::test]
async fn ctrl_c_interrupts_the_program_in_front_though_this_process_ignores_it() {
    // Its terminal's console host would be counted by the test that counts them.
    let _counting = super::super::CONSOLE_HOSTS_COUNTED.lock().await;
    // SAFETY: no handler routine, only the process's "ignore Ctrl C" state.
    unsafe { SetConsoleCtrlHandler(None, true) }.unwrap();
    let mut pty = spawn(&cmd(), SIZE).unwrap();
    let mut output = pty.take_reader().unwrap();
    tokio::spawn(async move { tokio::io::copy(&mut output, &mut tokio::io::sink()).await });
    let mut input = pty.take_writer().unwrap();
    input.write_all(b"ping -n 60 127.0.0.1\r").await.unwrap();
    input.flush().await.unwrap();
    let shell = pty.id().unwrap();
    let ping = tokio::task::spawn_blocking(move || child_named(shell, "ping.exe"))
        .await
        .unwrap();
    let (mut ping, shell) = (open(ping), open(shell));

    // `ping` is in the snapshot before it has joined the console, and a Ctrl C typed before
    // then reaches `cmd` alone, which ignores it while it waits for a program: it is typed
    // again until ping ends. Had ping inherited the ignoring, none would end it.
    let mut ended = false;
    for _ in 0..10 {
        input.write_all(b"\x03").await.unwrap();
        input.flush().await.unwrap();
        (ping, ended) = ends_within_off_runtime(ping, Duration::from_secs(1)).await;
        if ended {
            break;
        }
    }
    assert!(ended, "ping ends on Ctrl C");
    let (_, ended) = ends_within_off_runtime(shell, Duration::from_millis(500)).await;
    assert!(!ended, "the shell stays, at its prompt");
}

/// [`ends_within`] on a blocking thread, so the terminal's output keeps being read meanwhile.
async fn ends_within_off_runtime(process: OwnedHandle, limit: Duration) -> (OwnedHandle, bool) {
    tokio::task::spawn_blocking(move || {
        let ended = ends_within(&process, limit);
        (process, ended)
    })
    .await
    .unwrap()
}
