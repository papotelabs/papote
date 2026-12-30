//! Links the Visual C++ runtime (VCRUNTIME140.dll) into the program: a fresh Windows does not have
//! it, and Papote installs the plugin away from any copy of it. The Universal CRT, part of Windows,
//! stays dynamic. Does nothing for another toolchain than MSVC.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

fn main() {
    // Another checkout's run of this script, in a shared target folder, is not this one's.
    println!("cargo:rerun-if-env-changed=PAPOTE_CHECKOUT");
    static_vcruntime::metabuild();
}
