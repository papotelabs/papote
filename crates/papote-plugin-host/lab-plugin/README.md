# lab-plugin

The one plugin component behind the two fixture plugins of the host's and the server's tests: `roller` (a tool with a card, a status item, a slot it offers) and `facer` (which `roller` requires, and which fills the slot `roller` offers). It implements the `papote:plugin@0.1.0` world in Rust and tells the two apart by `PAPOTE_PLUGIN`. Its build is committed as `../tests/lab-plugins/roller/backend.wasm` and `../tests/lab-plugins/facer/backend.wasm` (the same bytes).

To rebuild it, from this folder:

```
cargo build --release --target wasm32-wasip2
copy target\wasm32-wasip2\release\papote_lab_plugin.wasm ..\tests\lab-plugins\roller\backend.wasm
copy target\wasm32-wasip2\release\papote_lab_plugin.wasm ..\tests\lab-plugins\facer\backend.wasm
```

then write the stamp that `tests/lab_fresh.rs` checks:

```
PAPOTE_WRITE_FIXTURE_STAMP=1 cargo test -p papote-plugin-host --test integration lab_fresh::
```
