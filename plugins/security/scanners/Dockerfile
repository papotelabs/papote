# The Security plugin's scanners image: every program its scans run (gitleaks, trufflehog,
# osv-scanner, trivy, semgrep, cargo-audit, node with npm and pnpm, git), in one image, and
# papote-semgrep, which runs semgrep on a copy of the repository (below).
#
# Security builds it on demand, through the Docker plugin, the first time a scan runs in Docker:
# `docker build -t papote-security-scanners:<hash> -` with this file on stdin, so it has no build
# context (no COPY or ADD) and the tag is the hash of this file: changing it rebuilds the image.
#
# There is no entrypoint: the caller runs `<program> <args>` as the command (`gitleaks git ...`,
# `semgrep scan ...`), as the user `scanner`, with the repository mounted read-only at /src.
#
# To bump a program, change its version ARG and its SHA-256 ARG together, the checksum taken from
# the project's own release checksums file. linux/amd64 only.

FROM node:22-bookworm-slim@sha256:bb1bfa8eeb0ecbb463fc52f1b689d147b73f53cc57ab6cf0d22eb27504e27070

# https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_checksums.txt
ARG GITLEAKS_VERSION=8.30.1
ARG GITLEAKS_SHA256=551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb
# https://github.com/trufflesecurity/trufflehog/releases/download/v3.100.1/trufflehog_3.100.1_checksums.txt
ARG TRUFFLEHOG_VERSION=3.100.1
ARG TRUFFLEHOG_SHA256=b2460688116f29ce33f1afe16d14fef3fa3db928e74ba55a6c9fed392c60ad69
# https://github.com/google/osv-scanner/releases/download/v2.7.1/osv-scanner_SHA256SUMS
ARG OSV_VERSION=2.7.1
ARG OSV_SHA256=fb7dab19a8bd9bbe5c3189f09d4b7ee1820c9553a23bac202648a56efd2f6ee8
# https://github.com/aquasecurity/trivy/releases/download/v0.77.0/trivy_0.77.0_checksums.txt
ARG TRIVY_VERSION=0.77.0
ARG TRIVY_SHA256=c9504e6ff8184b91e8e7266c84ad8538f76347f1e5488e07cb083855883cd9a6
# The digest GitHub gives for the release asset cargo-audit-x86_64-unknown-linux-musl-v0.23.0.tgz
ARG CARGO_AUDIT_VERSION=0.23.0
ARG CARGO_AUDIT_SHA256=4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811
ARG SEMGREP_VERSION=1.182.1
ARG PNPM_VERSION=10.34.9
# The registry's `dist.integrity` of pnpm-10.34.9.tgz (sha512), in hex; pnpm has no dependency.
ARG PNPM_SHA512=f49b5a8ea0fdedb44bb3c0c1d6575092a53c2950d95b7ad15df11f17974877a2de3a01c07e934e9b28ce716e51c09a94962c7306d09be2e1e4b18a8c8762fd32

# git for the history scans; python for semgrep; curl and ca-certificates for the downloads below.
# The upgrade brings in Debian security fixes newer than the pinned base's digest.
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get upgrade -y \
 && apt-get install -y --no-install-recommends git ca-certificates curl python3 python3-venv \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /tmp/dl
# Every download is HTTPS only, redirects included: GitHub serves its release assets from another host.
RUN set -eu; \
    gh=https://github.com; \
    curl --proto '=https' --proto-redir '=https' -fsSLo gitleaks.tgz "$gh/gitleaks/gitleaks/releases/download/v${GITLEAKS_VERSION}/gitleaks_${GITLEAKS_VERSION}_linux_x64.tar.gz"; \
    echo "${GITLEAKS_SHA256}  gitleaks.tgz" | sha256sum -c -; \
    tar -xzf gitleaks.tgz gitleaks; \
    curl --proto '=https' --proto-redir '=https' -fsSLo trufflehog.tgz "$gh/trufflesecurity/trufflehog/releases/download/v${TRUFFLEHOG_VERSION}/trufflehog_${TRUFFLEHOG_VERSION}_linux_amd64.tar.gz"; \
    echo "${TRUFFLEHOG_SHA256}  trufflehog.tgz" | sha256sum -c -; \
    tar -xzf trufflehog.tgz trufflehog; \
    curl --proto '=https' --proto-redir '=https' -fsSLo osv-scanner "$gh/google/osv-scanner/releases/download/v${OSV_VERSION}/osv-scanner_linux_amd64"; \
    echo "${OSV_SHA256}  osv-scanner" | sha256sum -c -; \
    curl --proto '=https' --proto-redir '=https' -fsSLo trivy.tgz "$gh/aquasecurity/trivy/releases/download/v${TRIVY_VERSION}/trivy_${TRIVY_VERSION}_Linux-64bit.tar.gz"; \
    echo "${TRIVY_SHA256}  trivy.tgz" | sha256sum -c -; \
    tar -xzf trivy.tgz trivy; \
    curl --proto '=https' --proto-redir '=https' -fsSLo cargo-audit.tgz "$gh/rustsec/rustsec/releases/download/cargo-audit/v${CARGO_AUDIT_VERSION}/cargo-audit-x86_64-unknown-linux-musl-v${CARGO_AUDIT_VERSION}.tgz"; \
    echo "${CARGO_AUDIT_SHA256}  cargo-audit.tgz" | sha256sum -c -; \
    mkdir audit && tar -xzf cargo-audit.tgz -C audit; \
    find audit -type f -name cargo-audit -exec mv {} . \; ; \
    install -m 0755 gitleaks trufflehog osv-scanner trivy cargo-audit /usr/local/bin/; \
# pnpm from its tarball, checked like the others, then installed from the file.
    curl --proto '=https' --proto-redir '=https' -fsSLo pnpm.tgz "https://registry.npmjs.org/pnpm/-/pnpm-${PNPM_VERSION}.tgz"; \
    echo "${PNPM_SHA512}  pnpm.tgz" | sha512sum -c -; \
    npm install -g --ignore-scripts --no-fund --no-audit ./pnpm.tgz; \
    npm cache clean --force; \
    cd / && rm -rf /tmp/dl; \
# Semgrep in its own venv, pinned by version (its dependencies are not hashed yet).
    python3 -m venv /opt/semgrep; \
    /opt/semgrep/bin/pip install --no-cache-dir "semgrep==${SEMGREP_VERSION}"; \
    ln -s /opt/semgrep/bin/semgrep /usr/local/bin/semgrep; \
    apt-get purge -y curl; apt-get autoremove -y; rm -rf /var/lib/apt/lists/*; \
# A user of its own with a writable home: trivy keeps its cache in ~/.cache/trivy and cargo-audit
# its advisory database in ~/.cargo, where a named volume can keep them between runs.
    useradd --create-home --home-dir /home/scanner --shell /usr/sbin/nologin scanner; \
    mkdir -p /home/scanner/.cache/trivy /home/scanner/.cargo /src; \
    chown -R scanner:scanner /home/scanner; \
# The repository mounted at /src belongs to another user, so git refuses it ("dubious ownership"):
# Gitleaks reads /src, TruffleHog clones file:///src, which git checks as /src/.git. In the system
# config, since git clears GIT_CONFIG_* for the upload-pack of a local clone. Never a wildcard.
    git config --system --add safe.directory /src; \
    git config --system --add safe.directory /src/.git

# papote-semgrep: Semgrep on a copy of /src in the container's own disk. Semgrep reads each file many
# times, and through Docker Desktop's share of a Windows folder Papote's repository took 38 to 50
# minutes in place, under 3 with the copy. The copy holds what git lists (tracked files, untracked
# ones it does not ignore, and the project's rules, .semgrep.yml or .semgrep, even when ignored),
# else, when git cannot read /src (a worktree), every file /src shows.
RUN printf '%s\n' \
      '#!/bin/sh' \
      'set -eu' \
      'copy=$(mktemp -d)' \
      'list=$(mktemp)' \
      'if git -C /src rev-parse --is-inside-work-tree >/dev/null 2>&1; then' \
      '  git -C /src ls-files -z --cached --others --exclude-standard > "$list"' \
      '  git -C /src ls-files -z --others --ignored --exclude-standard -- .semgrep.yml .semgrep >> "$list"' \
      '  tar -C /src --null --no-recursion --ignore-failed-read -T "$list" -cf - | tar -C "$copy" -xf -' \
      'else' \
      '  cp -a /src/. "$copy"/' \
      'fi' \
      'rm -f "$list"' \
      'cd "$copy"' \
      'exec semgrep "$@"' \
      > /usr/local/bin/papote-semgrep \
 && chmod 0755 /usr/local/bin/papote-semgrep

ENV HOME=/home/scanner \
    SEMGREP_SEND_METRICS=off \
    SEMGREP_ENABLE_VERSION_CHECK=0 \
    TRIVY_CACHE_DIR=/home/scanner/.cache/trivy

USER scanner
WORKDIR /src
