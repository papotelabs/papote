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

# ---------------------------------------------------------------------------------------------
# Build: on the builder's own platform, cross-compiling to the target's. Emulating arm64 under
# QEMU would compile wasmtime's cranelift for hours; cross-compiling only needs the target's gcc
# (ring and the bundled SQLite are C). Nothing in the tree needs OpenSSL or aws-lc.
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

COPY Cargo.toml Cargo.lock ./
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
# The upgrade brings in Debian security fixes newer than the pinned base's digest.
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get upgrade -y \
 && apt-get install -y --no-install-recommends tini ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --user-group --create-home --home-dir /home/papote papote \
 && mkdir -p /data /opt/papote/plugins /opt/papote/starter \
 && chown papote:papote /data \
 && chmod 700 /data

# The server, the plugin runner and `rtk` (with its Apache-2.0 licence) side by side: the server
# finds each beside its own executable, never on PATH. Without rtk it shows command output raw.
COPY --from=build /out/papote-server /out/papote-plugin-runner /opt/papote/bin/
COPY --from=rtk /out/rtk /out/rtk-LICENSE.txt /opt/papote/bin/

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
token_file="${PAPOTE_TOKEN_FILE:-/run/secrets/papote_token}"
if [ ! -r "$token_file" ]; then
  echo "papote-server: no token: mount a file holding it (32 to 128 lowercase hex characters) at $token_file, or name another with PAPOTE_TOKEN_FILE" >&2
  exit 64
fi
exec /opt/papote/bin/papote-server \
  --data-dir "$PAPOTE_DATA_DIR" \
  --port "$PAPOTE_PORT" \
  --plugins-dir /opt/papote/plugins \
  "$@" < "$token_file"
EOF

# Everything the server keeps is under /data: papote.db and its pre-migration snapshots,
# secrets.json, plugin-data/, plugin-dev/, command runs. A named volume takes the folder's owner
# (papote, uid 10001) and its mode (700: only papote reads it); a bind-mounted folder must be
# writable by that uid. The server makes papote.db and each snapshot 0600, and holds
# /data/papote.lock while it runs: a second server on the same volume refuses to start.
ENV PAPOTE_DATA_DIR=/data \
    PAPOTE_PORT=7420 \
    PATH=/opt/papote/bin:$PATH
VOLUME ["/data"]
EXPOSE 7420

USER papote
WORKDIR /home/papote
STOPSIGNAL SIGTERM
# A TCP connect to the port, closed at once: the server logs a refused WebSocket handshake, not
# a connection that never sends one, so the probe stays out of the log. It says the server
# listens, not that it is ready: the port is bound before the database opens (a long migration
# shows as healthy).
HEALTHCHECK --interval=30s --timeout=3s --start-period=20s --retries=3 \
  CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/$PAPOTE_PORT"]
ENTRYPOINT ["/usr/bin/tini", "--", "/opt/papote/bin/papote-entrypoint"]
