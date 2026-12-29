//! The two `backend.wasm` of the fixture plugins (`tests/lab-plugins/roller`, `facer`) are built
//! from `lab-plugin/` and the WIT, and committed so the tests need no wasm toolchain. This test
//! fails when those sources, or a fixture, changed without the other: `tests/lab-plugins.sha256`
//! records the SHA-256 of each source (line endings normalised, so a CRLF checkout matches) and of
//! each fixture as built from them.
//!
//! After rebuilding the fixtures (`lab-plugin/README.md`), write the stamp again with
//! `PAPOTE_WRITE_FIXTURE_STAMP=1 cargo test -p papote-plugin-host --test integration
//! lab_fresh::`.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The sources the fixtures are built from, relative to the crate.
const SOURCES: [&str; 4] = [
    "lab-plugin/src/lib.rs",
    "lab-plugin/Cargo.toml",
    "lab-plugin/Cargo.lock",
    "../papote-plugin-runner/wit/plugin.wit",
];

/// The built components, relative to the crate: one build, copied beside each manifest.
const FIXTURES: [&str; 2] = [
    "tests/lab-plugins/roller/backend.wasm",
    "tests/lab-plugins/facer/backend.wasm",
];

const STAMP: &str = "tests/lab-plugins.sha256";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A text source's hash, with `\r\n` read as `\n`.
fn text_hash(path: &Path) -> String {
    let text = std::fs::read(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let unix: Vec<u8> = text.into_iter().filter(|b| *b != b'\r').collect();
    hex(&unix)
}

/// The stamp as it should read now: `<sha256>  <path>` per source, then per fixture.
fn stamp_now() -> String {
    let dir = crate_dir();
    let mut out = String::new();
    for source in SOURCES {
        out.push_str(&format!("{}  {source}\n", text_hash(&dir.join(source))));
    }
    for fixture in FIXTURES {
        let bytes = std::fs::read(dir.join(fixture)).unwrap();
        out.push_str(&format!("{}  {fixture}\n", hex(&bytes)));
    }
    out
}

#[test]
fn the_fixtures_are_built_from_the_sources_as_they_are() {
    let now = stamp_now();
    let path = crate_dir().join(STAMP);
    if std::env::var_os("PAPOTE_WRITE_FIXTURE_STAMP").is_some() {
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace('\r', "");
    assert!(
        recorded == now,
        "rebuild the fixtures: backend.wasm and its sources (lab-plugin/, the WIT) changed apart. \
         Rebuild them as lab-plugin/README.md says, then write the stamp with \
         PAPOTE_WRITE_FIXTURE_STAMP=1 cargo test -p papote-plugin-host --test integration lab_fresh::\n\
         recorded:\n{recorded}\nnow:\n{now}"
    );
}

#[test]
fn both_plugins_carry_the_same_build() {
    let dir = crate_dir();
    let [a, b] = FIXTURES.map(|f| std::fs::read(dir.join(f)).unwrap());
    assert!(a == b, "roller and facer share one component");
}
