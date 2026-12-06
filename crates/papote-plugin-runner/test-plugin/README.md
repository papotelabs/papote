# test-plugin

A tiny plugin component for `papote-plugin-runner`'s integration tests (`../tests/runner.rs`,
`../tests/checks.rs`). It implements the `papote:plugin@0.1.0` world of `../wit/plugin.wit` in
Rust, with a few MCP tools (`count`, `spin`, `read`, `write`, `notify`, `env`, `alloc`, `big`, `big_notify`, `trap`, `exit`, and the broker's `fetch`, `run`, `stream`, `start`, `kill`, `secret`, `slot`, `slot_list`, `claude`, `browser`, `browser_shot`, `terminal`, `runs`, and the handlers `browser`, `terminal` and `runs`) and
methods `bad/*` that answer off the protocol. Its own workspace, not part of Papote's.

The build is committed as `../tests/fixtures/test-plugin.wasm`, so the tests need no wasm
toolchain. To rebuild it after changing `src/lib.rs` or the WIT (from the repository root):

```
rustup target add wasm32-wasip2
cargo build --manifest-path crates/papote-plugin-runner/test-plugin/Cargo.toml --target wasm32-wasip2 --release --target-dir ../papote-target/test-plugin
cp ../papote-target/test-plugin/wasm32-wasip2/release/papote_test_plugin.wasm crates/papote-plugin-runner/tests/fixtures/test-plugin.wasm
PAPOTE_WRITE_FIXTURE_STAMP=1 cargo test -p papote-plugin-runner --test integration fixture_fresh::
```

The last line records, in `../tests/fixtures/test-plugin.sha256`, the SHA-256 of `src/lib.rs`,
`Cargo.toml`, `Cargo.lock`, `../wit/plugin.wit` and the fixture. `../tests/fixture_fresh.rs`
fails with "rebuild the fixture" when any of them changed without the stamp being written
again, so a source changed without a rebuild, or a fixture replaced alone, is caught.
