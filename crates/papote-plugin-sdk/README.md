# papote-plugin-sdk

The plumbing every [Papote](https://github.com/papotelabs/papote) plugin backend shares: JSON-RPC and
MCP dispatch, errors, tool results, notifications, checked arguments, and the entry of the
WebAssembly component a backend is built as (`export_plugin!`).

The crate carries `wit/plugin.wit`, the `papote:plugin` world the Papote plugin runner implements, and
runs `wit-bindgen` on it itself: a plugin does not depend on `wit-bindgen`.

## Use

```toml
[dependencies]
papote-plugin-sdk = "0.1"
# optional: `version` (a content's short SHA-256), `http` (requests over wasi:http)
```

Build the backend as a component: `cargo build --release --target wasm32-wasip2`, with
`crate-type = ["cdylib"]`. Never print to stdout from a backend: `eprintln!` is its log.

## Versions

The crate follows the `papote:plugin` API of `wit/plugin.wit`. Before 1.0, a change of the WIT that
an existing plugin cannot build against, or a runner could refuse, is a new minor version (`0.2.0`);
a compatible addition or a fix is a patch. Each release is only built against a runner that serves
its world.

Licensed under the Apache License, Version 2.0.
