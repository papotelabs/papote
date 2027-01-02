# papote-cli-provider-plugin

What [Papote](https://github.com/papotelabs/papote) plugins for a provider whose command-line tool
Papote shows share on top of `papote-plugin-sdk`: the read of the provider's status page (a
Statuspage `summary.json` parser, the answer shared between views), the `statusRefreshMinutes`
setting, the `<program> --version` detection, the component's network import as a `Web`, and the
stand-in network and scenarios a plugin's tests use (feature `testing`).

## Use

```toml
[dependencies]
papote-cli-provider-plugin = "0.1"
papote-plugin-sdk = { version = "0.1", features = ["http"] }

[dev-dependencies]
papote-cli-provider-plugin = { version = "0.1", features = ["testing"] }
```

Its version moves with `papote-plugin-sdk`'s minor version (see that crate's README).

Licensed under the Apache License, Version 2.0.
