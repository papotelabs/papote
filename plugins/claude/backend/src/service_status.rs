//! The status of Claude's services, as Anthropic's status page publishes it (a Statuspage
//! `summary.json`), read and parsed by `papote-cli-provider-plugin`; this module names the page.

use papote_cli_provider_plugin::{StatusPage, statuspage};
use serde_json::Value;

/// Where the status page publishes its summary.
pub const SUMMARY_URL: &str = "https://status.claude.com/api/v2/summary.json";
/// The page a person opens, when the summary does not say its own.
pub const PAGE_URL: &str = "https://status.claude.com";
/// The status page's summary, as the views read it.
pub const PAGE: StatusPage = StatusPage::new(
    SUMMARY_URL,
    "status.claude.com",
    statuspage::MAX_BODY,
    parse,
);

fn parse(body: &[u8]) -> Result<Value, String> {
    statuspage::parse(body, PAGE_URL)
}
