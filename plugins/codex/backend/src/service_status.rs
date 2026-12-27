//! The status of OpenAI's services, as OpenAI's status page publishes it (a Statuspage-style
//! `summary.json`; the key of the incidents is left out when there is none), read and parsed by
//! `papote-cli-provider-plugin`; this module names the page.

use papote_cli_provider_plugin::{StatusPage, statuspage};
use serde_json::Value;

/// Where the status page publishes its summary.
pub const SUMMARY_URL: &str = "https://status.openai.com/api/v2/summary.json";
/// The page a person opens, when the summary does not say its own.
pub const PAGE_URL: &str = "https://status.openai.com";
/// The status page's summary, as the views read it.
pub const PAGE: StatusPage = StatusPage::new(
    SUMMARY_URL,
    "status.openai.com",
    statuspage::MAX_BODY,
    parse,
);

fn parse(body: &[u8]) -> Result<Value, String> {
    statuspage::parse(body, PAGE_URL)
}
