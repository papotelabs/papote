# Running Papote's backend on a server

> **Experimental.** The remote backend is off by default in the desktop app (Settings › Experimental › Remote backend); this image opts in by itself. Its behaviour and flags may change.

Three examples. Each serves the shell to browsers and the WebSocket to the desktop app on one address.

- `compose.yaml`: the server does its own TLS (you bring a certificate and key).
- `compose.caddy.yaml` + `Caddyfile`: Caddy gets the HTTPS certificate by itself; the server is not published.
- `compose.host-caddy.yaml`: for a host whose own Caddy already serves other sites on ports 80 and 443.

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

Caddy publishes ports 80 and 443. If another program holds them and something in front maps the public 80 and 443 to other ports of this host (Let's Encrypt must still reach Caddy through them), set `CADDY_HTTP_PORT` and `CADDY_HTTPS_PORT`, as `PAPOTE_HOST_PORT` does for the built-in TLS variant. When people then open another port than 443, also set `PAPOTE_PUBLIC_ORIGIN=https://papote.example.org:<port>`: the server accepts no other `Host`.

With a Caddy that already runs on the host (the domain pointing at this host):

```sh
PAPOTE_DOMAIN=papote.example.org docker compose -f compose.host-caddy.yaml up -d
```

Then add the site to `/etc/caddy/Caddyfile`, and run `sudo caddy validate --adapter caddyfile --config /etc/caddy/Caddyfile` and `sudo systemctl reload caddy`:

```
papote.example.org {
	reverse_proxy 127.0.0.1:7420
}
```

The server listens on the host's loopback only, so the firewall needs no change. If you set `PAPOTE_HOST_PORT`, use that port in the Caddyfile.

Set `PAPOTE_IMAGE=ghcr.io/papotelabs/papote-server@sha256:<digest>` to deploy by digest. Check with `docker compose ps` (the healthcheck is a TCP connect) and `docker compose logs papote` (the key is never logged).

## 3. Connect

- Browser: open the public origin and enter the access key. The session lasts 12 hours at most, and ends after 4 hours with no tab open; then you sign in again. A server restart signs you out. Closing the tab does not (the browser can reopen it, still signed in): use Sign out, or Sign out everywhere to end the sessions of every browser and of the desktop app at once.
- Desktop app: first turn on Settings › Experimental › Remote backend; then, in Settings, Remote backend, set the address (`https://papote.example.org:7420`) and the access key (kept in the OS keychain); then restart the app.

Terminal, browser and files act on the server's machine, not on yours.

## 4. Rotate the key

```sh
umask 077
openssl rand -hex 32 > secrets/papote_token
sudo chown 10001:10001 secrets/papote_token && sudo chmod 400 secrets/papote_token
docker compose up -d --force-recreate papote   # add -f and the file's name for a Caddy variant
```

Rotating is a new secret file plus a recreate. A restart signs every browser session out; give the new key to each client.

## 5. Update the image

```sh
docker compose pull && docker compose up -d
```

Data lives in the `papote-data` volume and survives updates. Back it up before a major update.

## Building the image yourself

From the repository's root:

```sh
curl -fsS -o catalogue-root.json https://papotelabs.github.io/releases/metadata/1.root.json
docker buildx build --load -t papote-server:local .
```

`catalogue-root.json` is what the server trusts to read the Papote catalogue. Without it the image still builds, but the Marketplace shows no plugin of Papote's ("not configured"). Whoever controls that file chooses which catalogue is trusted: compare it with the release repository's own copy. Then start with `PAPOTE_IMAGE=papote-server:local`.

## Client addresses and rate limiting

The server limits failed sign-ins and waiting connections per client address, so it must see each client's real address. Three Docker setups hide it and make every client, you and an attacker, one address that shares one allowance:

- Docker's userland proxy (the default for published ports), notably for IPv6 clients reaching a network that only has IPv4;
- rootless Docker;
- Docker Desktop (Windows and macOS).

On a Linux host with rootful Docker, turn the userland proxy off in `/etc/docker/daemon.json`, then restart Docker:

```json
{ "userland-proxy": false }
```

or use host networking (`network_mode: host`; then the compose `ports:` are dropped). With Caddy, the same applies to Caddy's own published ports 80 and 443: Caddy puts the address it sees in `X-Forwarded-For`, so if Docker hid the client from Caddy, the server gets the gateway's address for everyone. Rootless Docker and Docker Desktop have no such switch: use them for a try-out, not for a server on the internet.

The server reads `X-Forwarded-For` only from Caddy's address (`PAPOTE_TRUSTED_PROXIES: 172.30.0.2`); a header sent by anyone else is ignored.

## Notes

- The root filesystem is read-only. `HOME` is `/data/home` (created at start, mode 700) so CLI providers, git and npm can keep their config; `/tmp` is a 512 MB tmpfs (mode 1777, `nosuid,nodev`, not `noexec`, since tools may run helpers they unpack there). The container's logs rotate at 3 files of 10 MB.
- Remote mode refuses to start without TLS, or `PAPOTE_BEHIND_TLS_PROXY=1`, or without `PAPOTE_PUBLIC_ORIGIN`; the container exits with code 64 and says why.
- `PAPOTE_TRUSTED_PROXIES` (comma-separated IPs or ranges such as `172.30.0.0/24`) names the proxies in front. With `PAPOTE_BEHIND_TLS_PROXY=1` it is required: the port then speaks plain HTTP, so the server answers only those peers and drops anyone else who reaches the port. Their `X-Forwarded-For` gives the client's address for rate limiting. Leave it unset without a proxy. The container's own healthcheck is such a dropped peer: the log says once `closed 127.0.0.1: not a trusted proxy`, which is expected.
- Outside Docker the same holds on a loopback address: `papote-server --behind-tls-proxy` needs `--trusted-proxy` (`127.0.0.1` for a proxy on the same machine) and `--public-origin` even with `--listen 127.0.0.1:<port>`, and so does `--tls-cert`. Without the proxy's address every client would be one address, sharing 8 waiting connections and one allowance of failed sign-ins.
- The shell's larger files (over 32 KiB) are sent to at most 128 clients at once, 32 from one address; one more is answered 503, and a client that takes no data for 20 s is dropped. A page load fits well inside; a 503 on a script means that many downloads from your address were under way at that moment (many tabs opened at once, or the shared address of Docker's proxy above).
- The access key travels only in the body of the sign-in request (`POST /papote/session`), from the browser and from the desktop app alike. What it is traded for, the session (12 hours at most), travels in the `Sec-WebSocket-Protocol` request header. A proxy's access log that records request headers would hold sessions in clear: the Caddyfile here has no `log` directive for that reason, and says how to filter the header if you add one. Do the same on any other proxy or load balancer in front, and never log request bodies.
- The server sends `Strict-Transport-Security`, which browsers apply to the host name whatever the port. With an origin such as `https://papote.example.org:7420`, a plain-http site on another port of the same host name stops opening in browsers that visited Papote. Give Papote a host name of its own.
- A TLS-inspecting proxy whose root certificate is installed on your computer (some company networks) can read the access key. Do not sign in through one.
- Do not expose the server over plain HTTP on the internet. For single sign-on (OIDC), put oauth2-proxy in front of the Caddy variant; the access key stays required.
