# Dice faces

An example plugin that fills **another plugin's slot**. The demo plugin (`plugins/demo`) offers the slot `demo.face` (`kind: "one"`, `accepts: "data"`); dice-faces contributes to it, and the demo draws the face of each d6 it rolls (⚀ to ⚅) in its tab, its card and its Dashboard panel. Read it with the demo's README, which is the tutorial.

## What it shows

- **A contribution to a plugin's slot**, in `plugin.json`: `"contribute": { "demo.face": [{ "handler": "face" }] }`. No `offer`, no view, no tool.
- **A handler called through the core**: the demo calls `slot.call` on its own slot; the core calls dice-faces' handler `face` with `{ workspace, slot, args }`, where `args` is `{ values: [integer], sides: integer }`. The plugins never reach each other directly.
- **Untrusted input**: `args` comes from another plugin. Each value is checked (a whole number, else the call is refused), and a value with no face (`0`, `7`, `i64::MIN`) answers `null` rather than overflowing.
- **No permission**: it reads and writes nothing, so its grant is empty.

## Files

- `plugin.json`: the manifest.
- `backend/`: the Rust crate (`papote-plugin-sdk`'s `Plugin` trait, exported with `export_plugin!`), built into `dist/backend/dice-faces.wasm`.
- `scripts/build-backend.mjs`: the build, through `@papote/plugin-common`.

## Build and test

```sh
rustup target add wasm32-wasip2
pnpm build                                   # dist/backend/dice-faces.wasm
pnpm test                                    # cargo fmt --check, cargo test
cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings
```

The crate needs Rust 1.89 (`rust-version`), as the SDK does. In Papote, add the demo and dice-faces to the workspace (Settings › Marketplace), then roll in the demo's tab.
