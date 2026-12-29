//! The shared handlers behind the protocol, in a plugin that has nothing else.

use crate::refresh::{REFRESH_DEFAULT, REFRESH_MAX, REFRESH_MIN, refresh_minutes};
use crate::statuspage::{self, MAX_BODY};
use crate::testing::{MINOR_SUMMARY, Net, Rig, protocol};
use crate::{GET_TOTAL, RefreshSetting, StatusCache, StatusPage, Web};
use papote_plugin_sdk::{Outbox, Plugin, RpcError};
use serde_json::{Value, json};

const URL: &str = "https://status.example.com/api/v2/summary.json";
const PAGE: StatusPage = StatusPage::new(URL, "status.example.com", MAX_BODY, |body| {
    statuspage::parse(body, "https://status.example.com")
});

struct Toy {
    web: Box<dyn Web>,
    status: StatusCache,
    refresh: RefreshSetting,
}

impl Plugin for Toy {
    const NAME: &'static str = "toy";
    const VERSION: &'static str = "0";
    const SETTINGS: bool = true;

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.refresh.apply(values, out);
    }

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        _out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "status.read" => self.status.read(params, self.web.as_mut(), &PAGE),
            "settings.read" => self.refresh.read(params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}

struct ToyRig(Net);

impl Rig for ToyRig {
    type Plugin = Toy;
    const URL: &'static str = URL;
    const HOST: &'static str = "status.example.com";

    fn page() -> Vec<u8> {
        MINOR_SUMMARY.as_bytes().to_vec()
    }
    fn with_net(net: Net) -> Self {
        ToyRig(net)
    }
    fn net(&self) -> &Net {
        &self.0
    }
    fn plugin(&self) -> Toy {
        Toy {
            web: Box::new(self.0.clone()),
            status: StatusCache::default(),
            refresh: RefreshSetting::default(),
        }
    }
}

#[test]
fn serves_the_shared_protocol() {
    protocol::<ToyRig>("toy");
}

#[test]
fn reads_the_status_the_page_parses_to() {
    let mut s = ToyRig::ready().started();
    let status = crate::testing::ask(&mut s, "status.read", json!({}));
    assert_eq!(status["result"]["status"]["indicator"], "minor");
    assert_eq!(
        status["result"]["status"]["url"],
        "https://status.example.com"
    );
}

#[test]
fn reads_the_refresh_setting_in_range_or_the_default() {
    let key = "statusRefreshMinutes";
    assert_eq!(refresh_minutes(&json!({ key: 12 })), 12);
    assert_eq!(refresh_minutes(&json!({ key: REFRESH_MIN })), REFRESH_MIN);
    assert_eq!(refresh_minutes(&json!({ key: REFRESH_MAX })), REFRESH_MAX);
    assert_eq!(
        refresh_minutes(&json!({ key: REFRESH_MIN - 1 })),
        REFRESH_DEFAULT
    );
    assert_eq!(
        refresh_minutes(&json!({ key: REFRESH_MAX + 1 })),
        REFRESH_DEFAULT
    );
    assert_eq!(refresh_minutes(&json!({ key: "3" })), REFRESH_DEFAULT);
    assert_eq!(refresh_minutes(&json!(null)), REFRESH_DEFAULT);
}

#[test]
fn the_total_budget_of_a_get_fits_in_the_handlers_limit() {
    assert!(GET_TOTAL < std::time::Duration::from_secs(15));
}
