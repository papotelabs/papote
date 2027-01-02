# papote-keyed-provider-plugin

What [Papote](https://github.com/papotelabs/papote) plugins for a provider that takes an API key
share on top of `papote-plugin-sdk`: the `status.read` handler over the core's `provider.status`,
the check of its answer, the component's import as a `Host`, and the stand-in host and contract
checks a plugin's tests use (feature `testing`).

## Use

```toml
[dependencies]
papote-keyed-provider-plugin = "0.1"
papote-plugin-sdk = "0.1"

[dev-dependencies]
papote-keyed-provider-plugin = { version = "0.1", features = ["testing"] }
```

Its version moves with `papote-plugin-sdk`'s minor version (see that crate's README).

Licensed under the Apache License, Version 2.0.
