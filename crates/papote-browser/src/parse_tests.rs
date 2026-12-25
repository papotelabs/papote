//! The pieces of text the engine start reads and writes: registered command lines, the
//! command line the browser is given, and the probe of its debugging channel.

use crate::launch::{Version, args, probe, probe_answer};
use crate::lookup::program_of_command;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[test]
fn the_program_of_a_registered_command_is_its_first_word() {
    let cases = [
        (
            r#""C:\Program Files\Google\Chrome\Application\chrome.exe" --single-argument %1"#,
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        ),
        (
            r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint -url "%1""#,
            r"C:\Program Files\Mozilla Firefox\firefox.exe",
        ),
        (
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe --single-argument %1",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        ),
        (r"C:\Tools\brave.EXE", r"C:\Tools\brave.EXE"),
        ("/usr/bin/chromium %u", "/usr/bin/chromium"),
    ];
    for (command, program) in cases {
        assert_eq!(
            program_of_command(command),
            Some(PathBuf::from(program)),
            "{command}"
        );
    }
    assert_eq!(program_of_command("   "), None);
    assert_eq!(program_of_command(r#""""#), None);
}

#[test]
fn the_probe_is_browser_get_version_and_its_answer_gives_the_product() {
    assert_eq!(probe(), r#"{"id":0,"method":"Browser.getVersion"}"#);
    let answer = r#"{"id":0,"result":{"protocolVersion":"1.3","product":"HeadlessChrome/131.0.6778.86","userAgent":"Mozilla/5.0 HeadlessChrome/131.0.0.0"}}"#;
    assert_eq!(
        probe_answer(answer),
        Some(Version {
            product: "HeadlessChrome/131.0.6778.86".into(),
            user_agent: "Mozilla/5.0 HeadlessChrome/131.0.0.0".into(),
        })
    );
    assert_eq!(
        probe_answer(r#"{"id":0,"result":{}}"#),
        Some(Version::default())
    );
    assert_eq!(probe_answer(r#"{"id":7,"result":{"product":"x"}}"#), None);
    assert_eq!(probe_answer(r#"{"method":"Target.targetCreated"}"#), None);
    assert_eq!(probe_answer("not json"), None);
}

#[test]
fn the_browser_runs_headless_on_the_given_profile_with_its_channel_on_a_pipe() {
    let args = strings(None);
    assert!(args.contains(&"--headless=new".to_owned()));
    assert!(args.contains(&"--remote-debugging-pipe".to_owned()));
    assert!(args.contains(&"--user-data-dir=/data/browser/profile".to_owned()));
    assert!(
        !args
            .iter()
            .any(|a| a.starts_with("--remote-debugging-port")
                || a.starts_with("--remote-allow-origins")),
        "nothing may listen: {args:?}"
    );
    assert!(args.contains(&"--disable-blink-features=AutomationControlled".to_owned()));
    assert!(
        !args.iter().any(|a| a.starts_with("--proxy-server")),
        "no proxy given: {args:?}"
    );
}

fn strings(proxy: Option<SocketAddr>) -> Vec<String> {
    args(Path::new("/data/browser/profile"), proxy)
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn webrtc_never_uses_udp_outside_a_proxy_and_a_given_proxy_carries_every_connection() {
    let udp = "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".to_owned();
    assert!(strings(None).contains(&udp));
    let proxied = strings(Some("127.0.0.1:4455".parse().expect("an address")));
    assert!(proxied.contains(&udp));
    assert!(proxied.contains(&"--proxy-server=http://127.0.0.1:4455".to_owned()));
    assert!(proxied.contains(&"--proxy-bypass-list=<-loopback>".to_owned()));
}
