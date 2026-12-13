//! Which browser to start, decided from facts gathered beforehand (decision 2): pure, so every
//! case is tested without the machine's registry or folders.

use crate::BrowserError;
use std::fmt;
use std::path::{Path, PathBuf};

/// The machine's default browser, as the OS records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultBrowser {
    /// What the OS names it by: a ProgId on Windows (`ChromeHTML`, `MSEdgeHTM`,
    /// `FirefoxURL-…`), a desktop file on Linux (`google-chrome.desktop`).
    pub id: String,
    /// Its program, when the OS registers one that exists.
    pub program: Option<PathBuf>,
}

/// What reading the default browser gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultLookup {
    /// The OS names a default browser.
    Found(DefaultBrowser),
    /// It could not be read, with why in words (no association, not built on this OS, …).
    Unknown(String),
}

/// Everything [`choose`] decides from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The Browser plugin's `browser` setting, when not empty. It overrides the rest.
    pub setting: Option<PathBuf>,
    /// Whether the setting's program exists.
    pub setting_exists: bool,
    /// The machine's default browser.
    pub default: DefaultLookup,
    /// Microsoft Edge's program, when installed.
    pub edge: Option<PathBuf>,
    /// Google Chrome's program, when installed.
    pub chrome: Option<PathBuf>,
}

/// Why a browser was chosen, so `status` (and the person) can say which and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The `browser` setting names it.
    Setting,
    /// It is the machine's default browser, and Chromium-based.
    Default {
        /// The OS's name for it (ProgId, desktop file).
        id: String,
    },
    /// The default could not be used; this is an installed Edge or Chrome.
    Fallback {
        /// Why the default was not used, in words.
        default: String,
    },
}

/// The browser to start and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// A name for people: "Microsoft Edge", "Google Chrome", "Brave", or the program's name.
    pub name: String,
    /// The program to start.
    pub program: PathBuf,
    /// Why this one.
    pub reason: Reason,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Setting => write!(f, "the Browser plugin's `browser` setting names it"),
            Reason::Default { id } => write!(
                f,
                "it is this machine's default browser ({id}), which is Chromium-based"
            ),
            Reason::Fallback { default } => write!(f, "{default}; this one is installed"),
        }
    }
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} ({}): {}",
            self.name,
            self.program.display(),
            self.reason
        )
    }
}

/// The program's file name without its extension, in lower case: what the known names are
/// compared to.
fn stem(program: &Path) -> String {
    file_stem(program).to_lowercase()
}

/// The program's file name without its extension, its folders cut at `/` or `\` on every
/// system: `Path::file_stem` knows only the running system's separators, so a Windows path
/// read on Linux (the tests', a setting copied over) would keep its folders.
fn file_stem(program: &Path) -> String {
    let path = program.to_string_lossy();
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].to_owned(),
        _ => name.to_owned(),
    }
}

/// The program names of the Chromium-based browsers Papote knows, on Windows (`chrome.exe`,
/// `msedge.exe`, `brave.exe`, `vivaldi.exe`), Linux (`google-chrome-stable`,
/// `microsoft-edge`, `brave-browser`, `chromium-browser`, …) and macOS (`Google Chrome`).
const CHROMIUM: &[(&str, &str)] = &[
    ("chrome", "Google Chrome"),
    ("google-chrome", "Google Chrome"),
    ("google-chrome-stable", "Google Chrome"),
    ("google-chrome-beta", "Google Chrome Beta"),
    ("google-chrome-unstable", "Google Chrome Dev"),
    ("google chrome", "Google Chrome"),
    ("msedge", "Microsoft Edge"),
    ("microsoft-edge", "Microsoft Edge"),
    ("microsoft-edge-stable", "Microsoft Edge"),
    ("microsoft-edge-beta", "Microsoft Edge Beta"),
    ("microsoft-edge-dev", "Microsoft Edge Dev"),
    ("microsoft edge", "Microsoft Edge"),
    ("brave", "Brave"),
    ("brave-browser", "Brave"),
    ("brave browser", "Brave"),
    ("vivaldi", "Vivaldi"),
    ("vivaldi-stable", "Vivaldi"),
    ("chromium", "Chromium"),
    ("chromium-browser", "Chromium"),
    ("thorium", "Thorium"),
];

/// Whether `program` is a Chromium-based browser Papote knows by its file name. A browser not
/// listed (another fork) is still usable through the `browser` setting, which is not checked.
pub fn is_chromium(program: &Path) -> bool {
    let stem = stem(program);
    CHROMIUM.iter().any(|(name, _)| *name == stem)
}

/// A name for people: the known name, else the program's file name.
fn name_of(program: &Path) -> String {
    let stem = stem(program);
    CHROMIUM
        .iter()
        .find(|(name, _)| *name == stem)
        .map(|(_, label)| (*label).to_owned())
        .or_else(|| (stem == "firefox").then(|| "Firefox".to_owned()))
        .unwrap_or_else(|| match file_stem(program) {
            name if name.is_empty() => program.display().to_string(),
            name => name,
        })
}

/// Why the default browser is not the engine, in words. Called only when it is not a
/// Chromium-based program.
fn why_not_default(default: &DefaultLookup) -> String {
    match default {
        DefaultLookup::Unknown(why) => format!("the default browser could not be read ({why})"),
        DefaultLookup::Found(DefaultBrowser { id, program: None }) => {
            format!("the default browser ({id}) names no program that exists")
        }
        DefaultLookup::Found(DefaultBrowser {
            id,
            program: Some(program),
        }) => format!(
            "the default browser is {} ({id}), which is not Chromium-based",
            name_of(program)
        ),
    }
}

/// Chooses the engine: the setting when given (an error when its program is missing, never a
/// silent fallback), else the default browser when Chromium-based, else Edge, else Chrome.
pub fn choose(facts: &Facts) -> Result<Choice, BrowserError> {
    if let Some(path) = &facts.setting {
        if !facts.setting_exists {
            return Err(BrowserError::SettingMissing { path: path.clone() });
        }
        return Ok(Choice {
            name: name_of(path),
            program: path.clone(),
            reason: Reason::Setting,
        });
    }
    if let DefaultLookup::Found(DefaultBrowser {
        id,
        program: Some(program),
    }) = &facts.default
        && is_chromium(program)
    {
        return Ok(Choice {
            name: name_of(program),
            program: program.clone(),
            reason: Reason::Default { id: id.clone() },
        });
    }
    let seen = why_not_default(&facts.default);
    match facts.edge.as_ref().or(facts.chrome.as_ref()) {
        Some(program) => Ok(Choice {
            name: name_of(program),
            program: program.clone(),
            reason: Reason::Fallback { default: seen },
        }),
        None => Err(BrowserError::NotFound { seen }),
    }
}
