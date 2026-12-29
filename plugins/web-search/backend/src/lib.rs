//! The Web search plugin's backend: one agent tool, `search`, that asks the Brave Search API
//! (`https://api.search.brave.com/res/v1/web/search`) over `wasi:http` and answers a compact,
//! marked-untrusted list of results. A WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`.
//!
//! The key is sent as the reference `secret:web-search/braveApiKey`, which the runner resolves in
//! the request's header: the component never holds it, and no message here can carry it. No file,
//! no program, no view.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod plugin;
pub mod request;
pub mod results;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_errors;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::plugin::{GET_TOTAL, Host, Reply, WebSearch};
    use papote_plugin_sdk::http::Get;

    struct Network;

    impl Host for Network {
        fn get(
            &mut self,
            url: &str,
            headers: &[(&str, &str)],
            max: usize,
        ) -> Result<Reply, String> {
            let mut get = Get::new(url).max_bytes(max).total_timeout(GET_TOTAL);
            for (name, value) in headers {
                get = get.header(name, value);
            }
            get.send().map(|r| Reply {
                status: r.status,
                headers: r
                    .headers
                    .into_iter()
                    .map(|(n, v)| (n, String::from_utf8_lossy(&v).into_owned()))
                    .collect(),
                body: r.body,
            })
        }
    }

    papote_plugin_sdk::export_plugin!(WebSearch => WebSearch::new(Box::new(Network)));
}
