//! Starts and stops a real engine (build piece 1 of the Browser plugin), its debugging channel
//! on a pipe. On Windows a browser must be found; elsewhere a machine with none skips, saying
//! so. Run with `--nocapture` to see which browser was chosen and why.

use crate::common;

use papote_browser::{BrowserError, BrowserService, CdpPipe, EngineConfig, EngineInfo};
use papote_process::{Limits, Spec, run};
use std::time::Duration;

/// A service on a fresh data folder, with `idle` as its idle time and the tests' start budget.
/// A test that starts it holds its [`common::turn`] first.
fn service(data: &tempfile::TempDir, idle: Duration) -> BrowserService {
    let mut config = EngineConfig::new(data.path());
    config.idle = idle;
    config.start_timeout = common::START_BUDGET;
    BrowserService::new(config)
}

/// Starts the engine, or `None` when this machine has no browser and is not Windows.
async fn start(service: &BrowserService) -> Option<EngineInfo> {
    match service.start().await {
        Ok(info) => {
            println!("chosen: {} ({})", info.browser, info.product);
            Some(info)
        }
        Err(e @ BrowserError::NotFound { .. }) if !cfg!(windows) => {
            println!("skipped: {e}");
            None
        }
        Err(e) => panic!("the engine did not start: {e}"),
    }
}

/// Sends `Browser.getVersion` as command `id` over the pipe and returns its answer.
async fn get_version(cdp: &CdpPipe, id: u32) -> String {
    let command = format!(r#"{{"id":{id},"method":"Browser.getVersion"}}"#);
    cdp.send(command)
        .await
        .expect("the channel takes a command");
    let answer = async {
        while let Some(message) = cdp.recv().await {
            if message.starts_with(&format!(r#"{{"id":{id},"#)) {
                return message;
            }
        }
        panic!("the channel ended before answering");
    };
    tokio::time::timeout(Duration::from_secs(10), answer)
        .await
        .expect("an answer within 10 s")
}

/// Runs a PowerShell script and returns its output lines. Windows PowerShell is named by its
/// full path under `SystemRoot`: a PATH without `System32\WindowsPowerShell` (a sandbox's) would
/// not find `powershell` by name.
async fn powershell(script: &str) -> Vec<String> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let program =
        std::path::Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let spec = Spec::new(program).args(["-NoProfile", "-NonInteractive", "-Command", script]);
    let limits = Limits {
        timeout: Duration::from_secs(60),
        max_output: 1 << 20,
    };
    let done = run(&spec, limits).await.expect("powershell runs");
    assert!(
        done.status.is_some_and(|s| s.success()),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    String::from_utf8_lossy(&done.stdout)
        .lines()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

/// The browser's process tree on Windows, and every TCP socket listening in it, as
/// `address:port pid`; with the count of listening sockets on the whole machine, so an empty
/// answer is known to come from a query that works.
///
/// A process names its parent by id only, and ids are reused: a system process whose parent
/// ended at boot (`wininit`'s) names an id a browser helper may hold now. A child is never older
/// than its parent, so a process older than the tree member its parent id names is left out;
/// without that the walk took in the machine's services and their sockets.
async fn tree_and_listeners(pid: u32) -> (Vec<u32>, Vec<String>, usize) {
    let script = format!(
        "$all = Get-CimInstance Win32_Process | \
         Select-Object ProcessId, ParentProcessId, CreationDate; \
         $born = @{{}}; \
         $all | Where-Object {{ $_.ProcessId -eq {pid} }} | \
         ForEach-Object {{ $born[$_.ProcessId] = $_.CreationDate }}; \
         do {{ $more = @($all | Where-Object {{ $born.ContainsKey($_.ParentProcessId) -and \
         -not $born.ContainsKey($_.ProcessId) -and \
         $_.CreationDate -ge $born[$_.ParentProcessId] }}); \
         $more | ForEach-Object {{ $born[$_.ProcessId] = $_.CreationDate }} \
         }} while ($more.Count -gt 0); \
         $tree = @({pid}) + @($born.Keys | Where-Object {{ $_ -ne {pid} }}); \
         'tree ' + ($tree -join ','); \
         $listening = @(Get-NetTCPConnection -State Listen); \
         'all ' + $listening.Count; \
         $listening | Where-Object {{ $tree -contains $_.OwningProcess }} | \
         ForEach-Object {{ 'listen ' + $_.LocalAddress + ':' + $_.LocalPort + ' ' + $_.OwningProcess }}"
    );
    let lines = powershell(&script).await;
    let mut tree = Vec::new();
    let mut listeners = Vec::new();
    let mut all = 0;
    for line in lines {
        if let Some(ids) = line.strip_prefix("tree ") {
            tree = ids.split(',').filter_map(|p| p.parse().ok()).collect();
        } else if let Some(count) = line.strip_prefix("all ") {
            all = count.parse().unwrap_or(0);
        } else if let Some(listener) = line.strip_prefix("listen ") {
            listeners.push(listener.to_owned());
        }
    }
    (tree, listeners, all)
}

/// Which of `pids` still run, waiting up to 10 s for them all to be gone.
async fn left_running(pids: &[u32]) -> Vec<u32> {
    let list = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "Get-Process -Id {list} -ErrorAction SilentlyContinue | ForEach-Object {{ $_.Id }}; exit 0"
    );
    let mut left = Vec::new();
    for _ in 0..20 {
        left = powershell(&script)
            .await
            .iter()
            .filter_map(|l| l.parse().ok())
            .collect();
        if left.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    left
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engine_answers_over_the_pipe_listens_nowhere_and_stops() {
    let _turn = common::turn().await;
    let data = tempfile::tempdir().expect("temp folder");
    let service = service(&data, Duration::from_secs(600));
    let Some(info) = start(&service).await else {
        return;
    };
    println!("why: {}", info.browser.reason);
    assert!(!info.product.is_empty(), "the probe gave the product");
    let answer = get_version(&info.cdp, 1).await;
    println!("Browser.getVersion over the pipe: {answer}");
    assert!(
        answer.contains(&format!(r#""product":"{}""#, info.product)),
        "{answer}"
    );

    let profile = data.path().join("browser").join("profile");
    assert!(profile.is_dir(), "Papote's own profile folder is used");
    assert!(
        !profile.join("DevToolsActivePort").exists(),
        "Chromium writes DevToolsActivePort only when it listens on a port"
    );
    let pid = info.pid.expect("a running browser has a pid");
    let mut tree = vec![pid];
    if cfg!(windows) {
        let (found, listeners, all) = tree_and_listeners(pid).await;
        println!(
            "browser tree: {found:?}; machine listening sockets: {all}; the tree's: {listeners:?}"
        );
        assert!(found.len() > 1, "the browser's helper processes are found");
        assert!(
            all > 0,
            "the listening-socket query sees the machine's sockets"
        );
        assert!(listeners.is_empty(), "nothing listens: {listeners:?}");
        tree = found;
    }

    let again = service.start().await.expect("second start");
    assert_eq!(again.pid, info.pid, "one engine, reused");
    let answer = get_version(&again.cdp, 2).await;
    assert!(answer.contains("Headless"), "{answer}");

    assert!(service.stop().await.expect("stop"), "an engine ran");
    assert!(service.running().await.is_none());
    let ended = tokio::time::timeout(Duration::from_secs(10), info.cdp.recv()).await;
    assert_eq!(ended.ok(), Some(None), "the channel ends with the browser");
    assert!(info.cdp.send("{}".to_owned()).await.is_err());
    if cfg!(windows) {
        let left = left_running(&tree).await;
        assert!(left.is_empty(), "processes left after the stop: {left:?}");
    }
    assert!(!service.stop().await.expect("second stop"), "nothing left");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engine_stops_when_idle() {
    let _turn = common::turn().await;
    let data = tempfile::tempdir().expect("temp folder");
    let service = service(&data, Duration::from_secs(2));
    let Some(info) = start(&service).await else {
        return;
    };
    // A use pushes the stop back.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    service.touch();
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(
        service.running().await.is_some(),
        "touched 1.2 s ago: still running"
    );
    // The service lets the engine go once idle. Its channel is not waited on here: on a machine
    // where Edge runs for the first time (every CI runner), a process Edge starts outside its
    // tree can hold the pipe open for a while after the stop.
    let stopped = tokio::time::timeout(Duration::from_secs(10), async {
        while service.running().await.is_some() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(stopped.is_ok(), "stopped after 2 idle seconds");
    drop(info);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setting_naming_a_missing_program_says_so() {
    let data = tempfile::tempdir().expect("temp folder");
    let mut config = EngineConfig::new(data.path());
    config.browser = Some(data.path().join("no-such-browser.exe"));
    let error = BrowserService::new(config)
        .start()
        .await
        .expect_err("nothing to start");
    assert!(
        error.to_string().contains("`browser` setting names")
            && error.to_string().contains("which does not exist"),
        "{error}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn chrome_starts_through_the_setting() {
    let Some(chrome) = papote_browser::facts(None)
        .await
        .expect("the lookup ran")
        .chrome
    else {
        println!("skipped: Chrome is not installed");
        return;
    };
    let _turn = common::turn().await;
    let data = tempfile::tempdir().expect("temp folder");
    let mut config = EngineConfig::new(data.path());
    config.browser = Some(chrome);
    config.start_timeout = common::START_BUDGET;
    let service = BrowserService::new(config);
    let info = service.start().await.expect("Chrome starts");
    println!("chosen: {} ({})", info.browser, info.product);
    assert_eq!(info.browser.reason, papote_browser::Reason::Setting);
    let answer = get_version(&info.cdp, 1).await;
    assert!(answer.contains("Headless"), "{answer}");
    assert!(service.stop().await.expect("stop"));
}

/// A clock stopped at the epoch: the test reads the rows, not their times.
struct Epoch;

impl papote_core::time::Clock for Epoch {
    fn now(&self) -> papote_core::time::Timestamp {
        papote_core::time::Timestamp(0)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_running_engine_is_registered_as_the_browser() {
    use papote_core::process_owners::{ProcessOwner, ProcessOwners};
    let _turn = common::turn().await;
    let data = tempfile::tempdir().expect("temp folder");
    let owners = ProcessOwners::new(std::sync::Arc::new(Epoch));
    let mut config = EngineConfig::new(data.path());
    config.start_timeout = common::START_BUDGET;
    let service = BrowserService::with_owners(config, owners.clone());
    let Some(info) = start(&service).await else {
        return;
    };
    let rows: Vec<_> = owners
        .snapshot()
        .into_iter()
        .map(|r| (Some(r.pid), r.owner))
        .collect();
    assert_eq!(rows, [(info.pid, ProcessOwner::Browser)]);
    assert!(service.stop().await.expect("it stops"));
    assert!(owners.snapshot().is_empty(), "its row goes with it");
}
