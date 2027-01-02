//! `tests/fixtures/test-plugin.wasm` is built from `test-plugin/` and the WIT, and committed so
//! the tests need no wasm toolchain. This test fails when those sources, or the fixture, changed
//! without the other: `tests/fixtures/test-plugin.sha256` records the SHA-256 of each source
//! (line endings normalised, so a CRLF checkout matches) and of the fixture as built from them.
//!
//! After rebuilding the fixture (`test-plugin/README.md`), write the stamp again with
//! `PAPOTE_WRITE_FIXTURE_STAMP=1 cargo test -p papote-plugin-runner --test integration
//! fixture_fresh::`.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The sources the fixture is built from, relative to the crate.
const SOURCES: [&str; 4] = [
    "test-plugin/src/lib.rs",
    "test-plugin/Cargo.toml",
    "test-plugin/Cargo.lock",
    "../papote-plugin-sdk/wit/plugin.wit",
];

const FIXTURE: &str = "tests/fixtures/test-plugin.wasm";
const STAMP: &str = "tests/fixtures/test-plugin.sha256";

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

/// The stamp as it should read now: `<sha256>  <path>` per source, then the fixture's.
fn stamp_now() -> String {
    let dir = crate_dir();
    let mut out = String::new();
    for source in SOURCES {
        out.push_str(&format!("{}  {source}\n", text_hash(&dir.join(source))));
    }
    let fixture = std::fs::read(dir.join(FIXTURE)).unwrap();
    out.push_str(&format!("{}  {FIXTURE}\n", hex(&fixture)));
    out
}

#[test]
fn the_fixture_is_built_from_the_sources_as_they_are() {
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
        "rebuild the fixture: test-plugin.wasm and its sources (test-plugin/, the WIT) changed \
         apart. Rebuild it as test-plugin/README.md says, then write the stamp with \
         PAPOTE_WRITE_FIXTURE_STAMP=1 cargo test -p papote-plugin-runner --test integration fixture_fresh::\n\
         recorded:\n{recorded}\nnow:\n{now}"
    );
}
