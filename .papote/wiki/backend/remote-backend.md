# Remote backend

A remote backend is `papote-server` running on another machine or in a container, reached over the network by the desktop app or by a browser. It is for one person: one backend, one access key, no teams or accounts. Use it to keep agents running on a box that stays on, or to open Papote from a machine (or a phone's browser) that has no install.

**Experimental, off by default.** The feature is behind the `remoteBackend` flag ([experimental.rs](file:crates/papote-core/src/experimental.rs)). Turn it on:

- **Desktop app:** Settings › Experimental › Remote backend. The Remote backend section of the settings is shown only while the flag is on.
- **Server:** `"remoteBackend": true` in `experimental.json` in the server's data folder, or `--experimental remote-backend` on the command line (the flag for that start only, whatever the file says).
- **Docker image:** it opts in by itself: its entrypoint passes `--experimental remote-backend`.

The flag is read when the server or the app starts: turning it off does not stop a server already running in remote mode. With the flag off, the server refuses to start in remote mode, and the app ignores any saved or environment remote setting and starts its local sidecar.

**Checked against the code on 2026-12-25.**

## What runs where

The server's machine runs everything that acts: agents, terminals, the Browser plugin's connection, files, plugin backends and the database. The person's screen keeps only what is on it: screenshots and the clipboard (see the comment of [remoteServer.ts](file:shell/src/state/remoteServer.ts)).

What would mix the two machines is swapped or hidden when the shell knows the server is remote (`serverIsRemote()`: a `wss://` host, or a browser tab on a remote origin):

| Feature | Remote |
|---|---|
| Native folder or zip picker for installing a plugin | The server-side file dialog browses the server's disk ([InstallPicker.tsx](file:shell/src/ui/settings/InstallPicker.tsx)) |
| Reveal in the file manager (`papote:reveal` from a plugin view) | Refused: "the backend runs on another machine" ([hostCalls.ts](file:shell/src/plugins/hostCalls.ts)) |
| `http://` links in a log (a loopback address a process printed) | Refused, since it would open this computer's own port ([open.ts](file:shell/src/log/open.ts)) |
| Plugin render frames (diagram fences, frame views) | Not drawn in a browser tab: the server's policy is `frame-src 'none'` ([frames.ts](file:shell/src/state/frames.ts)). The desktop app, remote or not, still draws them |
| Plugin code in Papote's own window (interface modules, page views, `ui.replace`, `ui.inject`, plugin styles) | Never runs, in a browser tab or in the app connected to a remote server ([pageCode.ts](file:shell/src/state/pageCode.ts)). Plugin frames the app draws are sandboxed whatever the plugin's grant says ([frameOrigin.ts](file:shell/src/plugins/frameOrigin.ts)) |

**What is lost.** With a remote server a plugin cannot change Papote's interface: no replaced screen, no placed view, no theme or style from a plugin, and no plugin view that runs in the page (a view that needs `ctx.frame` or the page runtime shows a notice instead). Plugins still run on the server and their worker views and tools work; only what would run in the shell's own window is off. The reason: that code shares the window's origin, so in a tab it could read the session, and in the app it could call Tauri commands such as repointing the app at another server. With a local sidecar nothing changes.

## Setting up the server

Flags of `papote-server` ([config.rs](file:crates/papote-server/src/config.rs), [network.rs](file:crates/papote-server/src/network.rs)). A release build accepts all of them; `--allow-origin` stays debug-only.

| Flag | Meaning |
|---|---|
| `--listen <ip>:<port>` | Address to bind, such as `0.0.0.0:7420` or `[::]:7420`. Default `127.0.0.1:<--port>`. A non-loopback address is "remote mode". Not with `--port` |
| `--tls-cert <pem>` `--tls-key <pem>` | Serve TLS (rustls, HTTP/1.1 only, no client certificates). Both or neither |
| `--behind-tls-proxy` | A proxy in front terminates TLS: the server speaks plain HTTP and sends HSTS. Refused with `--tls-cert`. On a non-loopback listen it needs `--trusted-proxy`, and the server closes every other peer at accept |
| `--public-origin <https://host[:port]>` | The address people open. Its `host[:port]` is the only `Host` accepted; it joins the accepted `Origin`s beside the desktop app's. No path, query or user. Required beyond loopback; `http://` only with a loopback listen. Giving it also turns on the session endpoint |
| `--trusted-proxy <ip or range>` (repeatable) | Peers whose `X-Forwarded-For` is read for rate limiting and seats: an address (`172.30.0.2`) or a range (`10.0.0.0/8`, `fd00::/8`) ([proxy_range.rs](file:crates/papote-server/src/proxy_range.rs)). A bare address is exact, never its /64 |
| `--shell-dir <dir>` | The built shell (`shell/dist`, it must hold `index.html`) served over HTTP(S) on the same port. Without it, plain HTTP gets 404 |
| `--experimental remote-backend` | Opts in to the experimental remote backend for this start, whatever `experimental.json` says. The only name accepted; another word is refused. Needed for any remote mode unless `remoteBackend` is on in `experimental.json` |

The access key is not a flag: it is the first line of standard input, 32 to 128 lowercase hex characters (`openssl rand -hex 32`). It is never logged. With a public origin the server also refuses a key that is plainly not random: fewer than 8 different digits, or one block of 1 to 8 characters repeated (`0000…`, `abab…`) ([auth.rs](file:crates/papote-server/src/auth.rs), checked in `main.rs`).

Three ways to run it:

1. **Built-in TLS.** `--listen 0.0.0.0:7420 --tls-cert c.pem --tls-key k.pem --public-origin https://papote.example.org:7420 --shell-dir shell/dist`.
2. **Behind a TLS proxy** such as Caddy: `--listen <internal ip>:7420 --behind-tls-proxy --public-origin https://papote.example.org --trusted-proxy <proxy ip> --shell-dir shell/dist`.
3. **Loopback, for tests.** `--listen 127.0.0.1:7431 --public-origin http://127.0.0.1:7431 --shell-dir shell/dist`: plain HTTP, allowed only on loopback.

The server refuses to start (and says what to do) when:

- it would run in remote mode (a non-loopback listen address, a public origin, TLS, a proxy or a shell folder) and neither `--experimental remote-backend` is given nor `remoteBackend` is on in `<data-dir>/experimental.json`: "the remote backend is experimental: turn it on in Settings › Experimental, or pass --experimental remote-backend" ([experimental.rs](file:crates/papote-server/src/experimental.rs); checked in `main.rs` before anything is bound);
- both `--listen` and `--port` are given, or `--listen` is not `<ip>:<port>`;
- only one of `--tls-cert` and `--tls-key` is given, or TLS and `--behind-tls-proxy` are both given;
- the listen address is not loopback and there is neither TLS nor `--behind-tls-proxy`, or no `--public-origin`, or the public origin is `http://`;
- `--trusted-proxy` is not an IP or a range, or `--behind-tls-proxy` is given on a non-loopback listen with no `--trusted-proxy`; `--shell-dir` is not a folder or has no `index.html`;
- the certificate or key cannot be read, is not PEM, or they do not fit together (`tls.rs`; the message never holds key content);
- the first line of stdin is not a 32–128 hex key, or, with a public origin, the key is weak (above).

On Unix a `--tls-key` that group or others can read is only said once at start, not refused (a Docker secret's mode is the host's).

### Docker

The [Dockerfile](file:Dockerfile) builds the server, the plugin runner, `rtk` and the shell (copied to `/opt/papote/shell`) into one image, run as uid 10001 under `tini`; data is the `/data` volume. Its entrypoint reads:

| Variable | Meaning |
|---|---|
| `PAPOTE_PUBLIC_ORIGIN` | Required: becomes `--public-origin` |
| `PAPOTE_TOKEN_FILE` | The key's file; default `/run/secrets/papote_token`, piped to stdin |
| `PAPOTE_TLS_CERT`, `PAPOTE_TLS_KEY` | TLS files; default `/run/secrets/papote_tls_cert` and `papote_tls_key` when both exist |
| `PAPOTE_BEHIND_TLS_PROXY=1` | Plain HTTP behind a proxy (instead of TLS). Needs `PAPOTE_TRUSTED_PROXIES` |
| `PAPOTE_TRUSTED_PROXIES` | Comma-separated IPs or ranges, each a `--trusted-proxy`. Required with `PAPOTE_BEHIND_TLS_PROXY=1`; then they are the only peers the server answers |
| `PAPOTE_PORT` (7420), `PAPOTE_DATA_DIR` (`/data`) | Port and data folder |

It always passes `--experimental remote-backend --listen 0.0.0.0:$PAPOTE_PORT --shell-dir /opt/papote/shell`. Without TLS and without `PAPOTE_BEHIND_TLS_PROXY=1`, without the public origin, or with `PAPOTE_BEHIND_TLS_PROXY=1` and no `PAPOTE_TRUSTED_PROXIES`, it exits with code 64 and says why. Secrets are bind-mounted files that keep their host owner: give them to uid 10001 and mode 400, or the entrypoint exits saying the file is not readable. The healthcheck is only a TCP connect.

Two compose examples (hardening: `cap_drop: ALL`, `no-new-privileges`, read-only root, `/tmp` tmpfs, pid and memory limits): `compose.yaml` (built-in TLS) and `compose.caddy.yaml` with a `Caddyfile` (Caddy gets the certificate, the server is not published). Steps, key rotation, updates and the Docker-proxy rate-limit pitfall are in [deploy/remote/README.md](file:deploy/remote/README.md); they are not repeated here.

## Connecting

**Desktop app.** 1. Turn on Settings › Experimental › Remote backend. 2. In the Remote backend section ([RemoteBackend.tsx](file:shell/src/ui/settings/RemoteBackend.tsx), drawn only in the app and only with the flag on), set the address `https://host[:port]` and the access key. 3. Restart the app. With the flag off, a saved or environment remote is ignored and the local sidecar starts; the app's `RemoteStatus.enabled` tells the shell whether the flag is on ([remote_commands.rs](file:crates/papote-app/src/remote_commands.rs)). The address goes to `remote.json` in the app's data folder, the key to the OS keychain, never to a file ([remote.rs](file:crates/papote-app/src/remote.rs)). The keychain entry holds the origin together with the key, as JSON, under an account named after the data folder (`access-key@` and 16 hex characters of the SHA-256 of its path), so an installed app and a dev build keep separate keys ([remote_keys.rs](file:crates/papote-app/src/remote_keys.rs)). A key is given only to the origin it was saved with: when `remote.json` and the entry disagree (another program rewrote the file, a save stopped halfway) the setting reads as broken and says to type the key again, never a key sent to another host. A change applies after a restart (the form offers a Restart button). When a remote backend is set the app starts no sidecar; clearing it goes back to the sidecar. A new address needs a new key. An unusable setting (key missing from the keychain, mismatch, bad address) is shown as a problem and starts nothing, rather than quietly running a local backend. For scripts and tests the environment wins and nothing is saved: `PAPOTE_REMOTE_URL` and `PAPOTE_REMOTE_KEY_FILE` (a file holding the key, at most 4096 bytes; on Unix refused when group or others can read it) ([remote_key_file.rs](file:crates/papote-app/src/remote_key_file.rs)); the form is then read-only. Only `https://` addresses are accepted, with a host name or an IPv4 address, never an IPv6 literal (the window's policy has no grammar for one) ([remote_address.rs](file:crates/papote-app/src/remote_address.rs)).

The setting is read once, before the app is built: the window's CSP gets exactly the `wss://` origin of the address (and gives up `ws://127.0.0.1:*`) ([remote_csp.rs](file:crates/papote-app/src/remote_csp.rs)), and the app keeps that plan for the run. The keychain is not read then: it is read at the first `launch`, off the async threads and retried a few times when it fails, and with the flag off nothing reads it (`clear` still works, as the way back). The key never reaches the webview. The app trades it for a session itself, in Rust, with `POST /papote/session` over HTTPS (the OS's root certificates, no redirect, 15 s), keeps the session in memory, checks it with `GET /papote/session` before handing it out again, and trades again when it is about to expire. `launch` answers `{url, token: <session>, remote: true}` ([remote_session.rs](file:crates/papote-app/src/remote_session.rs), [boot_commands.rs](file:crates/papote-app/src/boot_commands.rs)). After a refused key (401) it posts nothing more until the setting changes or the person presses retry, and after a 429 it waits the `Retry-After`, so a wrong key never loops against the rate limit. The shell treats the server as remote when `launch` says `remote: true`, so a tunnel to `https://127.0.0.1` is remote too ([remoteServer.ts](file:shell/src/state/remoteServer.ts)).

The commands that change the setting (`remote_backend_set`, `_clear`, `_restart`) answer the main window only and need this start's launch key, which the page gets only inside the launch seam `window.__PAPOTE_LAUNCH__`; the shell takes the seam at boot and deletes it from `window`, so page code that runs later cannot repoint the app ([init_scripts.rs](file:crates/papote-app/src/init_scripts.rs), [launch.ts](file:shell/src/api/launch.ts)). The main window also refuses to navigate away from the app's own origins ([main_window.rs](file:crates/papote-app/src/main_window.rs)).

If the server closes three sockets in a row before they open (a wrong or rotated key looks like this, and so does a reboot), the shell retries every 20 s and offers the setting ([connection.ts](file:shell/src/api/connection.ts)).

**Browser.** Open the public origin: the server serves the shell, which shows a sign-in screen. The shell posts the key to `/papote/session` (the only place the key travels) and keeps the 64-hex session in memory while the page runs ([session.ts](file:shell/src/api/session.ts)). Between two pages it is in the tab's `sessionStorage`, written only on a trusted `pagehide` and taken out again when the next page loads or is shown, so a reload stays signed in and the browser's "reopen closed tab" can bring the session back until it expires or the person signs out; closing the tab does not sign out. It is never in `localStorage` or a cookie. The sign-in is refused before any request on a plain-http page that is not loopback (the key would cross the network in clear). The session lasts 12 h from sign-in, or 4 h with no open socket and no check, whichever comes first; the server keeps sessions in memory (a restart signs everyone out), and the socket opens as `wss://<page host>` with the session as token, never the key. A refused session after three failed sockets is checked with `GET /papote/session`: only a 401 signs out; an outage or a 429 keeps retrying ([sessionProbe.ts](file:shell/src/api/sessionProbe.ts)). **Sign out** is in the top bar, in Settings and in the palette ([browserAuth.ts](file:shell/src/state/browserAuth.ts)): it stops the connection, sends `DELETE`, forgets the session and reloads.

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

The desktop app does the same exchange in Rust (see above), so its WebSocket also carries a session. `DELETE /papote/sessions` (Bearer, exactly the public `Origin`) ends every session and closes their sockets (204); no shell code calls it.

## Security model

Every connection goes through one front door ([front.rs](file:crates/papote-server/src/front.rs)): TLS (when configured), the request head, then the WebSocket or plain HTTP. Refusals are answered before any of the server's own sockets opens.

- **The access key and sessions** are checked in constant time. A remote backend's WebSocket takes a session only: a key presented there is a wrong credential. The key travels only in the body of `POST /papote/session`, so no proxy's header log holds it. A session is 64 hex from the system CSPRNG, 12 h fixed (not extended by use), at most 16 live (the oldest is dropped), memory only; one with no open socket and no successful `GET /papote/session` for 4 h ends sooner, the 12 h staying its maximum ([sessions.rs](file:crates/papote-server/src/sessions.rs)). A socket opened with a session closes (policy violation, requests in flight aborted) when it is signed out or expires. `DELETE /papote/sessions` ends them all.
- **No cookies.** The session travels as `token.<hex>` in `Sec-WebSocket-Protocol` or as `Authorization: Bearer`. At most two `token.*` entries are read; more is a crafted request, counted once for its address only (never in the global total).
- **Host and Origin** ([auth.rs](file:crates/papote-server/src/auth.rs)). `Host` must be the public origin's authority (`127.0.0.1:<port>` locally), checked first for every request, so a rebinding page gets 403. The WebSocket's `Origin` must be a Tauri origin or the public origin. `POST` and `DELETE /papote/session` and `DELETE /papote/sessions` need exactly the public origin as `Origin`; `GET /papote/session` takes that origin or none (a same-origin `fetch` GET sends none), never another. `POST` needs `Content-Type: application/json`, a `Content-Length` and a body of at most 4 KiB. No CORS header is ever sent ([session_http.rs](file:crates/papote-server/src/session_http.rs)).
- **Rate limiting** ([rate_limit.rs](file:crates/papote-server/src/rate_limit.rs)). Counted failures: a wrong key at sign-in, a wrong key or session at a WebSocket handshake, and a wrong but well-formed bearer (64 lowercase hex) on `GET /papote/session`. A request with no such bearer counts for nothing, so a page on any site cannot lock the person out; a sign-out with a session that is gone counts for nothing either. After 5 failures in a minute an address gets 429 (`Retry-After`) for 1 min, doubling each time to 1 h; a quiet hour takes one step off. 100 failures a minute from all addresses give every wrong credential 429 for a minute; a failure from an address already blocked counts for that address only, so one address cannot start the global block. **A correct key or a live session always passes**, blocked or not; only wrong ones are answered 429 and keep counting. A socket already open is never touched. IPv6 addresses count by /64. At most 10,000 addresses are tracked; when all are blocked, a new one counts only in the global total. The failure that starts a block is still answered 401.
- **Client address.** `X-Forwarded-For` is read only when the peer is a `--trusted-proxy`, from the right, the first entry that is not itself a trusted proxy. An entry may be an address with a port (`1.2.3.4:5678`) or in brackets (`[2001:db8::1]`, `[2001:db8::1]:443`); one that is not an address ends the reading and the peer (the proxy) is used. With `--behind-tls-proxy` on a non-loopback listen, a peer that is not a trusted proxy is closed at accept before anything is read.
- **Seats and timeouts** ([seats.rs](file:crates/papote-server/src/seats.rs), [connection.rs](file:crates/papote-server/src/connection.rs), [front.rs](file:crates/papote-server/src/front.rs)). A connection holds a seat from accept until its handshake has passed or its answer is written: at most 256 in all, and 8 per client address in a remote backend (the local sidecar has no per-address cap). An IPv6 address counts by its /56 here (a subscriber can open sockets from any /64 of it), an IPv4-mapped one as the IPv4. A trusted proxy's own connections are not counted per address: the client behind it is, once `X-Forwarded-For` is read, and one over its 8 gets 503. One 15 s deadline covers everything before the handshake has passed, and inside it the TLS handshake has 5 s and the whole request head 3 s from the accept. When all 256 seats are taken, the oldest connection that has not yet sent a whole head is closed and its seat goes to the newcomer; the newcomer is dropped only when there is none (an address at its own cap never closes anyone). The head is at most 16 KiB, 64 headers, a 2048-byte target; HTTP/1.1 and 1.0 only, no chunked bodies, no keep-alive ([http.rs](file:crates/papote-server/src/http.rs)).
- **Headers on every HTTP answer:** a `Content-Security-Policy` as `content_security_policy` in `front.rs` builds it: `default-src 'self'`, `connect-src 'self'` plus the public `wss://` origin, `worker-src 'self' blob:`, `frame-src 'none'`, `img-src 'self' data: blob:`, `media-src 'self' data:`, `style-src 'self' 'unsafe-inline'`, `script-src 'self'` (no `blob:` scripts), `font-src 'self' data:`, `object-src 'none'`, `base-uri 'none'`, `form-action 'none'`, `frame-ancestors 'none'`; no image or media comes from another site, so a script that ran in the page could not send the session out in an image address. Then `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`, `Cross-Origin-Opener-Policy` and `Cross-Origin-Resource-Policy: same-origin`, `Cache-Control: no-store` (the shell's assets: `public, max-age=3600`; `index.html`: `no-cache`) and, with TLS or a proxy, `Strict-Transport-Security: max-age=31536000`.
- **Static files** ([static_files.rs](file:crates/papote-server/src/static_files.rs)). Paths with `..`, dot-leading segments, backslashes, colons, control characters, a leftover `%`, Windows device names or trailing dots/spaces are refused with 400; the real path (symlinks followed) must stay inside the folder. No listing; a route without an extension falls back to `index.html`, a missing asset is 404; files over 64 MiB are not served, and a file is streamed, never read whole. An answer over 32 KiB gives its seat back before it is written, under a limit of its own (30 s plus 1 s per 16 KiB, at most 5 min), so a slow link loading the bundle does not hold a seat.
- **TLS files.** The certificate and key are looked at every 5 minutes; when their modified time or length changed and the pair is valid, new connections use it, with no restart. A pair that is not usable is said once and the old one stays ([tls.rs](file:crates/papote-server/src/tls.rs)).
- **Logs never hold a secret** (key, session, token). Lines an outsider can make at will are written at most once per reason per 10 s, with the number left out; for the lines that name a client, per reason and address (IPv6 by /64, at most 1,024 pairs kept), so one attacker's refusals do not hide another's ([log_throttle.rs](file:crates/papote-server/src/log_throttle.rs)).
- **Plugin views.** A view's worker has no `fetch`, `XMLHttpRequest`, `WebSocket` or other connection API ([view-prelude.js](file:shell/public/view-prelude.js)), and there is no cookie to inherit. The shell reads the session from `sessionStorage` once at boot, takes it out of the storage at once and holds it in a module; the requests use the `fetch` taken at boot ([guard.ts](file:shell/src/api/guard.ts), [bootNative.ts](file:shell/src/api/bootNative.ts)), so later page code finds neither. With a remote server no plugin code runs in the window at all (see What runs where). What else a plugin can reach is in [[Plugin isolation]].
- **Single sign-on** is not built in. For OIDC (Keycloak), put oauth2-proxy in front of the Caddy variant; the access key stays required ([deploy/remote/README.md](file:deploy/remote/README.md)). See also [[Backend › Local API security]] for the local sidecar.

## Tests

- Server units, beside the code: `network_tests.rs`, `auth_tests.rs`, `sessions_tests.rs`, `rate_limit_tests.rs`, `seats_tests.rs`, `http_tests.rs`, `static_files_tests.rs`, `log_throttle_tests.rs` (in `crates/papote-server/src/`).
- Server end to end and hostile, in `crates/papote-server/tests/`: `remote_ws.rs`, `remote_list_ws.rs`, `remote_lockout.rs` and the `remote_hostile_*.rs` files (`auth`, `config`, `http`, `logs`, `origin`, `rate`, `seats`, `session`, `slow`, `static`, `tls`) on the rig of `remote_harness.rs`, `remote_ws_rig.rs` and `remote_cert.rs`.
- Desktop app: `remote_tests.rs`, `remote_commands_tests.rs`, `remote_csp_tests.rs`, `remote_hostile_tests.rs`, `remote_origin_tests.rs` (`crates/papote-app/src/`).
- Shell, in `shell/test/`: `launch*.test.ts`, `session*.test.ts`, `sessionProbe.test.ts`, `browserAuth.test.ts`, `connection*.test.ts`, `remoteBackend*.test.ts`, `signInDrawn.test.ts`.

Checked by hand on 2026-12-22 (debug build, Windows; from the notes): loopback remote mode (sign-in screen, wrong key refused, a demo turn over the socket, reload keeps the session; security headers; session POST without or with a foreign `Origin` → 403, `text/plain` → 415, GET and DELETE of the session, WebSocket with session or key, foreign `Host`/`Origin` → 403, nine traversal paths → 400) and TLS on `0.0.0.0` with a self-signed certificate (each refused start with its reason, HSTS, `connect-src wss://localhost:<port>`, plain HTTP to the TLS port closed, 5 wrong keys → 401 then 429). That run found two problems, since fixed in the code: Sign out unreachable before a workspace exists (the top-bar button exists now), and a new socket with a live session refused while its address was blocked (a right credential now passes). That run predates the changes of the two security reviews (session-only socket, idle limit, seats, `--trusted-proxy` ranges, the CSP, the desktop app's key exchange): they were checked against the code on 2026-12-25 by reading it, and the by-hand run was not repeated.

**Not checked by running:** the desktop app's Remote backend setting (keychain, the runtime CSP header, the launch seam) was never run by hand, and the Docker image and the compose files were not built or started (no buildx or compose on that machine): the Dockerfile, entrypoint and compose files are read, not run. The code behind `cfg(unix)` (the TLS key mode warning, the key file's mode check) has been compiled on Windows only so far.

## Limits and open points

- Sessions are memory only: a server restart signs browsers out. Accepted for one person.
- No key rotation command: change the secret file and recreate the container; every client then needs the new key.
- One person per backend. A phone is covered by the browser shell; there is no phone app, and no top bar made for phone widths.
- No built-in OIDC; the access key is the only credential the server checks.
- The shell never draws plugin frames in a browser tab (`frame-src 'none'`), and runs no plugin page code, interface change or style with a remote server, in a tab or in the app (see What runs where).
- A TLS-inspecting proxy whose root certificate is installed on the person's computer (some company networks) can read the key at sign-in. Do not sign in through one.
- The image's bundled plugin folder is empty today and the starter set export (`/opt/papote/starter`) is reserved, not built. Hosted updates and the image on GHCR (`ghcr.io/papotelabs/papote-server`, the compose default) are on the [[Roadmap]]; that the image is published there is *unconfirmed*.
- With Docker's default userland proxy, rootless Docker or Docker Desktop, every client shows the same address and shares one rate-limit bucket and one set of seats (see the README).
