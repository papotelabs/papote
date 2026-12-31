//! The variables the plugin sets on the programs it runs (cargo and rust-analyzer), while the
//! project is not trusted: the compiler wrappers turned off ([`wrappers_off`]). Nothing else
//! reaches a program as a variable: the toolchain is pinned in rust-analyzer's settings
//! (`trust::Pins::config`), and `rust.build`'s Windows values go through `--config env.…`.
//!
//! The runner refuses a variable the core's rule denies, so Papote's own tests compile this
//! file too (crates/papote-plugin-host/tests/shipped_program_env.rs) and check it against
//! that rule, which this crate cannot depend on. Hence std only, and no `use`.

/// cargo's two compiler wrappers: set empty, each means "no wrapper", over any configuration.
pub const WRAPPERS: [&str; 2] = ["RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"];

/// [`WRAPPERS`] with the empty value, as cargo's and rust-analyzer's runs get them.
pub fn wrappers_off() -> Vec<(String, String)> {
    let off = |name: &str| (name.to_owned(), String::new());
    WRAPPERS.map(off).to_vec()
}
