//! What the tests of a CLI provider's plugin share: a stand-in network ([`Net`]), the plugin served
//! behind the protocol ([`Rig`]), and the scenarios every such plugin passes ([`protocol`]).

use crate::Web;
use crate::refresh::REFRESH_DEFAULT;
use crate::status::SHARE_MS;
use papote_plugin_sdk::{Plugin, Server};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

pub use papote_plugin_support::testing::ask;

/// A status page in the Statuspage shape, with a minor indicator.
pub const MINOR_SUMMARY: &str =
    r#"{ "status": { "indicator": "minor", "description": "Partially Degraded Service" } }"#;

type Page = Result<(u16, Vec<u8>), String>;

struct State {
    url: &'static str,
    page: Page,
    settings: Result<String, String>,
    now: u64,
    fetched: usize,
}

/// A stand-in for the network, the clock and the settings Papote gives: answers every GET of its
/// one address the same way and counts them. A clone shares all, so a test keeps one while the
/// plugin owns the other.
#[derive(Clone)]
pub struct Net(Rc<RefCell<State>>);

impl Net {
    /// A network where `url` answers `page`, at 1,000,000 ms, with no setting changed.
    pub fn new(url: &'static str, page: Page) -> Self {
        Net(Rc::new(RefCell::new(State {
            url,
            page,
            settings: Ok("{}".into()),
            now: 1_000_000,
            fetched: 0,
        })))
    }

    /// The same network, where Papote answers `settings` to a plugin that asks for them.
    pub fn with_settings(self, settings: Result<String, String>) -> Self {
        self.0.borrow_mut().settings = settings;
        self
    }

    /// What the page answers from now on.
    pub fn set_page(&self, page: Page) {
        self.0.borrow_mut().page = page;
    }

    /// The clock moves on by `ms`.
    pub fn advance(&self, ms: u64) {
        self.0.borrow_mut().now += ms;
    }

    /// How many GETs the page answered.
    pub fn fetched(&self) -> usize {
        self.0.borrow().fetched
    }

    fn settings(&self) -> Result<String, String> {
        self.0.borrow().settings.clone()
    }
}

impl Web for Net {
    fn get(&mut self, url: &str, _max: usize) -> Result<(u16, Vec<u8>), String> {
        let mut state = self.0.borrow_mut();
        assert_eq!(url, state.url);
        state.fetched += 1;
        state.page.clone()
    }

    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now
    }
}

/// A plugin's tests, set up over a [`Net`]: what the scenarios need to serve it.
pub trait Rig: Sized {
    /// The plugin.
    type Plugin: Plugin;
    /// The address of its status page.
    const URL: &'static str;
    /// The host of that address, as the plugin names it in an error.
    const HOST: &'static str;

    /// A status page of its provider the plugin reads.
    fn page() -> Vec<u8>;
    /// A set up over `net`, everything else as a plugin starts.
    fn with_net(net: Net) -> Self;
    /// Its network.
    fn net(&self) -> &Net;
    /// A plugin over this set up's network and stand-ins.
    fn plugin(&self) -> Self::Plugin;

    /// A set up where the page answers.
    fn ready() -> Self {
        Self::with_net(Net::new(Self::URL, Ok((200, Self::page()))))
    }

    /// The plugin served as Papote restarts it: no settings known yet, those of the network asked.
    fn server(&self) -> Server<Self::Plugin> {
        let settings = self.net().settings();
        Server::new(self.plugin()).with_settings(move || settings.clone())
    }

    /// The plugin served after `initialize`, whose settings say five minutes.
    fn started(&self) -> Server<Self::Plugin> {
        let mut server = self.server();
        ask(
            &mut server,
            "initialize",
            json!({ "_meta": { "papote/settings": { "statusRefreshMinutes": REFRESH_DEFAULT } } }),
        );
        server
    }
}

/// Every scenario below, for the plugin `R` named `name`.
pub fn protocol<R: Rig>(name: &str) {
    shares_a_recent_status_read_unless_asked_fresh::<R>();
    says_why_the_status_page_could_not_be_read::<R>();
    tells_the_views_when_the_refresh_setting_changes::<R>();
    asks_for_the_settings_after_a_restart::<R>();
    answers_mcp_with_no_tool::<R>(name);
}

/// A status read less than a minute ago is given again, unless asked `fresh`.
pub fn shares_a_recent_status_read_unless_asked_fresh<R: Rig>() {
    let rig = R::ready();
    let mut s = rig.started();
    let first = ask(&mut s, "status.read", json!({}));
    assert_eq!(first["result"]["readAt"], 1_000_000);
    rig.net().advance(SHARE_MS - 1);
    let shared = ask(&mut s, "status.read", json!({}));
    assert_eq!(shared["result"]["readAt"], 1_000_000);
    assert_eq!(shared["result"]["status"], first["result"]["status"]);
    assert_eq!(rig.net().fetched(), 1);
    ask(&mut s, "status.read", json!({ "fresh": true }));
    assert_eq!(rig.net().fetched(), 2);
    rig.net().advance(SHARE_MS);
    ask(&mut s, "status.read", json!({}));
    assert_eq!(rig.net().fetched(), 3);
    assert_eq!(
        ask(&mut s, "status.read", json!({ "fresh": "yes" }))["error"]["code"],
        -32602
    );
    assert_eq!(
        ask(&mut s, "status.read", json!({ "x": 1 }))["error"]["code"],
        -32602
    );
    assert_eq!(rig.net().fetched(), 3, "a refused call reads nothing");
}

/// A page the sandbox refuses is told in the sandbox's words, any other HTTP status by its code.
pub fn says_why_the_status_page_could_not_be_read<R: Rig>() {
    let refused = format!("refused by the Papote sandbox: {}", R::HOST);
    let rig = R::with_net(Net::new(R::URL, Err(refused.clone())));
    let mut s = rig.started();
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["error"]["message"],
        refused
    );
    rig.net().set_page(Ok((503, b"down".to_vec())));
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["error"]["message"],
        format!("{} answered HTTP 503", R::HOST)
    );
}

/// `statusRefreshMinutes` is answered, and a change of it is told to the views as an event.
pub fn tells_the_views_when_the_refresh_setting_changes<R: Rig>() {
    let mut s = R::ready().started();
    assert!(s.outbox().messages().is_empty());
    let note = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": { "statusRefreshMinutes": 2 } } });
    assert_eq!(s.handle(&note.to_string()), None);
    assert_eq!(
        ask(&mut s, "settings.read", json!({}))["result"]["refreshMinutes"],
        2
    );
    let event: Value = serde_json::from_str(&s.outbox().messages()[0]).unwrap();
    assert_eq!(
        event["params"],
        json!({ "name": "settings", "data": { "refreshMinutes": 2 } })
    );
    assert_eq!(
        ask(&mut s, "settings.read", json!({ "x": 1 }))["error"]["code"],
        -32602
    );
}

/// A plugin restarted with no settings asks Papote for them, and that is no change to tell.
pub fn asks_for_the_settings_after_a_restart<R: Rig>() {
    let rig = R::with_net(
        Net::new(R::URL, Ok((200, R::page())))
            .with_settings(Ok(r#"{ "statusRefreshMinutes": 30 }"#.into())),
    );
    let mut s = rig.server();
    assert_eq!(
        ask(&mut s, "settings.read", json!({}))["result"]["refreshMinutes"],
        30
    );
    assert!(
        s.outbox().messages().is_empty(),
        "the first settings are no change"
    );
}

/// MCP's handshake names the plugin, which lends no tool; an unknown method and a message that
/// is not JSON are refused with their JSON-RPC codes.
pub fn answers_mcp_with_no_tool<R: Rig>(name: &str) {
    papote_plugin_support::testing::answers_mcp_with_no_tool(&mut R::ready().server(), name);
}
