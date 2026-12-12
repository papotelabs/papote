//! Every plugin of the repository (`plugins/*/plugin.json`) reads as a manifest. Here rather
//! than beside the parser: papote-core does no IO, and reading the folder is IO.

use papote_core::plugin::manifest::parse;

#[test]
fn every_plugin_of_the_repository_reads() {
    let plugins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut read = 0;
    for entry in std::fs::read_dir(&plugins).unwrap() {
        let file = entry.unwrap().path().join("plugin.json");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        if let Err(e) = parse(&text) {
            panic!("{}: {e}", file.display());
        }
        read += 1;
    }
    assert!(
        read > 5,
        "only {read} manifests found in {}",
        plugins.display()
    );
}
