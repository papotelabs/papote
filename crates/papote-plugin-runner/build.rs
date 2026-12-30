//! Links VCRUNTIME statically and the UCRT (part of Windows) dynamically, as tauri-build does
//! for the app: without it the runner imports `VCRUNTIME140.dll` and does not start on a
//! Windows without the Visual C++ Redistributable (0xC0000135). In every profile, so tests run
//! what ships; `static_vcruntime` does nothing on a target other than MSVC.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

fn main() {
    // Another checkout's run of this script, in a shared target folder, is not this one's.
    println!("cargo:rerun-if-env-changed=PAPOTE_CHECKOUT");
    // Only this file is an input: without a rerun-if line cargo reruns on any change of the crate.
    println!("cargo:rerun-if-changed=build.rs");
    static_vcruntime::metabuild();
}
