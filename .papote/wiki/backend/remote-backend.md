# Remote backend

A remote backend is `papote-server` running on another machine or in a container, reached over the network by the desktop app or by a browser. It is for one person: one backend, one access key, no teams or accounts. Use it to keep agents running on a box that stays on, or to open Papote from a machine (or a phone's browser) that has no install.

**Experimental, off by default.** The feature is behind the `remoteBackend` flag ([experimental.rs](file:crates/papote-core/src/experimental.rs)). Turn it on:

- **Desktop app:** Settings › Experimental › Remote backend. The Remote backend section of the settings is shown only while the flag is on.
- **Server:** `"remoteBackend": true` in `experimental.json` in the server's data folder, or `--experimental remote-backend` on the command line (the flag for that start only, whatever the file says).
- **Docker image:** it opts in by itself: its entrypoint passes `--experimental remote-backend`.

The flag is read when the server or the app starts: turning it off does not stop a server already running in remote mode. With the flag off, the server refuses to start in remote mode, and the app ignores any saved or environment remote setting and starts its local sidecar.

**Checked against the code on 2026-12-22.**

## What runs where

The server's machine runs everything that acts: agents, terminals, the Browser plugin's connection, files, plugin backends and the database. The person's screen keeps only what is on it: screenshots and the clipboard (see the comment of [remoteServer.ts](file:shell/src/state/remoteServer.ts)).

What would mix the two machines is swapped or hidden when the shell knows the server is remote (`serverIsRemote()`: a `wss://` host, or a browser tab on a remote origin):

| Feature | Remote |
|---|---|
| Native folder or zip picker for installing a plugin | The server-side file dialog browses the server's disk ([InstallPicker.tsx](file:shell/src/ui/settings/InstallPicker.tsx)) |
| Reveal in the file manager (`papote:reveal` from a plugin view) | Refused: "the backend runs on another machine" ([hostCalls.ts](file:shell/src/plugins/hostCalls.ts)) |
| `http://` links in a log (a loopback address a process printed) | Refused, since it would open this computer's own port ([open.ts](file:shell/src/log/open.ts)) |
| Plugin render frames (diagram fences, frame views) | Not drawn in a browser tab: the server's policy is `frame-src 'none'` ([frames.ts](file:shell/src/state/frames.ts)). The desktop app, remote or not, still draws them |

## Setting up the server

Flags of `papote-server` ([config.rs](file:crates/papote-server/src/config.rs), [network.rs](file:crates/papote-server/src/network.rs)). A release build accepts all of them; `--allow-origin` stays debug-only.

| Flag | Meaning |
|---|---|
| `--listen <ip>:<port>` | Address to bind, such as `0.0.0.0:7420` or `[::]:7420`. Default `127.0.0.1:<--port>`. A non-loopback address is "remote mode". Not with `--port` |
| `--tls-cert <pem>` `--tls-key <pem>` | Serve TLS (rustls, HTTP/1.1 only, no client certificates). Both or neither |
| `--behind-tls-proxy` | A proxy in front terminates TLS: the server speaks plain HTTP and sends HSTS. Refused with `--tls-cert` |
| `--public-origin <https://host[:port]>` | The address people open. Its `host[:port]` is the only `Host` accepted; it joins the accepted `Origin`s beside the desktop app's. No path, query or user. Required beyond loopback; `http://` only with a loopback listen. Giving it also turns on the session endpoint |
| `--trusted-proxy <ip>` (repeatable) | Peers whose `X-Forwarded-For` is read for rate limiting and seats |
| `--shell-dir <dir>` | The built shell (`shell/dist`, it must hold `index.html`) served over HTTP(S) on the same port. Without it, plain HTTP gets 404 |
| `--experimental remote-backend` | Opts in to the experimental remote backend for this start, whatever `experimental.json` says. The only name accepted; another word is refused. Needed for any remote mode unless `remoteBackend` is on in `experimental.json` |

The access key is not a flag: it is the first line of standard input, 32 to 128 lowercase hex characters (`openssl rand -hex 32`). It is never logged.

Three ways to run it:

1. **Built-in TLS.** `--listen 0.0.0.0:7420 --tls-cert c.pem --tls-key k.pem --public-origin https://papote.example.org:7420 --shell-dir shell/dist`.
2. **Behind a TLS proxy** such as Caddy: `--listen <internal ip>:7420 --behind-tls-proxy --public-origin https://papote.example.org --trusted-proxy <proxy ip> --shell-dir shell/dist`.
3. **Loopback, for tests.** `--listen 127.0.0.1:7431 --public-origin http://127.0.0.1:7431 --shell-dir shell/dist`: plain HTTP, allowed only on loopback.

The server refuses to start (and says what to do) when:

- it would run in remote mode (a non-loopback listen address, a public origin, TLS, a proxy or a shell folder) and neither `--experimental remote-backend` is given nor `remoteBackend` is on in `<data-dir>/experimental.json`: "the remote backend is experimental: turn it on in Settings › Experimental, or pass --experimental remote-backend" ([experimental.rs](file:crates/papote-server/src/experimental.rs); checked in `main.rs` before anything is bound);
- both `--listen` and `--port` are given, or `--listen` is not `<ip>:<port>`;
- only one of `--tls-cert` and `--tls-key` is given, or TLS and `--behind-tls-proxy` are both given;
- the listen address is not loopback and there is neither TLS nor `--behind-tls-proxy`, or no `--public-origin`, or the public origin is `http://`;
- `--trusted-proxy` is not an IP, `--shell-dir` is not a folder or has no `index.html`;
- the certificate or key cannot be read, is not PEM, or they do not fit together (`tls.rs`; the message never holds key content);
- the first line of stdin is not a 32–128 hex key.

### Docker

The [Dockerfile](file:Dockerfile) builds the server, the plugin runner, `rtk` and the shell (copied to `/opt/papote/shell`) into one image, run as uid 10001 under `tini`; data is the `/data` volume. Its entrypoint reads:

| Variable | Meaning |
|---|---|
| `PAPOTE_PUBLIC_ORIGIN` | Required: becomes `--public-origin` |
| `PAPOTE_TOKEN_FILE` | The key's file; default `/run/secrets/papote_token`, piped to stdin |
| `PAPOTE_TLS_CERT`, `PAPOTE_TLS_KEY` | TLS files; default `/run/secrets/papote_tls_cert` and `papote_tls_key` when both exist |
| `PAPOTE_BEHIND_TLS_PROXY=1` | Plain HTTP behind a proxy (instead of TLS) |
| `PAPOTE_TRUSTED_PROXIES` | Comma-separated IPs, each a `--trusted-proxy` |
| `PAPOTE_PORT` (7420), `PAPOTE_DATA_DIR` (`/data`) | Port and data folder |

It always passes `--experimental remote-backend --listen 0.0.0.0:$PAPOTE_PORT --shell-dir /opt/papote/shell`. Without TLS and without `PAPOTE_BEHIND_TLS_PROXY=1`, or without the public origin, it exits with code 64 and says why. Secrets are bind-mounted files that keep their host owner: give them to uid 10001 and mode 400, or the entrypoint exits saying the file is not readable. The healthcheck is only a TCP connect.

Two compose examples (hardening: `cap_drop: ALL`, `no-new-privileges`, read-only root, `/tmp` tmpfs, pid and memory limits): `compose.yaml` (built-in TLS) and `compose.caddy.yaml` with a `Caddyfile` (Caddy gets the certificate, the server is not published). Steps, key rotation, updates and the Docker-proxy rate-limit pitfall are in [deploy/remote/README.md](file:deploy/remote/README.md); they are not repeated here.

## Connecting

**Desktop app.** 1. Turn on Settings › Experimental › Remote backend. 2. In the Remote backend section ([RemoteBackend.tsx](file:shell/src/ui/settings/RemoteBackend.tsx), drawn only in the app and only with the flag on), set the address `https://host[:port]` and the access key. 3. Restart the app. With the flag off, a saved or environment remote is ignored and the local sidecar starts; the app's `RemoteStatus.enabled` tells the shell whether the flag is on ([remote_commands.rs](file:crates/papote-app/src/remote_commands.rs)). The address goes to `remote.json` in the app's data folder, the key to the OS keychain, never to a file ([remote.rs](file:crates/papote-app/src/remote.rs)). A change applies after a restart (the form offers a Restart button). When a remote backend is set the app starts no sidecar; clearing it goes back to the sidecar. A saved key is never sent to another origin: a new address needs a new key. An unusable setting (key missing from the keychain, bad address) is shown as a problem and starts nothing, rather than quietly running a local backend. For scripts and tests the environment wins and nothing is saved: `PAPOTE_REMOTE_URL` and `PAPOTE_REMOTE_KEY_FILE` (a file holding the key, at most 4096 bytes); the form is then read-only. The window's CSP gets exactly the `wss://` origin of the address, added when the app starts ([remote_csp.rs](file:crates/papote-app/src/remote_csp.rs)). Only `https://` addresses are accepted ([remote_address.rs](file:crates/papote-app/src/remote_address.rs)). The app sends the key itself as the WebSocket token. If the server closes three sockets in a row before they open (a wrong or rotated key looks like this, and so does a reboot), the shell retries every 20 s and offers the setting ([connection.ts](file:shell/src/api/connection.ts)).

**Browser.** Open the public origin: the server serves the shell, which shows a sign-in screen. The shell posts the key to `/papote/session` and keeps the 64-hex session in memory ([session.ts](file:shell/src/api/session.ts)); `sessionStorage` holds it only between pages, so a reload keeps the person signed in, and never `localStorage` or a cookie. The session lasts 12 h from sign-in, the server keeps sessions in memory (a restart signs everyone out), and the socket opens as `wss://<page host>` with the session as token. A refused session after three failed sockets is checked with `GET /papote/session`: only a 401 signs out; an outage or a 429 keeps retrying ([sessionProbe.ts](file:shell/src/api/sessionProbe.ts)). **Sign out** is in the top bar, in Settings and in the palette ([browserAuth.ts](file:shell/src/state/browserAuth.ts)): it stops the connection, sends `DELETE`, forgets the session and reloads.

```mermaid
sequenceDiagram
  participant B as Browser
  participant S as papote-server
  B->>S: GET / (the shell)
  B->>S: POST /papote/session {key}
  S-->>B: 200 {session, expiresIn}
  B->>S: WebSocket, subprotocols papote.v1 + token.<session>
  S-->>B: 101, papote.v1 only (the token is not echoed)
  B->>S: DELETE /papote/session (Bearer) = sign out
```

## Security model

Every connection goes through one front door ([front.rs](file:crates/papote-server/src/front.rs)): TLS (when configured), the request head, then the WebSocket or plain HTTP. Refusals are answered before any of the server's own sockets opens.

- **The access key** is checked in constant time, and so are sessions. A session is 64 hex from the system CSPRNG, 12 h fixed (not extended by use), at most 16 live (the oldest is dropped), memory only ([sessions.rs](file:crates/papote-server/src/sessions.rs)). A socket opened with a session closes when it is signed out or expires.
- **No cookies.** The session travels as `token.<hex>` in `Sec-WebSocket-Protocol` or as `Authorization: Bearer`. At most two `token.*` entries (a key and a session) are read; more is a crafted request, counted once for its address only.
- **Host and Origin** ([auth.rs](file:crates/papote-server/src/auth.rs)). `Host` must be the public origin's authority (`127.0.0.1:<port>` locally), checked first for every request, so a rebinding page gets 403. The WebSocket's `Origin` must be a Tauri origin or the public origin. `POST`/`GET`/`DELETE /papote/session` need exactly the public origin as `Origin`, and `POST` needs `Content-Type: application/json`, a `Content-Length` and a body of at most 4 KiB. No CORS header is ever sent ([session_http.rs](file:crates/papote-server/src/session_http.rs)).
- **Rate limiting** ([rate_limit.rs](file:crates/papote-server/src/rate_limit.rs)). Counted failures: a wrong key at sign-in, a wrong key or session at a WebSocket handshake, and a wrong but well-formed bearer (64 lowercase hex) on `GET`/`DELETE`. A request with no such bearer counts for nothing, so a page on any site cannot lock the person out. After 5 failures in a minute an address gets 429 (`Retry-After`) for 1 min, doubling each time to 1 h; a quiet hour takes one step off. 100 failures a minute from all addresses give every wrong credential 429 for a minute. **A correct key or a live session always passes**, blocked or not; only wrong ones are answered 429 and keep counting. A socket already open is never touched. IPv6 addresses count by /64. At most 10,000 addresses are tracked. The failure that starts a block is still answered 401.
- **Client address.** `X-Forwarded-For` is read only when the peer is a `--trusted-proxy`, from the right, the first entry that is not itself a trusted proxy.
- **Seats and timeouts** ([seats.rs](file:crates/papote-server/src/seats.rs), [connection.rs](file:crates/papote-server/src/connection.rs)). At most 64 connections before their handshake, and 8 per client address in a remote backend (the local sidecar has no per-address cap). One 15 s deadline covers everything before the handshake has passed: TLS, the head, the body, the answer. The head is at most 16 KiB, 64 headers, a 2048-byte target; HTTP/1.1 and 1.0 only, no chunked bodies, no keep-alive ([http.rs](file:crates/papote-server/src/http.rs)).
- **Headers on every HTTP answer:** a `Content-Security-Policy` (`default-src 'self'`, `connect-src 'self'` plus the public `wss://` origin, `frame-src 'none'`, `object-src 'none'`, `form-action 'none'`, `frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`, `Cross-Origin-Opener-Policy` and `Cross-Origin-Resource-Policy: same-origin`, `Cache-Control: no-store` (the shell's assets: `public, max-age=3600`; `index.html`: `no-cache`) and, with TLS or a proxy, `Strict-Transport-Security: max-age=31536000`.
- **Static files** ([static_files.rs](file:crates/papote-server/src/static_files.rs)). Paths with `..`, dot-leading segments, backslashes, colons, control characters, a leftover `%`, Windows device names or trailing dots/spaces are refused with 400; the real path (symlinks followed) must stay inside the folder. No listing; a route without an extension falls back to `index.html`, a missing asset is 404; files over 64 MiB are not served.
- **Logs never hold a secret** (key, session, token). Lines an outsider can make at will are written once per reason per 10 s, with the number left out ([log_throttle.rs](file:crates/papote-server/src/log_throttle.rs)).
- **Plugin views.** A view's worker has no `fetch`, `XMLHttpRequest`, `WebSocket` or other connection API ([view-prelude.js](file:shell/public/view-prelude.js)), and there is no cookie to inherit. The session is read from `sessionStorage` once at boot and held in a module, and the requests use the `fetch` taken at boot, so later page code finds neither. What else a plugin can reach is in [[Plugin isolation]].
- **Single sign-on** is not built in. For OIDC (Keycloak), put oauth2-proxy in front of the Caddy variant; the access key stays required ([deploy/remote/README.md](file:deploy/remote/README.md)). See also [[Backend › Local API security]] for the local sidecar.

## Tests

- Server units, beside the code: `network_tests.rs`, `auth_tests.rs`, `sessions_tests.rs`, `rate_limit_tests.rs`, `seats_tests.rs`, `http_tests.rs`, `static_files_tests.rs`, `log_throttle_tests.rs` (in `crates/papote-server/src/`).
- Server end to end and hostile, in `crates/papote-server/tests/`: `remote_ws.rs`, `remote_list_ws.rs`, `remote_lockout.rs` and the `remote_hostile_*.rs` files (`auth`, `config`, `http`, `logs`, `origin`, `rate`, `seats`, `session`, `slow`, `static`, `tls`) on the rig of `remote_harness.rs`, `remote_ws_rig.rs` and `remote_cert.rs`.
- Desktop app: `remote_tests.rs`, `remote_commands_tests.rs`, `remote_csp_tests.rs`, `remote_hostile_tests.rs`, `remote_origin_tests.rs` (`crates/papote-app/src/`).
- Shell, in `shell/test/`: `launch*.test.ts`, `session*.test.ts`, `sessionProbe.test.ts`, `browserAuth.test.ts`, `connection*.test.ts`, `remoteBackend*.test.ts`, `signInDrawn.test.ts`.

Checked by hand on 2026-12-22 (debug build, Windows; from the notes): loopback remote mode (sign-in screen, wrong key refused, a demo turn over the socket, reload keeps the session; security headers; session POST without or with a foreign `Origin` → 403, `text/plain` → 415, GET and DELETE of the session, WebSocket with session or key, foreign `Host`/`Origin` → 403, nine traversal paths → 400) and TLS on `0.0.0.0` with a self-signed certificate (each refused start with its reason, HSTS, `connect-src wss://localhost:<port>`, plain HTTP to the TLS port closed, 5 wrong keys → 401 then 429). That run found two problems, since fixed in the code: Sign out unreachable before a workspace exists (the top-bar button exists now), and a new socket with a live session refused while its address was blocked (a right credential now passes).

**Not checked:** the desktop app's Remote backend setting was not run, and the Docker image was not built (no buildx or compose on that machine), so the Dockerfile and compose files are read, not run.

## Limits and open points

- Sessions are memory only: a server restart signs browsers out. Accepted for one person.
- No key rotation command: change the secret file and recreate the container; every client then needs the new key.
- One person per backend. A phone is covered by the browser shell; there is no phone app, and no top bar made for phone widths.
- No built-in OIDC; the access key is the only credential the server checks.
- The shell never draws plugin frames in a browser tab (`frame-src 'none'`).
- The image's bundled plugin folder is empty today and the starter set export (`/opt/papote/starter`) is reserved, not built. Hosted updates and the image on GHCR (`ghcr.io/papotelabs/papote-server`, the compose default) are on the [[Roadmap]]; that the image is published there is *unconfirmed*.
- With Docker's default userland proxy every client shares one address and one rate-limit bucket (see the README).
