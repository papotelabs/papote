//! Embeds the Papote catalogue the build trusts (wiki: Updates and distribution › The Papote
//! catalogue source):
//!
//! - `PAPOTE_RELEASE_URL`, the release repository's address, which holds the plugins too;
//!   read by `src/catalogue.rs` with `option_env!`, as the app reads it for its own updates;
//! - `PAPOTE_CATALOGUE_ROOT`, the path of that repository's `1.root.json`, copied here to
//!   `$OUT_DIR/catalogue-root.json` and embedded with `include_bytes!`. Without it the file is
//!   empty, and the catalogue is "not configured".
//!
//! A change of either, or of the root file, rebuilds the server.
//!
//! It also links VCRUNTIME statically and the UCRT dynamically (`static_vcruntime`, as
//! tauri-build does for the app), in every profile so tests run what ships: a Windows without
//! the Visual C++ Redistributable then still starts the server. Nothing on other targets.

use std::path::PathBuf;

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Another checkout's run of this script, in a shared target folder, is not this one's.
    println!("cargo:rerun-if-env-changed=PAPOTE_CHECKOUT");
    println!("cargo:rerun-if-env-changed=PAPOTE_RELEASE_URL");
    println!("cargo:rerun-if-env-changed=PAPOTE_CATALOGUE_ROOT");
    static_vcruntime::metabuild();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("cargo sets OUT_DIR")?);
    let root = match std::env::var_os("PAPOTE_CATALOGUE_ROOT").filter(|p| !p.is_empty()) {
        Some(path) => {
            let path = PathBuf::from(path);
            println!("cargo:rerun-if-changed={}", path.display());
            std::fs::read(&path)
                .map_err(|e| format!("PAPOTE_CATALOGUE_ROOT names {}: {e}", path.display()))?
        }
        None => Vec::new(),
    };
    std::fs::write(out.join("catalogue-root.json"), root)?;
    Ok(())
}
