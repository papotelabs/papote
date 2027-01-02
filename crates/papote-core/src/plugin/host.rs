//! `permissions.host` (wiki: Plugin manifest › 7. Permissions; Screenshot plugin › 6.
//! Permissions; Browser plugin › Contributions › 3): what a plugin may ask Papote itself to do
//! for it. Most values are for its **views** (the shell and the desktop app enforce them); one,
//! [`HostCapability::Browser`], is for its **backend**, and the plugin host enforces it on
//! every `browser.*` request.
//!
//! The values are a closed list: the reader refuses an unknown one, so a new capability needs a
//! new variant here, not a new manifest key. The core reads them, records them in the grant and
//! serves them in the plugin's view. Which of them are **large** is decided here, never read from the manifest, so
//! a plugin cannot understate them.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One host capability a plugin may use: its views, or for [`HostCapability::Browser`] its
/// backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum HostCapability {
    /// The shell's `ui-capture` rebuilds Papote's own window from the page.
    #[serde(rename = "capture.window")]
    CaptureWindow,
    /// `ui-capture` reads the screen under the mouse (desktop app). Large: it sees everything
    /// on screen, other programs and secrets Papote cannot know of included.
    #[serde(rename = "capture.screen")]
    CaptureScreen,
    /// `ui-capture` writes an image to the clipboard (later, a view writes text). There is no
    /// clipboard read.
    #[serde(rename = "clipboard.write")]
    ClipboardWrite,
    /// A `global: true` command's key works while Papote is not in front. Large: it takes the
    /// key from every program.
    #[serde(rename = "globalKey")]
    GlobalKey,
    /// The backend may send the core's `browser.*` requests (wiki: Browser plugin, decision
    /// 11). Large: the pages are opened in Papote's one browser profile, signed in wherever the
    /// person signed in, and can reach the person's network.
    #[serde(rename = "browser")]
    Browser,
    /// With [`HostCapability::Browser`]: the views the manifest marks `actsForPerson` may drive
    /// **the person's own page**, which the origin rules do not limit (`file:`, the person's
    /// private network, every site signed in to the profile). Large. Asked apart from `browser`
    /// so that the add card names it and the grant records it: the host answers the person's
    /// page only when the recorded grant holds it, never on the manifest's word.
    #[serde(rename = "browser.person")]
    BrowserPerson,
    /// The backend may send the core's `terminal.*` requests (wiki: Terminal plugin, Decision
    /// 1): shells on a pseudo-terminal, held by the core, that the person and agents type into.
    /// Large: a shell runs any program as the person, reaches any file they can and their
    /// network outside Papote's proxy; it is not sandboxed and cannot be.
    #[serde(rename = "terminal")]
    Terminal,
    /// With [`HostCapability::Terminal`]: the views the manifest marks `actsForPerson` may send
    /// `terminal.*` requests **as the person**: open sessions that are the person's, type into
    /// any of them and read them, with no session rule limiting them. Large. The counterpart of
    /// [`HostCapability::BrowserPerson`], and apart from it: each family checks its own, so a
    /// plugin granted one does not act as the person in the other. The host answers a person's
    /// view only when the recorded grant holds it, never on the manifest's word.
    #[serde(rename = "terminal.person")]
    TerminalPerson,
    /// The backend may send the core's `run.*` requests (wiki: Runner plugin, Where the
    /// processes live; Decision 1): runs of the workspace's scripts, held by the core, each one
    /// process tree with the person's environment. Large: a run executes any program as the
    /// person, reaches any file they can and their network outside Papote's proxy, and is not
    /// sandboxed.
    #[serde(rename = "run")]
    Run,
    /// With [`HostCapability::Run`]: the views the manifest marks `actsForPerson` may send
    /// `run.*` requests **as the person**: start and stop any run, an agent's included, with
    /// no approval asked. Large. Apart from `terminal.person` and `browser.person`: each
    /// family checks its own. The host answers a person's view only when the recorded grant
    /// holds it, never on the manifest's word.
    #[serde(rename = "run.person")]
    RunPerson,
    /// The backend may send the core's `automation.*` requests (wiki: Automated notes › The
    /// host capability and the server's methods): it lists automations the core's scheduler
    /// then runs unattended, each a turn of an agent with that agent's tools, paid from the
    /// person's providers. Large. It never approves one: whether an automation runs on this
    /// computer is the person's press, sent by the shell itself. The host answers only when
    /// the recorded grant holds it, read at each request.
    #[serde(rename = "automation")]
    Automation,
    /// A view may ask Papote to show a folder of this computer in the file manager
    /// (`plugin.reveal`, wiki: Plugin SDK › Show in Explorer). The server opens the manager on a
    /// **folder** (a file's own folder, never the file) the person can see, only when the server
    /// runs on their computer; it never runs, opens or reads anything in it. Not large.
    #[serde(rename = "reveal")]
    Reveal,
    /// The backend may send the core's `conversation.list` (wiki: Plugin runtime › Protocol,
    /// `conversation.*`), and the plugin's views hear `conversations.changed`: the
    /// conversations of its own workspace, their states, tags, agents, dates and costs, never
    /// a message, a prompt or a tool's input or output. Not large: read only, and what the
    /// workspace's list already shows the person (`papote.list_conversations` is small too).
    /// The host answers only when the recorded grant holds it, read at each request.
    #[serde(rename = "conversations.read")]
    ConversationsRead,
    /// A view may ask the server for the phone pairing (`phone.pairing`): the address and the
    /// access key a phone signs in with, and turn the server's LAN listener on and off
    /// (`phone.enable`, `phone.disable`). Large: the key lets anyone into Papote as the person.
    /// The server answers only when the recorded grant holds it, read at each request.
    #[serde(rename = "pairing")]
    Pairing,
}

impl HostCapability {
    /// Every capability, in the order the add card lists them.
    pub const ALL: [Self; 14] = [
        Self::CaptureWindow,
        Self::CaptureScreen,
        Self::ClipboardWrite,
        Self::GlobalKey,
        Self::Browser,
        Self::BrowserPerson,
        Self::Terminal,
        Self::TerminalPerson,
        Self::Run,
        Self::RunPerson,
        Self::Automation,
        Self::Reveal,
        Self::ConversationsRead,
        Self::Pairing,
    ];

    /// The value as the manifest writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CaptureWindow => "capture.window",
            Self::CaptureScreen => "capture.screen",
            Self::ClipboardWrite => "clipboard.write",
            Self::GlobalKey => "globalKey",
            Self::Browser => "browser",
            Self::BrowserPerson => "browser.person",
            Self::Terminal => "terminal",
            Self::TerminalPerson => "terminal.person",
            Self::Run => "run",
            Self::RunPerson => "run.person",
            Self::Automation => "automation",
            Self::Reveal => "reveal",
            Self::ConversationsRead => "conversations.read",
            Self::Pairing => "pairing",
        }
    }

    /// Whether the add card flags it as large: the core's list, whatever the manifest says.
    pub fn large(self) -> bool {
        matches!(
            self,
            Self::CaptureScreen
                | Self::GlobalKey
                | Self::Browser
                | Self::BrowserPerson
                | Self::Terminal
                | Self::TerminalPerson
                | Self::Run
                | Self::RunPerson
                | Self::Automation
                | Self::Pairing
        )
    }

    /// The add card's line for it, as the wiki's table words it. The shell draws its own,
    /// translated, copy; this one is the reference and the model-facing text.
    pub fn label(self) -> &'static str {
        match self {
            Self::CaptureWindow => "Can read what Papote shows, to take screenshots",
            Self::CaptureScreen => {
                "Can read everything on your screen when you ask for a screenshot, including \
                 what Papote cannot know is secret"
            }
            Self::ClipboardWrite => "Can put things on your clipboard",
            Self::GlobalKey => "Takes a key from every program while Papote runs",
            Self::Browser => {
                "Drives a browser signed in with your Papote profile: it can open pages, read \
                 them and act on sites where you signed in, and reach your network"
            }
            Self::BrowserPerson => {
                "Acts as you in that browser from its own views, at any time they are shown: \
                 any site you signed in to, your local files and your private network, with \
                 no address asked"
            }
            Self::Terminal => {
                "Runs shells on your computer as you, in terminals you and agents can type into: \
                 any program and any file you can reach, and your network outside Papote's \
                 proxy"
            }
            Self::TerminalPerson => {
                "Acts as you in those terminals from its own views, at any time they are shown: \
                 opens shells as you, types into every session, yours and the agents', and \
                 reads them all"
            }
            Self::Run => {
                "Runs your project's commands on your computer as you: any program and any file \
                 you can reach, with your environment, and your network outside Papote's proxy"
            }
            Self::RunPerson => "From the Runner tab, starts, stops and reads any run as you",
            Self::Automation => {
                "Has agents run on their own on your computer, on a schedule, with their tools, \
                 and pays for it from your providers"
            }
            Self::Reveal => "Can show a folder in your file manager when you press a button",
            Self::ConversationsRead => {
                "Sees this workspace's conversations: their titles, states, tags, agents and \
                 costs, never what is said in them"
            }
            Self::Pairing => {
                "Shows the address and access key a phone signs in with, and opens your \
                 computer to your network for it: whoever holds the key gets into Papote as you"
            }
        }
    }
}

impl std::fmt::Display for HostCapability {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One host capability a plugin asks for, with whether it is large: what the add card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HostFlag {
    /// The capability.
    pub capability: HostCapability,
    /// From [`HostCapability::large`]: computed, never read from the manifest.
    pub large: bool,
}

/// The flags of `host`, in the manifest's order (the reader has refused duplicates).
pub fn host_flags(host: &[HostCapability]) -> Vec<HostFlag> {
    host.iter()
        .map(|&capability| HostFlag {
            capability,
            large: capability.large(),
        })
        .collect()
}

/// Refuses a value listed twice; unknown values are already refused when the list is read.
pub(super) fn check_host_list(host: &[HostCapability]) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    match host.iter().find(|c| !seen.insert(**c)) {
        Some(twice) => Err(format!(
            "permissions.host: {:?} is listed twice",
            twice.as_str()
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_reads_as_the_manifest_writes_it() {
        for c in HostCapability::ALL {
            let json = serde_json::to_value(c).unwrap();
            assert_eq!(json, c.as_str());
            assert_eq!(serde_json::from_value::<HostCapability>(json).unwrap(), c);
        }
    }

    #[test]
    fn unknown_and_miscased_values_are_refused() {
        for bad in [
            "capture",
            "clipboard.read",
            "globalkey",
            "Capture.Window",
            "Browser",
            "browser.open",
            "",
        ] {
            assert!(
                serde_json::from_value::<HostCapability>(bad.into()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn screen_global_key_and_browser_are_large() {
        let flags = host_flags(&HostCapability::ALL);
        let large: Vec<bool> = flags.iter().map(|f| f.large).collect();
        assert_eq!(
            large,
            [
                false, true, false, true, true, true, true, true, true, true, true, false, false,
                true
            ]
        );
        assert_eq!(
            serde_json::to_value(flags[6]).unwrap(),
            serde_json::json!({ "capability": "terminal", "large": true })
        );
        assert_eq!(
            serde_json::to_value(flags[4]).unwrap(),
            serde_json::json!({ "capability": "browser", "large": true })
        );
        assert_eq!(
            serde_json::to_value(flags[1]).unwrap(),
            serde_json::json!({ "capability": "capture.screen", "large": true })
        );
    }

    #[test]
    fn the_card_lines_are_the_wikis() {
        assert_eq!(
            HostCapability::ClipboardWrite.label(),
            "Can put things on your clipboard"
        );
        assert!(
            HostCapability::CaptureScreen
                .label()
                .contains("everything on your screen")
        );
        assert!(
            HostCapability::Browser
                .label()
                .contains("signed in with your Papote profile")
        );
        assert!(!HostCapability::Browser.label().contains("  "));
        assert!(
            HostCapability::Terminal
                .label()
                .starts_with("Runs shells on your computer as you")
        );
        let person = HostCapability::TerminalPerson.label();
        assert!(
            person.starts_with("Acts as you in those terminals"),
            "{person}"
        );
        assert!(!person.contains("  "), "{person}");
        assert_eq!(
            serde_json::to_value(host_flags(&HostCapability::ALL)[7]).unwrap(),
            serde_json::json!({ "capability": "terminal.person", "large": true })
        );
    }

    #[test]
    fn the_run_lines_are_the_runner_pages_word_for_word() {
        assert_eq!(
            HostCapability::Run.label(),
            "Runs your project's commands on your computer as you: any program and any file you \
             can reach, with your environment, and your network outside Papote's proxy"
        );
        assert!(!HostCapability::Run.label().contains("  "));
        assert_eq!(
            HostCapability::RunPerson.label(),
            "From the Runner tab, starts, stops and reads any run as you"
        );
        assert_eq!(
            serde_json::to_value(host_flags(&HostCapability::ALL)[9]).unwrap(),
            serde_json::json!({ "capability": "run.person", "large": true })
        );
        assert_eq!(HostCapability::Run.as_str(), "run");
    }

    #[test]
    fn automation_is_large_and_worded_as_the_automated_notes_page() {
        assert_eq!(
            HostCapability::Automation.label(),
            "Has agents run on their own on your computer, on a schedule, with their tools, and \
             pays for it from your providers"
        );
        assert_eq!(
            serde_json::to_value(host_flags(&[HostCapability::Automation])).unwrap(),
            serde_json::json!([{ "capability": "automation", "large": true }])
        );
    }

    #[test]
    fn reading_conversations_is_not_large_and_says_no_content_is_read() {
        let c = HostCapability::ConversationsRead;
        assert_eq!(serde_json::to_value(c).unwrap(), "conversations.read");
        assert!(!c.large());
        assert!(c.label().ends_with("never what is said in them"));
        assert!(!c.label().contains("  "));
    }

    #[test]
    fn pairing_is_large_and_says_the_key_gets_in_as_the_person() {
        let c = HostCapability::Pairing;
        assert_eq!(serde_json::to_value(c).unwrap(), "pairing");
        assert_eq!(
            serde_json::to_value(host_flags(&[c])).unwrap(),
            serde_json::json!([{ "capability": "pairing", "large": true }])
        );
        assert!(c.label().contains("access key"));
        assert!(!c.label().contains("  "));
    }

    #[test]
    fn a_value_listed_twice_is_refused() {
        use HostCapability::*;
        assert_eq!(check_host_list(&[CaptureWindow, ClipboardWrite]), Ok(()));
        assert!(check_host_list(&[GlobalKey, CaptureWindow, GlobalKey]).is_err());
    }
}
