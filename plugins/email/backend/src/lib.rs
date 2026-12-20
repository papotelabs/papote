//! The Email plugin's backend: reads the person's mail from Gmail (REST API), Microsoft 365 and
//! Outlook (Graph) and IMAP servers (over implicit TLS), and lends four read-only tools to agents.
//! A WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`.
//!
//! **Read only.** It asks Google for `gmail.readonly` and Microsoft for `Mail.Read` alone, sends
//! only GETs to their APIs, opens IMAP folders with `EXAMINE` and fetches with `BODY.PEEK`. It
//! holds no account token (the runner adds it to each request) and reads an IMAP password only
//! to sign in.
//!
//! The logic is in plain modules, tested natively (`cargo test`) through [`host::Host`]; only the
//! entry below is compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod decode;
pub mod fence;
pub mod gmail;
pub mod graph;
pub mod host;
pub mod imap;
pub mod imap_parse;
pub mod mime;
pub mod model;
pub mod plugin;
pub mod preset;
pub mod settings;
pub mod text;
pub mod tls;
pub mod tools;

#[cfg(target_arch = "wasm32")]
mod component {
    use std::sync::Arc;
    use std::time::Duration;

    use papote_plugin_sdk::accounts::{self, Account};
    use papote_plugin_sdk::component::secrets;
    use papote_plugin_sdk::http::Get;

    use crate::host::{Host, Stream};
    use crate::plugin::Email;

    /// The most bytes of one API answer taken.
    const ANSWER_MAX: usize = 8 * 1024 * 1024;

    #[derive(Default)]
    struct Imports {
        tls: Option<Arc<rustls::ClientConfig>>,
    }

    impl Imports {
        fn tls(&mut self) -> Result<Arc<rustls::ClientConfig>, String> {
            if let Some(c) = &self.tls {
                return Ok(c.clone());
            }
            let config = crate::tls::client_config()?;
            self.tls = Some(config.clone());
            Ok(config)
        }
    }

    impl Host for Imports {
        fn accounts(&mut self) -> Result<Vec<Account>, String> {
            accounts::list()
        }

        fn ensure(
            &mut self,
            provider: &str,
            scopes: &[&str],
            key: Option<&str>,
        ) -> Result<String, String> {
            accounts::ensure(provider, scopes, key)
        }

        fn get(
            &mut self,
            url: &str,
            account: &str,
            headers: &[(&str, &str)],
        ) -> Result<(u16, Vec<u8>), String> {
            let mut get = Get::new(url)
                .account(account)
                .header("accept", "application/json")
                .timeout(Duration::from_secs(20))
                .total_timeout(Duration::from_secs(60))
                .max_bytes(ANSWER_MAX);
            for (name, value) in headers {
                get = get.header(name, value);
            }
            let response = get.send()?;
            Ok((response.status, response.body))
        }

        fn secret(&mut self, id: &str) -> Result<String, String> {
            secrets::read(id)
        }

        fn connect(&mut self, host: &str, port: u16) -> Result<Box<dyn Stream>, String> {
            let stream = crate::tls::connect(self.tls()?, host, port)?;
            Ok(Box::new(stream))
        }
    }

    papote_plugin_sdk::export_plugin!(Email => Email::new(Box::new(Imports::default())));
}
