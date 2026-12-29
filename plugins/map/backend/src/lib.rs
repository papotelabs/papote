//! The Map plugin's backend, a WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`: the SDK speaks the
//! protocol and exports the component, [`plugin::Map`] holds the handlers and tools.
//!
//! It runs in the sandbox and reaches only what its grant holds, by the names inside the
//! component: `/workspace/.papote/map` (the places, `files.write`), `/cache` (the tiles, its own)
//! and `https://tile.openstreetmap.org` (`network`). The logic is in plain modules, tested
//! natively (`cargo test`); only the entry below is compiled for the component. Never print to
//! stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod geo;
pub mod places;
pub mod plugin;
pub mod render;
pub mod tiles;

/// The places' folder inside the component.
pub const PLACES_DIR: &str = "/workspace/.papote/map";
/// The plugin's own cache folder inside the component.
pub const CACHE_DIR: &str = "/cache";
/// Who asks for the tiles, as OpenStreetMap's tile usage policy wants every client to say.
pub const USER_AGENT: &str = concat!(
    "Papote-Map/",
    env!("CARGO_PKG_VERSION"),
    " (+https://papote.dev)"
);

/// Fetches a tile over `wasi:http`: 4 s to connect and between bytes, 5 s in all, 512 KiB at most.
#[cfg(target_arch = "wasm32")]
fn fetch(url: &str) -> Result<Vec<u8>, String> {
    use papote_plugin_sdk::http::Get;
    use std::time::Duration;
    let response = Get::new(url)
        .header("user-agent", USER_AGENT)
        .timeout(Duration::from_secs(4))
        .total_timeout(Duration::from_secs(5))
        .max_bytes(512 * 1024)
        .send()?;
    if response.status == 200 {
        Ok(response.body)
    } else {
        Err(format!("the server answered {}", response.status))
    }
}

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Map => plugin::Map::new(
    places::Store::new(PLACES_DIR),
    tiles::Tiles::new(CACHE_DIR, Box::new(fetch)),
    Box::new(|| papote_plugin_sdk::ids::new_id("p")),
));
