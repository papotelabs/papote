//! Every plugin of the repository (`plugins/*/plugin.json`) reads as a manifest, and none of
//! its words for the agents is cut. Here rather than beside the parser: papote-core does no IO,
//! and reading the folder is IO.

use papote_core::plugin::manifest::{Manifest, parse};
use papote_core::plugin::manifest_instructions::{INSTRUCTION_MAX, INSTRUCTIONS_TOTAL_MAX};
use papote_core::plugin::plugin_text::NOTE_MAX;

/// Each manifest of the repository's `plugins/`, with its file's path.
fn repository_manifests() -> Vec<(String, Manifest)> {
    let plugins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&plugins).unwrap() {
        let file = entry.unwrap().path().join("plugin.json");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        match parse(&text) {
            Ok(manifest) => out.push((file.display().to_string(), manifest)),
            Err(e) => panic!("{}: {e}", file.display()),
        }
    }
    assert!(
        out.len() > 5,
        "only {} manifests found in {}",
        out.len(),
        plugins.display()
    );
    out
}

#[test]
fn every_plugin_of_the_repository_reads() {
    repository_manifests();
}

/// A note over its cap is cut in the agent's instructions, its end lost; an instruction over
/// its cap refuses the manifest. No shipped plugin may come near either: what the agent reads
/// is what the author wrote, whole.
#[test]
fn no_shipped_note_or_instruction_exceeds_its_cap() {
    let chars = |text: &str| {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .count()
    };
    for (file, manifest) in repository_manifests() {
        if let Some(note) = &manifest.note {
            let n = chars(note);
            assert!(
                n <= NOTE_MAX,
                "{file}: its note is {n} characters, at most {NOTE_MAX}"
            );
        }
        let mut total = 0;
        for instruction in &manifest.instructions {
            let n = chars(&instruction.text);
            assert!(
                n <= INSTRUCTION_MAX,
                "{file}: an instruction of {n} characters"
            );
            total += n;
        }
        assert!(
            total <= INSTRUCTIONS_TOTAL_MAX,
            "{file}: {total} characters of instructions"
        );
    }
}
