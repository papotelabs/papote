# syntax=docker/dockerfile:1.7
#
# The papote-server image of a hosted backend (wiki: Updates and distribution › Hosted server
# updates). One multi-platform image, linux/amd64 and linux/arm64, built with buildx from the
# repository's root (the context is narrowed by .dockerignore):
#
#   docker buildx build --platform linux/amd64,linux/arm64 \
#     --build-arg VERSION=<v> --build-arg REVISION=$(git rev-parse HEAD) \
#     -t ghcr.io/papotelabs/papote-server:<v> -t ghcr.io/papotelabs/papote-server:<channel> --push .
#
# The operator deploys by digest, recorded in TUF by `papote-publish add-image`; the image is
# not signed otherwise. It carries the `rtk` pinned in tools/rtk/pin.json.

# Base images pinned by the digest of their multi-platform index (the tag is informational:
# Docker pulls by the digest), so a rebuild never picks up a re-pushed tag. Bump both together:
#   docker buildx imagetools inspect rust:<version>-bookworm   (the "Digest:" line)
#   docker buildx imagetools inspect debian:bookworm-slim
# Digests read 2026-11-22.
ARG RUST_IMAGE=rust:1.90-bookworm@sha256:3914072ca0c3b8aad871db9169a651ccfce30cf58303e5d6f2db16d1d8a7e58f
ARG RUNTIME_IMAGE=debian:bookworm-slim@sha256:734a72b3d6142a71993b4bc580ca01d8ca687f77a2c422d96a961d3376b179bc
# The shell's build stage (node 22: engines.node >= 22.6). Digest read 2026-12-22:
#   docker buildx imagetools inspect node:22-bookworm-slim
ARG NODE_IMAGE=node:22-bookworm-slim@sha256:c88745c2d38bc82ba20d2bdfdb18423b1d2b8968dbcfc6dbae140044ed14b31e

# ---------------------------------------------------------------------------------------------
# Build: on the builder's own platform, cross-compiling to the target's. Emulating arm64 under
# QEMU would compile wasmtime's cranelift for hours; cross-compiling only needs the target's gcc:
# the C in the tree is aws-lc (aws-lc-sys, which rustls and tough bring in through aws-lc-rs),
# ring and the bundled SQLite, each compiled by its crate's own build script with the CC_<target>
# set below. Nothing in the tree needs OpenSSL.
FROM --platform=$BUILDPLATFORM ${RUST_IMAGE} AS build
ARG TARGETARCH
WORKDIR /src

RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) gnu=x86_64; deb=x86-64 ;; \
      arm64) gnu=aarch64; deb=aarch64 ;; \
      *) echo "unsupported TARGETARCH $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    # The native gcc already provides <arch>-linux-gnu-gcc; another arch needs its cross gcc.
    if [ "$(uname -m)" != "$gnu" ]; then \
      apt-get update; \
      apt-get install -y --no-install-recommends "gcc-$deb-linux-gnu" "libc6-dev-$TARGETARCH-cross"; \
      rm -rf /var/lib/apt/lists/*; \
    fi; \
    rustup target add "$gnu-unknown-linux-gnu"; \
    echo "$gnu-unknown-linux-gnu" > /rust-target

# Linkers and C compilers per target; only the one of the target being built is used.
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
    AR_x86_64_unknown_linux_gnu=x86_64-linux-gnu-ar \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar

# catalogue-root.json: the release repository's 1.root.json, put at the context's root before the
# build. The server then trusts the Papote catalogue (the Marketplace's plugins); without the file
# the build goes on and the Marketplace says "not configured". The pattern makes it optional.
COPY Cargo.toml Cargo.lock catalogue-root.jso[n] ./
COPY crates ./crates
# Compiled into papote-core (include_str!, crates/papote-core/src/housekeeping.rs): the pages
# of its `workspaces` guide. Without them the build fails.
COPY docs/use-cases ./docs/use-cases

# The registry and the target folder are BuildKit caches (one target per arch), so a rebuild
# compiles only what changed; the binaries are copied out of the cache, which the image never
# holds. The plugin runner is required beside the server: wasm plugins start through it.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,id=papote-server-target-${TARGETARCH} \
    set -eu; \
    target="$(cat /rust-target)"; \
    if [ -s catalogue-root.json ]; then export PAPOTE_CATALOGUE_ROOT=/src/catalogue-root.json; fi; \
    cargo build --release --locked --target "$target" -p papote-server -p papote-plugin-runner; \
    mkdir -p /out; \
    cp "target/$target/release/papote-server" "target/$target/release/papote-plugin-runner" /out/

# ---------------------------------------------------------------------------------------------
# rtk: the pinned release asset of the TARGET architecture (not the builder's), checked against
# the SHA-256 in tools/rtk/pin.json, the one place the version and the hashes are written: a
# version bump is an edit of that file alone. The musl builds are static, so they run on the
# runtime image whatever its libc. Same pin as the desktop release (tools/rtk/fetch.mjs).
FROM --platform=$BUILDPLATFORM ${RUNTIME_IMAGE} AS rtk
ARG TARGETARCH
COPY tools/rtk/pin.json /pin.json
RUN set -eu; \
    apt-get update; \
    apt-get install -y --no-install-recommends ca-certificates curl jq; \
    case "$TARGETARCH" in \
      amd64) key=linux-x64 ;; \
      arm64) key=linux-arm64 ;; \
      *) echo "unsupported TARGETARCH $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    file="$(jq -er --arg k "$key" '.assets[$k].file' /pin.json)"; \
    sha="$(jq -er --arg k "$key" '.assets[$k].sha256' /pin.json)"; \
    base="$(jq -er .release /pin.json)"; \
    curl --fail --silent --show-error --location --proto =https --tlsv1.2 -o "/tmp/$file" "$base$file"; \
    echo "$sha  /tmp/$file" | sha256sum --check --strict -; \
    mkdir /tmp/x /out; \
    tar -xzf "/tmp/$file" -C /tmp/x; \
    install -m 755 "$(find /tmp/x -type f -name rtk | head -n 1)" /out/rtk; \
    install -m 644 "$(find /tmp/x -type f -name LICENSE | head -n 1)" /out/rtk-LICENSE.txt

# ---------------------------------------------------------------------------------------------
# The shell (SolidJS) built for the browser: static files, so one build serves every platform.
# The pnpm workspace is installed as the lockfile says (the manifests of every member are in the
# context; only the shell's dependencies are fetched). The shell reads ../bindings, the plugin
# contract's sources (packages/plugin/src) and crates/papote-core/src/places.json. `vite build`
# alone: the typecheck and the tests are CI's job.
FROM --platform=$BUILDPLATFORM ${NODE_IMAGE} AS shell
WORKDIR /src
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY packages ./packages
COPY plugins ./plugins
COPY shell ./shell
COPY bindings ./bindings
COPY crates/papote-core/src/places.json ./crates/papote-core/src/places.json
RUN --mount=type=cache,target=/root/.local/share/pnpm/store \
    set -eu; \
    corepack enable; \
    pnpm install --frozen-lockfile --filter papote-shell...; \
    pnpm --filter papote-shell exec vite build

# ---------------------------------------------------------------------------------------------
# Runtime.
FROM ${RUNTIME_IMAGE} AS runtime
ARG VERSION=dev
ARG REVISION=unknown

LABEL org.opencontainers.image.title="papote-server" \
      org.opencontainers.image.description="Papote's backend for a hosted box: one WebSocket speaking JSON-RPC." \
      org.opencontainers.image.source="https://github.com/papotelabs/papote" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}"

# tini is PID 1: the server starts plugin runners and command tools in process groups of their
# own, and what they leave orphaned is re-parented to PID 1, which must reap it. It forwards
# SIGTERM to the server, which stops gracefully within 8 s (inside `docker stop`'s 10 s).
# ca-certificates: for the programs run in the box (the server's own TLS carries its roots).
# git and openssh-client: agents and the Git plugin clone, commit and push with them.
# The upgrade brings in Debian security fixes newer than the pinned base's digest.
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get upgrade -y \
 && apt-get install -y --no-install-recommends tini ca-certificates git openssh-client \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --user-group --create-home --home-dir /home/papote papote \
 && mkdir -p /data /opt/papote/plugins /opt/papote/starter \
 && chown papote:papote /data \
 && chmod 700 /data

# The server, the plugin runner and `rtk` (with its Apache-2.0 licence) side by side: the server
# finds each beside its own executable, never on PATH. Without rtk it shows command output raw.
COPY --from=build /out/papote-server /out/papote-plugin-runner /opt/papote/bin/
COPY --from=rtk /out/rtk /out/rtk-LICENSE.txt /opt/papote/bin/

# The built shell, served over HTTP(S) on the server's port (--shell-dir): read-only, root-owned.
COPY --from=shell /src/shell/dist /opt/papote/shell

# Core bundled plugins, read-only, outside the volume; they update with the image. EMPTY TODAY:
# the desktop release bundles no plugin folder either (the core parts, Activity and Usage, are
# built into the server). A core plugin, once named, is built in a stage of its own and copied
# here as /opt/papote/plugins/<id>/plugin.json and its files.
#
# /opt/papote/starter: RESERVED for the starter set's offline export (wiki: Plugins in a box).
# Not built: no export format exists and the server has no built-in offline source to read it.

# The token: the server reads it from the first line of standard input (never an argument or an
# environment variable). It is given as a file, a Docker or Compose secret by default.
COPY --chmod=755 <<'EOF' /opt/papote/bin/papote-entrypoint
#!/bin/sh
set -eu
fail() { echo "papote-server: $1" >&2; exit 64; }
# A bind-mounted secret keeps its host owner and mode: a 0600 file owned by another uid exists
# but cannot be read by uid 10001. Say so, with the fix.
unreadable() {
  if [ -e "$1" ]; then
    fail "$2 $1 exists but is not readable by uid $(id -u): on the host run chown $(id -u):$(id -g) <file> && chmod 400 <file> (see deploy/remote/README.md)"
  fi
  fail "$3"
}
token_file="${PAPOTE_TOKEN_FILE:-/run/secrets/papote_token}"
if [ ! -r "$token_file" ]; then
  unreadable "$token_file" "the token file" "no token: mount a file holding it (32 to 128 lowercase hex characters) at $token_file, or name another with PAPOTE_TOKEN_FILE"
fi

# The home of the server and of what it runs (CLI providers, git, npm): the root filesystem is
# read-only, so it lives in the data volume.
HOME="${HOME:-/data/home}"
export HOME
mkdir -p "$HOME" || fail "cannot create HOME $HOME: is /data writable by uid $(id -u)?"
chmod 700 "$HOME" || fail "cannot set mode 700 on HOME $HOME"

# Remote mode: the server listens on every interface, serves the shell, and wants the address
# people open (PAPOTE_PUBLIC_ORIGIN, e.g. https://papote.example.org) and TLS.
[ -n "${PAPOTE_PUBLIC_ORIGIN:-}" ] || fail "PAPOTE_PUBLIC_ORIGIN is not set: give the address people open, such as https://papote.example.org (or https://papote.example.org:7420)"

set -- --listen "0.0.0.0:${PAPOTE_PORT}" --shell-dir /opt/papote/shell \
  --public-origin "$PAPOTE_PUBLIC_ORIGIN" "$@"

# TLS: the files named by PAPOTE_TLS_CERT and PAPOTE_TLS_KEY, else the default secrets when both
# exist. Without TLS, only PAPOTE_BEHIND_TLS_PROXY=1 (a proxy in front terminates it) is accepted.
cert="${PAPOTE_TLS_CERT:-}"
key="${PAPOTE_TLS_KEY:-}"
if [ -z "$cert" ] && [ -z "$key" ] && [ -e /run/secrets/papote_tls_cert ] && [ -e /run/secrets/papote_tls_key ]; then
  cert=/run/secrets/papote_tls_cert
  key=/run/secrets/papote_tls_key
fi
if [ -n "$cert" ] || [ -n "$key" ]; then
  [ -n "$cert" ] && [ -n "$key" ] || fail "PAPOTE_TLS_CERT and PAPOTE_TLS_KEY go together: set both, or neither"
  [ -r "$cert" ] || unreadable "$cert" "the TLS certificate" "TLS certificate not readable: $cert"
  [ -r "$key" ] || unreadable "$key" "the TLS private key" "TLS private key not readable: $key"
  set -- --tls-cert "$cert" --tls-key "$key" "$@"
elif [ "${PAPOTE_BEHIND_TLS_PROXY:-}" = 1 ]; then
  # The port then speaks plain HTTP: only the proxy may reach it, so the proxy must be named.
  [ -n "${PAPOTE_TRUSTED_PROXIES:-}" ] || fail "PAPOTE_BEHIND_TLS_PROXY=1 needs PAPOTE_TRUSTED_PROXIES: the proxy's address or range (such as 172.30.0.2 or 172.30.0.0/24), the only peer the server then answers"
  set -- --behind-tls-proxy "$@"
else
  fail "no TLS: mount a certificate and key (PAPOTE_TLS_CERT and PAPOTE_TLS_KEY, default /run/secrets/papote_tls_cert and papote_tls_key), or set PAPOTE_BEHIND_TLS_PROXY=1 when a TLS proxy in front terminates it"
fi

# PAPOTE_TRUSTED_PROXIES: comma-separated IPs or ranges (10.0.0.0/8) whose X-Forwarded-For is
# read; behind a TLS proxy they are also the only peers the server answers.
if [ -n "${PAPOTE_TRUSTED_PROXIES:-}" ]; then
  old_ifs=$IFS
  IFS=,
  set -f
  for proxy in $PAPOTE_TRUSTED_PROXIES; do
    proxy="$(printf '%s' "$proxy" | tr -d '[:space:]')"
    [ -z "$proxy" ] || set -- --trusted-proxy "$proxy" "$@"
  done
  set +f
  IFS=$old_ifs
fi

# The remote backend is experimental and off by default; this image exists only for remote use.
exec /opt/papote/bin/papote-server \
  --experimental remote-backend \
  --data-dir "$PAPOTE_DATA_DIR" \
  --plugins-dir /opt/papote/plugins \
  "$@" < "$token_file"
EOF

# Everything the server keeps is under /data: papote.db and its pre-migration snapshots,
# secrets.json, plugin-data/, plugin-dev/, command runs. A named volume takes the folder's owner
# (papote, uid 10001) and its mode (700: only papote reads it); a bind-mounted folder must be
# writable by that uid. The server makes papote.db and each snapshot 0600, and holds
# /data/papote.lock while it runs: a second server on the same volume refuses to start.
ENV HOME=/data/home \
    PAPOTE_DATA_DIR=/data \
    PAPOTE_PORT=7420 \
    PATH=/opt/papote/bin:$PATH
VOLUME ["/data"]
EXPOSE 7420

USER papote
WORKDIR /home/papote
STOPSIGNAL SIGTERM
# A TCP connect to the port, closed at once: the server logs a refused WebSocket handshake, not
# a connection that never sends one, so the probe stays out of the log. Behind a TLS proxy
# (PAPOTE_BEHIND_TLS_PROXY=1) the server closes it at accept, as any peer that is not the proxy,
# and says so once for this machine's own address, not every 30 s. It says the server listens,
# not that it is ready: the port is bound before the database opens (a long migration shows as
# healthy).
HEALTHCHECK --interval=30s --timeout=3s --start-period=20s --retries=3 \
  CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/$PAPOTE_PORT"]
ENTRYPOINT ["/usr/bin/tini", "--", "/opt/papote/bin/papote-entrypoint"]
