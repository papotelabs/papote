# papote-language-server-plugin

What [Papote](https://github.com/papotelabs/papote) plugins that drive a language server share on
top of `papote-plugin-common`: the component's entry (the runner as a `Host`), a server that stops
when idle or when a setting it was started with changes, starts that fit the host's call limits,
capped answers, and the fakes a plugin's tests use (feature `testing`).

## Use

```toml
[dependencies]
papote-language-server-plugin = "0.1"
papote-plugin-common = "0.1"
papote-plugin-sdk = "0.1"

[dev-dependencies]
papote-language-server-plugin = { version = "0.1", features = ["testing"] }
```

Its version moves with `papote-plugin-sdk`'s minor version (see that crate's README).

Licensed under the Apache License, Version 2.0.
