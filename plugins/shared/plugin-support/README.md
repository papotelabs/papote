# papote-plugin-support

What [Papote](https://github.com/papotelabs/papote) plugin backends share beyond `papote-plugin-sdk`:
the hardening that keeps a repository from making git run a program, the comparison of host paths,
a line diff, the redaction of credentials in URLs, a JSON file store with an atomic write
(feature `stored-file`), the untrusted-content fence, percent-decoding and the core's request
trait. The feature `testing` adds the request helper of the protocol for a plugin's tests.

## Use

```toml
[dependencies]
papote-plugin-support = "0.1"
papote-plugin-sdk = "0.1"

[dev-dependencies]
papote-plugin-support = { version = "0.1", features = ["testing"] }
```

Its version moves with `papote-plugin-sdk`'s minor version (see that crate's README).

Licensed under the Apache License, Version 2.0.
