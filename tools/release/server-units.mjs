// What `server-setup` puts on the release server, as text: the systemd service and timer of the
// timestamp job, and the shell scripts run over ssh. Pure functions of their arguments, so they
// are tested without a server (server-setup.test.mjs).
//
// On the server:
//   /usr/local/bin/papote-publish             built there from the checkout's sources
//   ~/papote-publish-build/{src,target}       the sources sent and cargo's build folder (the login user's)
//   user and group papote-release             a system user owning nothing; the login user joins the group
//   /etc/papote-release/tuf-timestamp.der     the timestamp key, 0600 papote-release, folder 0700
//   <remote>/metadata                         group papote-release, setgid, group-writable
//   /etc/systemd/system/papote-timestamp.{service,timer}

import { fail } from "../release-common/common.mjs";

/** The job's system user and group. */
export const JOB_USER = "papote-release";
/** The folder holding the key on the server, readable by the job's user only. */
export const KEY_DIR = "/etc/papote-release";
/** The timestamp key on the server. */
export const KEY_PATH = `${KEY_DIR}/tuf-timestamp.der`;
/** Where papote-publish is installed on the server. */
export const BIN = "/usr/local/bin/papote-publish";
/** The systemd units' name. */
export const UNIT = "papote-timestamp";
/** The build folder, under the login user's home. */
export const BUILD_DIR = "$HOME/papote-publish-build";
/** The Debian packages the build needs (aws-lc-sys and ring compile C; rustup is fetched with curl). */
export const PACKAGES = ["build-essential", "cmake", "pkg-config", "curl", "ca-certificates"];

/** Refuses a toolchain that is not a plain Rust version (it is pasted into a script). @param {string} t */
function checkToolchain(t) {
  if (!/^\d+\.\d+(\.\d+)?$/.test(t)) fail(`the Rust toolchain ${JSON.stringify(t)} is not a version like 1.88`);
  return t;
}

/**
 * The job: re-signs timestamp.json under an flock on the metadata folder (the lock `upload`
 * takes before moving metadata, so neither overwrites the other's timestamp), as the job's user,
 * with write access to that folder only and no network.
 * @param {string} remoteDir
 */
export function serviceUnit(remoteDir) {
  return `[Unit]
Description=Re-sign the Papote release repository's timestamp (tools/release/README.md)
ConditionPathExists=${KEY_PATH}

[Service]
Type=oneshot
User=${JOB_USER}
Group=${JOB_USER}
UMask=0002
ExecStart=/usr/bin/flock ${remoteDir}/metadata ${BIN} --repo ${remoteDir} refresh --only timestamp --key ${KEY_PATH}
NoNewPrivileges=yes
ProtectSystem=strict
ReadWritePaths=${remoteDir}/metadata
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
PrivateNetwork=yes
PrivateIPC=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
ProtectProc=invisible
RestrictAddressFamilies=AF_UNIX
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
RemoveIPC=yes
CapabilityBoundingSet=
AmbientCapabilities=
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallFilter=~@privileged
SystemCallErrorNumber=EPERM
`;
}

/** Daily, at a random time in the first hour, and at boot when a run was missed. */
export function timerUnit() {
  return `[Unit]
Description=Re-sign the Papote release repository's timestamp daily

[Timer]
OnCalendar=daily
RandomizedDelaySec=1h
Persistent=true

[Install]
WantedBy=timers.target
`;
}

/**
 * Step 1, as the login user (sudo where needed): the build packages, the job's user and group
 * (the login user joins it, so `upload` can give metadata files that group), the key's folder,
 * the metadata folder made group-writable and setgid, and rustup with `toolchain`.
 * @param {string} remoteDir @param {string} toolchain
 */
export function prepareScript(remoteDir, toolchain) {
  checkToolchain(toolchain);
  return [
    "set -eu",
    `D='${remoteDir}'`,
    `U='${JOB_USER}'`,
    'M="$D/metadata"',
    'test -d "$M" || { echo "server-setup: no $M on the server: run release.mjs upload first" >&2; exit 3; }',
    'command -v systemctl >/dev/null || { echo "server-setup: no systemd on the server" >&2; exit 3; }',
    'need=""',
    `for p in ${PACKAGES.join(" ")}; do dpkg -s "$p" >/dev/null 2>&1 || need="$need $p"; done`,
    'if [ -n "$need" ]; then echo "Installing$need"; sudo apt-get update -q </dev/null; sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends $need </dev/null; fi',
    'getent group "$U" >/dev/null || sudo groupadd --system "$U"',
    'id -u "$U" >/dev/null 2>&1 || sudo useradd --system --gid "$U" --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin "$U"',
    'sudo usermod -aG "$U" "$(id -un)"',
    `sudo install -d -m 0700 -o "$U" -g "$U" '${KEY_DIR}'`,
    'sudo chgrp -R "$U" "$M"',
    'sudo find "$M" -type d -exec chmod g+rwxs,a+rx {} +',
    'sudo find "$M" -type f -exec chmod g+rw,a+r {} +',
    'echo "User $U, $M group-writable by $U, the key folder ready."',
    'R="$HOME/.cargo/bin/rustup"',
    // Downloaded to a file first: in `curl | sh -s </dev/null` the redirect replaces the pipe, so
    // sh reads an empty script and exits 0 without installing anything.
    'if [ ! -x "$R" ]; then',
    '  I="$(mktemp)"',
    "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o \"$I\"",
    '  sh "$I" -y -q --profile minimal --default-toolchain none --no-modify-path </dev/null',
    '  rm -f "$I"',
    "fi",
    'test -x "$R" || { echo "server-setup: rustup did not install to $R" >&2; exit 3; }',
    `"$R" toolchain install '${toolchain}' --profile minimal </dev/null`,
  ].join("\n");
}

/** Step 2: the sources' tar on stdin replaces the build folder's `src/` (the target folder stays, so a re-run builds incrementally). */
export function sourcesScript() {
  return [
    "set -eu",
    `B="${BUILD_DIR}"`,
    'rm -rf "$B/src"',
    'mkdir -p "$B/src"',
    'tar -xf - -C "$B/src" --warning=no-timestamp',
  ].join("\n");
}

/**
 * Step 3: builds papote-publish with `toolchain` and the checkout's Cargo.lock, installs it
 * with a rename (a job running meanwhile keeps the old binary), prints its version.
 * @param {string} toolchain
 */
export function buildScript(toolchain) {
  checkToolchain(toolchain);
  return [
    "set -eu",
    `B="${BUILD_DIR}"`,
    'export PATH="$HOME/.cargo/bin:$PATH"',
    'cd "$B/src"',
    `cargo +'${toolchain}' build --locked --release -p papote-artifacts --bin papote-publish --target-dir "$B/target" </dev/null`,
    `sudo install -m 0755 -o root -g root "$B/target/release/papote-publish" '${BIN}.new'`,
    `sudo mv -f '${BIN}.new' '${BIN}'`,
    `echo "Installed $('${BIN}' --version) at ${BIN}"`,
  ].join("\n");
}

/**
 * Step 4: the key on stdin, written by the job's user straight into its 0700 folder under
 * umask 077 (no copy anywhere else), checked to be `length` bytes, then renamed into place.
 * @param {number} length The key file's size.
 */
export function keyScript(length) {
  if (!Number.isInteger(length) || length <= 0 || length > 16384) fail(`a key of ${length} bytes`);
  const tmp = `${KEY_DIR}/.tuf-timestamp.der.new`;
  return [
    "set -eu",
    `sudo -u '${JOB_USER}' sh -c "umask 077; cat > '${tmp}'"`,
    `n=$(sudo stat -c %s '${tmp}')`,
    `if [ "$n" != '${length}' ]; then sudo rm -f '${tmp}'; echo "server-setup: the key arrived with $n bytes, not ${length}" >&2; exit 1; fi`,
    `sudo chmod 0600 '${tmp}'`,
    `sudo mv -f '${tmp}' '${KEY_PATH}'`,
    `echo "The timestamp key is at ${KEY_PATH} (0600 ${JOB_USER})."`,
  ].join("\n");
}

/** A heredoc writing `text` to `file` with sudo. @param {string} file @param {string} text */
function writeFile(file, text) {
  if (text.includes("\nPAPOTE_UNIT\n")) fail("a unit holds the heredoc's end marker");
  return `sudo tee '${file}' >/dev/null <<'PAPOTE_UNIT'\n${text}PAPOTE_UNIT`;
}

/**
 * Step 5: installs the units, enables the timer, runs the job once and prints its journal and
 * the timer's next run. Exits with the job's status.
 * @param {string} remoteDir
 */
export function unitsScript(remoteDir) {
  return [
    "set -eu",
    `sudo test -f '${KEY_PATH}' || { echo "server-setup: no key at ${KEY_PATH}: run server-setup without --keep-key" >&2; exit 3; }`,
    writeFile(`/etc/systemd/system/${UNIT}.service`, serviceUnit(remoteDir)),
    writeFile(`/etc/systemd/system/${UNIT}.timer`, timerUnit()),
    "sudo systemctl daemon-reload",
    `sudo systemctl enable --now ${UNIT}.timer`,
    "start=$(date +%s)",
    `echo "Running ${UNIT}.service once:"`,
    "code=0",
    `sudo systemctl start ${UNIT}.service || code=$?`,
    `sudo journalctl -u ${UNIT}.service --since "@$start" --no-pager -o short-iso`,
    `systemctl list-timers ${UNIT}.timer --no-pager`,
    'exit "$code"',
  ].join("\n");
}
