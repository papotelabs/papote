//! What a site reads of the engine's user agent, made that of the same browser headed.
//!
//! Headless Chromium says so everywhere a site can read: `HeadlessChrome/131…` in the
//! `User-Agent` header, `navigator.userAgent` and `navigator.appVersion`, and a `HeadlessChrome`
//! brand in the client hints (`Sec-CH-UA`, `navigator.userAgentData`). Many sites refuse it.
//! The launch probe (`Browser.getVersion`) gives the engine's own user agent; [`Disguise`] takes
//! `Headless` out of it and builds the client hints' brands and platform from the real version
//! and the host OS.
//!
//! The override is per target (`Emulation.setUserAgentOverride`, dropped when its session
//! detaches). Each page Papote makes gets it from [`Disguise::apply`] before anything loads in
//! it, on the session the page lives by ([`crate::page`]); a window a page of the person's opens
//! is attached and given it as the browser reports it ([`Disguise::follow`], from
//! [`crate::popups`]). A dedicated worker takes its page's user agent.
//!
//! Why not one auto-attach on the browser connection, which would also reach service workers:
//! tried (`Target.setAutoAttach` on the browser, paused or not, pages excluded or not), it made
//! `window.open` from an agent's page hang its opener's input until the call timed out
//! (`tests/origin.rs`), the page's own guard attaching to the same new window.
//!
//! **Limits:** service and shared workers, and a frame of another site (a target of its own,
//! out of process), keep the engine's default user agent; a window a page of the person's
//! opens gets it a moment after it exists. The TLS fingerprint, the plugin list, the WebGL
//! vendor and the like are not changed.

use crate::client::{CALL_TIMEOUT, CdpClient, CdpError};
use serde_json::{Value, json};
use std::sync::Arc;

/// The `Headless` spellings of a product in a user agent, and what they become.
const HEADLESS: [(&str, &str); 2] = [("HeadlessChrome", "Chrome"), ("HeadlessEdg", "Edg")];

/// `user_agent` as the same browser headed would send it: `Headless` taken out of the product.
/// A string without it is returned as it is.
pub(crate) fn headed(user_agent: &str) -> String {
    HEADLESS
        .iter()
        .fold(user_agent.to_owned(), |ua, (headless, headed)| {
            ua.replace(headless, headed)
        })
}

/// The version after `name/` in a user agent (`Chrome/131.0.0.0` gives `131.0.0.0`).
fn token<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let at = text.find(&format!("{name}/"))? + name.len() + 1;
    let version = text[at..].split(|c: char| c.is_whitespace()).next()?;
    (!version.is_empty()).then_some(version)
}

fn major(version: &str) -> &str {
    version.split('.').next().unwrap_or(version)
}

/// The client hints' brands for the browser `user_agent` (already [`headed`]) and its
/// `product` (`HeadlessChrome/131.0.6778.86`, for its full version): the greased entry,
/// Chromium, and Google Chrome or Microsoft Edge. `None` when the user agent names no Chrome.
/// The brand list and the full version list.
pub(crate) fn brands(user_agent: &str, product: &str) -> Option<(Value, Value)> {
    let chromium = token(user_agent, "Chrome")?;
    let product_version = product.split_once('/').map(|(_, v)| v).unwrap_or_default();
    let (name, version) = match token(user_agent, "Edg") {
        Some(edge) => ("Microsoft Edge", edge),
        None => ("Google Chrome", chromium),
    };
    let full = |own: &str| {
        if product_version.is_empty() {
            own.to_owned()
        } else {
            product_version.to_owned()
        }
    };
    let entries = [
        ("Not_A Brand", "8".to_owned(), "8.0.0.0".to_owned()),
        (
            "Chromium",
            major(chromium).to_owned(),
            if name == "Google Chrome" {
                full(chromium)
            } else {
                chromium.to_owned()
            },
        ),
        (name, major(version).to_owned(), full(version)),
    ];
    let list = |pick: fn(&(&str, String, String)) -> String| {
        Value::Array(
            entries
                .iter()
                .map(|e| json!({ "brand": e.0, "version": pick(e) }))
                .collect(),
        )
    };
    Some((list(|e| e.1.clone()), list(|e| e.2.clone())))
}

/// The OS and CPU the client hints name: the host's.
fn platform() -> (&'static str, &'static str, &'static str) {
    let name = if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    let version = if cfg!(windows) {
        "10.0.0"
    } else if cfg!(target_os = "macos") {
        "14.0.0"
    } else {
        ""
    };
    let architecture = if cfg!(target_arch = "aarch64") {
        "arm"
    } else {
        "x86"
    };
    (name, version, architecture)
}

/// The client hints `Emulation.setUserAgentOverride` takes (`userAgentMetadata`).
pub(crate) fn metadata(user_agent: &str, product: &str) -> Option<Value> {
    let (brands, full) = brands(user_agent, product)?;
    let (platform, version, architecture) = platform();
    Some(json!({
        "brands": brands,
        "fullVersionList": full,
        "platform": platform,
        "platformVersion": version,
        "architecture": architecture,
        "model": "",
        "mobile": false,
        "bitness": "64",
        "wow64": false,
    }))
}

/// The user agent every page and worker target of an engine is given.
#[derive(Debug, Clone)]
pub(crate) struct Disguise {
    params: Value,
}

impl Disguise {
    /// From the engine's own user agent and product, as its probe gave them. `None` when the
    /// engine gave no user agent.
    pub(crate) fn new(user_agent: &str, product: &str) -> Option<Self> {
        if user_agent.is_empty() {
            return None;
        }
        let user_agent = headed(user_agent);
        let mut params = json!({ "userAgent": user_agent });
        if let Some(metadata) = metadata(&user_agent, product) {
            params["userAgentMetadata"] = metadata;
        }
        Some(Self { params })
    }

    /// The override's params.
    #[cfg(test)]
    pub(crate) fn params(&self) -> &Value {
        &self.params
    }

    /// Sets the override on the page of `session`. It lasts as long as the session.
    pub(crate) async fn apply(&self, client: &CdpClient, session: &str) -> Result<(), CdpError> {
        client
            .call(
                Some(session),
                "Emulation.setUserAgentOverride",
                self.params.clone(),
                CALL_TIMEOUT,
            )
            .await
            .map(|_| ())
    }

    /// Attaches the page `target` (a window a page of the person's opened) and sets the override
    /// on it, in the background. The session is kept until the target goes. A target already
    /// gone is let be.
    pub(crate) fn follow(self: &Arc<Self>, client: &CdpClient, target: &str) {
        let (me, client, target) = (self.clone(), client.clone(), target.to_owned());
        tokio::spawn(async move {
            let attached = client
                .call(
                    None,
                    "Target.attachToTarget",
                    json!({ "targetId": target, "flatten": true }),
                    CALL_TIMEOUT,
                )
                .await;
            if let Some(session) = attached
                .ok()
                .as_ref()
                .and_then(|a| a.get("sessionId"))
                .and_then(Value::as_str)
            {
                let _ = me.apply(&client, session).await;
            }
        });
    }
}

#[cfg(test)]
#[path = "disguise_tests.rs"]
mod tests;
