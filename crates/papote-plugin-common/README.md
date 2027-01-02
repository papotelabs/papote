# papote-plugin-common

What [Papote](https://github.com/papotelabs/papote) plugin backends that drive a language server
share: LSP framing, the client's session, paths and places, the agent's tools and the editor slots,
parameterised by a small `Server` trait. Plain Rust over `papote-plugin-sdk` (no threads, no I/O of
its own: the runner's pipes and files come in through the `Host` trait), so it builds for
`wasm32-wasip2`.

## Use

```toml
[dependencies]
papote-plugin-common = "0.1"
papote-plugin-sdk = "0.1"
```

Its version moves with `papote-plugin-sdk`'s minor version (see that crate's README).

Licensed under the Apache License, Version 2.0.
