# Backend › Local API security

`papote-server` is a separate executable. Loopback is no protection, since any program on the machine can reach it, so the socket is guarded. Part of [[Backend design]].

## The checks

[auth.rs](file:crates/papote-server/src/auth.rs) runs before the WebSocket opens:

- **Token.** Read from the server's stdin; the server accepts 32 to 128 lowercase hex characters. It is never in a URL.
- **Subprotocols.** The client offers `papote.v1` and `token.<hex>`; the server answers `papote.v1` only, so the token is not echoed. A missing or wrong token is **401**.
- **`Host`** must be `127.0.0.1:<port>`, and **`Origin`** one of the desktop window's own origins (`auth.rs`); else **403**.
- **`--allow-origin <origin>`** replaces those origins (the Vite dev server needs it). Debug builds only: a release server refuses to start with it ([config.rs](file:crates/papote-server/src/config.rs)).
- Plugins never get the token: their only route to the core is the channel the core opened for them.

For a server reached over the network (TLS, sessions, rate limiting), see [[Remote backend]].

## Starting

The server **binds its port first** (port 0 by default: the OS chooses), so a port in use fails at once. It prints JSON lines, each with an `event` tag: `boot`, `step`, `progress`, `log`, `waiting`, then `failed` or the last line `{"event":"ready","port":N,"api":1}`. The strict reader is [boot.rs](file:crates/papote-core/src/boot.rs) (a line up to 4096 bytes, at most 4096 lines, a text up to 400 characters; anything else is `bad-output`); the writer is [boot_out.rs](file:crates/papote-server/src/boot_out.rs). Logs stay on stderr.

## Stopping

With `--exit-on-stdin-close`, that close, SIGTERM, SIGINT, Ctrl-C, Ctrl-Break and console close all take one graceful stop within 8 s ([shutdown.rs](file:crates/papote-server/src/shutdown.rs)): no new connection or action, running turns interrupted so they resume as after a crash, plugin processes stopped.
