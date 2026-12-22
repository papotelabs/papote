# Running Papote's backend on a server

> **Experimental.** The remote backend is off by default in the desktop app (Settings › Experimental › Remote backend); this image opts in by itself. Its behaviour and flags may change.

Two examples. Both serve the shell to browsers and the WebSocket to the desktop app on one address.

- `compose.yaml`: the server does its own TLS (you bring a certificate and key).
- `compose.caddy.yaml` + `Caddyfile`: Caddy gets the HTTPS certificate by itself; the server is not published.

Real keys and certificates live in `secrets/` (git-ignored). Never commit them.

## 1. Make the access key

One long random key signs you in, from the browser and from the desktop app.

```sh
mkdir -p secrets && chmod 700 secrets
umask 077
openssl rand -hex 32 > secrets/papote_token
sudo chown 10001:10001 secrets/papote_token
sudo chmod 400 secrets/papote_token
```

The key is accepted only as 32 to 128 lowercase hex characters (`openssl rand -hex 32` gives 64). Never commit it. Keep a copy in your password manager: you type it in the browser's sign-in screen and in the desktop app.

Compose secrets are bind mounts that keep the host file's owner and mode, and the server runs as uid 10001, not root. A `chmod 600` file owned by you is unreadable in the container: it exits with code 64 and says the file exists but is not readable by uid 10001. Give every file under `secrets/` (token, `tls-cert.pem`, `tls-key.pem`) to uid 10001 the same way:

```sh
sudo chown 10001:10001 secrets/*
sudo chmod 400 secrets/*
```

(`secrets/` itself stays 700 and yours: Docker reads the files as root.) On Windows with Docker Desktop (WSL 2 or Hyper-V), host owners and modes do not map: `chown` has no effect there and the file is usually readable as it is. If the container still reports it unreadable, keep the project inside the WSL filesystem (`~/papote`, not `/mnt/c/...`) and run the commands above in WSL.

## 2. Start

Built-in TLS: copy your certificate chain to `secrets/tls-cert.pem` and its private key to `secrets/tls-key.pem` (mode 600), then:

```sh
PAPOTE_PUBLIC_ORIGIN=https://papote.example.org:7420 docker compose up -d
```

`PAPOTE_PUBLIC_ORIGIN` must be the address you type in the browser. Its host (and port) are the only `Host` the server accepts.

With Caddy (ports 80 and 443 free, the domain pointing at this host):

```sh
PAPOTE_DOMAIN=papote.example.org docker compose -f compose.caddy.yaml up -d
```

Set `PAPOTE_IMAGE=ghcr.io/papotelabs/papote-server@sha256:<digest>` to deploy by digest. Check with `docker compose ps` (the healthcheck is a TCP connect) and `docker compose logs papote` (the key is never logged).

## 3. Connect

- Browser: open the public origin and enter the access key. The session lasts 12 hours, then you sign in again; a server restart signs you out.
- Desktop app: first turn on Settings › Experimental › Remote backend; then, in Settings, Remote backend, set the address (`https://papote.example.org:7420`) and the access key (kept in the OS keychain); then restart the app.

Terminal, browser and files act on the server's machine, not on yours.

## 4. Rotate the key

```sh
umask 077
openssl rand -hex 32 > secrets/papote_token
sudo chown 10001:10001 secrets/papote_token && sudo chmod 400 secrets/papote_token
docker compose up -d --force-recreate papote   # add -f compose.caddy.yaml for the Caddy variant
```

Rotating is a new secret file plus a recreate. A restart signs every browser session out; give the new key to each client.

## 5. Update the image

```sh
docker compose pull && docker compose up -d
```

Data lives in the `papote-data` volume and survives updates. Back it up before a major update.

## Client addresses and rate limiting

Docker's userland proxy (the default for published ports) makes every client appear as the bridge gateway, notably over IPv6. The server then sees one address, so all clients, you and an attacker, share one rate-limit bucket. Fix it on the host, in `/etc/docker/daemon.json`, then restart Docker:

```json
{ "userland-proxy": false }
```

or use host networking (`network_mode: host`; then the compose `ports:` are dropped). With Caddy, the same applies to Caddy's own published ports 80 and 443. Caddy puts the real client IP in `X-Forwarded-For`, and the server reads it only from Caddy's address (`PAPOTE_TRUSTED_PROXIES: 172.30.0.2`, the only trusted proxy); a header sent by anyone else is ignored.

## Notes

- The root filesystem is read-only. `HOME` is `/data/home` (created at start, mode 700) so CLI providers, git and npm can keep their config; `/tmp` is a 512 MB tmpfs (mode 1777, `nosuid,nodev`, not `noexec`, since tools may run helpers they unpack there). The container's logs rotate at 3 files of 10 MB.
- Remote mode refuses to start without TLS, or `PAPOTE_BEHIND_TLS_PROXY=1`, or without `PAPOTE_PUBLIC_ORIGIN`; the container exits with code 64 and says why.
- `PAPOTE_TRUSTED_PROXIES` (comma-separated IPs) names the peers whose `X-Forwarded-For` is read for rate limiting. Leave it unset without a proxy.
- Do not expose the server over plain HTTP on the internet. For single sign-on (OIDC), put oauth2-proxy in front of the Caddy variant; the access key stays required.
