//! Which browser is chosen, from facts (decision 2).

use crate::{BrowserError, Choice, DefaultBrowser, DefaultLookup, Facts, Reason, choose};
use std::path::PathBuf;

const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";

fn default(id: &str, program: Option<&str>) -> DefaultLookup {
    DefaultLookup::Found(DefaultBrowser {
        id: id.to_owned(),
        program: program.map(PathBuf::from),
    })
}

fn facts(default: DefaultLookup, edge: bool, chrome: bool) -> Facts {
    Facts {
        setting: None,
        setting_exists: false,
        default,
        edge: edge.then(|| PathBuf::from(EDGE)),
        chrome: chrome.then(|| PathBuf::from(CHROME)),
    }
}

fn chosen(facts: &Facts) -> Choice {
    match choose(facts) {
        Ok(choice) => choice,
        Err(e) => panic!("expected a choice, got: {e}"),
    }
}

#[test]
fn a_chromium_based_default_is_chosen() {
    let brave = r"C:\Users\x\AppData\Local\BraveSoftware\Brave-Browser\Application\brave.exe";
    let choice = chosen(&facts(default("BraveHTML", Some(brave)), true, true));
    assert_eq!(choice.name, "Brave");
    assert_eq!(choice.program, PathBuf::from(brave));
    assert_eq!(
        choice.reason,
        Reason::Default {
            id: "BraveHTML".into()
        }
    );
    assert!(
        choice
            .to_string()
            .contains("default browser (BraveHTML), which is Chromium-based"),
        "{choice}"
    );
}

#[test]
fn a_firefox_default_falls_back_to_edge_first() {
    let firefox = r"C:\Program Files\Mozilla Firefox\firefox.exe";
    let choice = chosen(&facts(
        default("FirefoxURL-308046B0AF4A39CB", Some(firefox)),
        true,
        true,
    ));
    assert_eq!(choice.name, "Microsoft Edge");
    assert_eq!(
        choice.reason,
        Reason::Fallback {
            default: "the default browser is Firefox (FirefoxURL-308046B0AF4A39CB), which is \
                      not Chromium-based"
                .into()
        }
    );
}

#[test]
fn chrome_is_used_when_edge_is_missing() {
    let choice = chosen(&facts(
        DefaultLookup::Unknown("no ProgId".into()),
        false,
        true,
    ));
    assert_eq!(choice.name, "Google Chrome");
    assert!(
        choice
            .to_string()
            .contains("the default browser could not be read (no ProgId)")
    );
}

#[test]
fn a_default_whose_program_is_gone_falls_back() {
    let choice = chosen(&facts(default("ChromeHTML", None), true, false));
    assert_eq!(choice.name, "Microsoft Edge");
    assert!(
        choice
            .to_string()
            .contains("the default browser (ChromeHTML) names no program that exists")
    );
}

#[test]
fn with_no_browser_the_error_says_so_plainly() {
    let firefox = "/usr/bin/firefox";
    let error = choose(&facts(
        default("firefox.desktop", Some(firefox)),
        false,
        false,
    ));
    let Err(error @ BrowserError::NotFound { .. }) = error else {
        panic!("expected NotFound, got {error:?}");
    };
    assert_eq!(
        error.to_string(),
        "no Chromium-based browser was found: the default browser is Firefox \
         (firefox.desktop), which is not Chromium-based, and neither Microsoft Edge nor Google \
         Chrome is installed. Install one of them, or set the Browser plugin's `browser` \
         setting to the program of a Chromium-based browser"
    );
}

#[test]
fn the_setting_overrides_a_chromium_default() {
    let mut f = facts(default("ChromeHTML", Some(CHROME)), true, true);
    f.setting = Some(PathBuf::from(r"D:\Tools\Vivaldi\vivaldi.exe"));
    f.setting_exists = true;
    let choice = chosen(&f);
    assert_eq!(choice.name, "Vivaldi");
    assert_eq!(choice.reason, Reason::Setting);
}

#[test]
fn a_setting_naming_a_missing_program_is_an_error_not_a_fallback() {
    let mut f = facts(default("ChromeHTML", Some(CHROME)), true, true);
    f.setting = Some(PathBuf::from(r"D:\nowhere\chrome.exe"));
    let error = choose(&f);
    assert!(
        matches!(error, Err(BrowserError::SettingMissing { .. })),
        "{error:?}"
    );
}

#[test]
fn chromium_programs_are_known_by_name_on_each_os() {
    for program in [
        r"C:\x\chrome.exe",
        r"C:\x\MSEDGE.EXE",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/microsoft-edge",
        "/usr/bin/brave-browser",
        "/usr/bin/chromium-browser",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    ] {
        assert!(crate::is_chromium(&PathBuf::from(program)), "{program}");
    }
    for program in [
        r"C:\x\firefox.exe",
        "/usr/bin/firefox",
        r"C:\x\launcher.exe",
    ] {
        assert!(!crate::is_chromium(&PathBuf::from(program)), "{program}");
    }
}
