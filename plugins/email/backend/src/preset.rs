//! Gmail over IMAP, a provider of the settings (`imap<n>Provider: "gmail"`): Google's server,
//! the one `tcp://` item the manifest declares for it, and its refused sign-in in plain words.
//! Gmail takes an **app password** over IMAP, never the account's own password, and only once
//! 2-Step Verification is on.

use crate::settings::Server;

/// Gmail's IMAP server.
pub const GMAIL_HOST: &str = "imap.gmail.com";
/// Its port, implicit TLS.
pub const GMAIL_PORT: u16 = 993;
/// Where a Google account makes an app password.
pub const APP_PASSWORDS: &str = "https://myaccount.google.com/apppasswords";

/// The grant item the plugin needs to reach `host:port`, as `papote.request_permission` takes it.
pub fn tcp_item(host: &str, port: u16) -> String {
    format!("network:tcp://{host}:{port}")
}

/// Whether `server` is Gmail's (the preset, or a custom slot naming Gmail's host).
pub fn is_gmail(server: &Server) -> bool {
    server.host == GMAIL_HOST
}

/// A refused sign-in in words. For Gmail, when it refused the password (`AUTHENTICATIONFAILED`,
/// or its message about application-specific passwords): how to make and set an app password.
/// Else the generic words. `error` holds the server's words, never the password.
pub fn sign_in_words(server: &Server, error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    let refused =
        lower.contains("authenticationfailed") || lower.contains("application-specific password");
    if !is_gmail(server) || !refused {
        return format!(
            "signing in as {} failed ({error}): check the user name and the password",
            server.user
        );
    }
    format!(
        "Gmail refused the sign-in of {}: Gmail needs an app password, not the account's own \
         password. The person turns on 2-Step Verification on the Google account, creates an app \
         password at {APP_PASSWORDS}, and sets it as the password of IMAP server {} in the Email \
         plugin's settings, with Gmail as its provider. Gmail said: {error}",
        server.user, server.slot
    )
}

#[cfg(test)]
#[path = "preset_tests.rs"]
mod tests;
