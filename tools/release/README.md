# Production release

Builds, signs, publishes and uploads a Papote release to the release repository served at
`https://papotelabs.com/releases` and `https://51.79.72.130/releases` (one folder,
`/var/www/releases` on the release server, served by Caddy). The design is
`.papote/wiki/backend/updates-and-distribution.md` (Artifact server, Publishing, Papote updates, Keys:
rotation and loss). `tools/release-test/` is the same path on `localhost`, with test keys.

**You run this, in your own terminal. Never an agent:** it uses the private keys and the update
key's password. The script takes keys **by path** and passes the paths to `papote-publish` and the
Tauri CLI. It never opens, prints or copies a private key, and it never prints or writes the
password: the password reaches the Tauri CLI only through its environment. The one exception is
`server-setup`, which reads the timestamp key to check its role and sends it to the server over ssh.

```text
node tools/release/release.mjs init                    the repository, with the four role keys
node tools/release/release.mjs build                   the signed installer and the 16 plugins
node tools/release/release.mjs publish [--notes-file F] [--version V] [--channel stable|beta] [--offline]
node tools/release/release.mjs upload                  mirror to the server, then read it back
node tools/release/release.mjs refresh [--only snapshot|timestamp] [--no-upload] [--offline]
node tools/release/release.mjs status [--remote]       versions and expiry dates of the metadata
node tools/release/release.mjs server-setup [--keep-key]  the server's daily timestamp job (below)
```

Every command also takes `--keys <dir>`. Each one refuses clearly when an earlier step is missing,
and each can be run again: `init` refuses an existing repository, `publish` skips what is already
published, `upload` sends only what differs.

## Where things are

| What | Default | Override |
|---|---|---|
| Keys folder | none: the commands that sign refuse without one | `--keys <dir>` or `PAPOTE_RELEASE_KEYS` |
| Update key (minisign) | `<keys>\papote-update.key`, `.pub` beside it | `TAURI_SIGNING_PRIVATE_KEY` (a **path**), `PAPOTE_UPDATE_PUBKEY` |
| TUF keys, one per role | `<keys>\tuf-root.der`, `tuf-targets.der`, `tuf-snapshot.der`, `tuf-timestamp.der` | `PAPOTE_TUF_ROOT_KEY`, `…_TARGETS_KEY`, `…_SNAPSHOT_KEY`, `…_TIMESTAMP_KEY` |
| Update key's password | asked, hidden | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` |
| Release folder | `%LOCALAPPDATA%\papote-release\` | `PAPOTE_RELEASE_DIR` |
| … the repository | `repo\` (the master copy of what the server serves) | |
| … signed installers | `installers\Papote_<v>_x64-setup.exe` and `.sig` | |
| … plugin packages | `plugins\<papote version>\<id>-<version>.zip` (the 16 the build carried) | |
| … build records | `installers\build-<v>.json`: the commit built, when, and the sha256 of the installer, its `.sig` and each package | |
| Server | no host: `upload` and `server-setup` refuse without one; folder `/var/www/releases` | `PAPOTE_RELEASE_SSH` (an ssh host, `<host>` below), `PAPOTE_RELEASE_REMOTE_DIR` |
| Release addresses | `crates/release-repositories.json`; the feed uses the first | edit that file (it is compiled in) |

A key inside the checkout or the repository is refused. `papote-publish` is built by cargo in
`..\papote-target\release` the first time (a few minutes); `PAPOTE_PUBLISH=<exe>` names another one.

**Never set `PAPOTE_RELEASE_URL`** for a production build: it replaces the list of
`crates/release-repositories.json` with its one address. `build` refuses it. It also refuses
`CARGO_TARGET_DIR`, because the installer takes `papote-server.exe` from `..\papote-target\release`.

## One-time setup

1. **Keys.** These are made once, outside the checkout, and backed up offline in two places (wiki:
   Keys: rotation and loss). Write down who holds the root key. In PowerShell:

   ```powershell
   $keys = "<a folder outside the checkout>"
   New-Item -ItemType Directory -Force $keys
   pnpm --dir shell tauri signer generate -w "$keys\papote-update.key"
   foreach ($r in "root","targets","snapshot","timestamp") {
     openssl genpkey -algorithm ed25519 -outform DER -out "$keys\tuf-$r.der" }
   ```

   `signer generate` asks for a password. Git Bash cannot answer that prompt: use PowerShell.
2. **The public update key** is the `.pub` contents in `crates/papote-app/tauri.conf.json`
   (`plugins.updater.pubkey`). Commit it. `build` refuses a `.pub` that differs from it.
3. **Build tools**: `pnpm install --frozen-lockfile` at the root (`build` runs it again first),
   Rust with the `wasm32-wasip2` target (for the plugins), Node 22, and cargo-about for the
   third-party notices (`cargo install cargo-about --locked --version 0.9.3 --features cli`;
   `build` refuses to start without it). `cargo`, `pnpm` and `git`
   must be on `PATH`: the scripts look for them there only, never in the checkout.
4. **The server**: Caddy serves `/var/www/releases` at both addresses; the user `ssh <host>` logs in
   as can write that folder; `ssh <host> true` works from Git Bash without a question.
5. **The repository**, once:

   ```bash
   node tools/release/release.mjs init
   ```

   This makes `repo\` signed by the four role keys. The build embeds its `metadata/1.root.json`, so
   `init` must run before the first `build`. A second `init` would make a new root that installed
   Papotes do not trust, so it is refused once the folder holds anything.

## A release in one command: `tools/release/release.sh`

Use `tools/release/release.sh` for every release. It runs steps 2 to 5 below in one go, and works
from any folder.

1. Set the version in `Cargo.toml`, bump the plugins with it, and commit both (step 1 below).
2. Write the notes in `%LOCALAPPDATA%\papote-release\notes-<version>.md` (`PAPOTE_RELEASE_DIR`
   moves that folder).
3. In Git Bash:

   ```bash
   tools/release/release.sh                 # build, publish, upload, status --remote
   tools/release/release.sh --server-setup  # the same, then server-setup (after crates/papote-artifacts changes)
   tools/release/release.sh --skip-build    # publish and upload an installer already built
   ```

Before anything starts, it checks that the notes file exists and that the checkout has no
uncommitted change and no untracked file (`git status --porcelain`; ignored files do not count),
then asks you to confirm the version. A release is always a commit: commit or remove anything
else first. It asks for the update key's password once,
hidden, keeps it in its own environment for the build only and clears it afterwards. It stops at
the first step that fails. Every step can be run again, so fix the cause and run it again, with
`--skip-build` when the build itself succeeded.

The steps it runs are described below, for a release run by hand or a failure to understand.

## A release, step by step (Git Bash)

1. **Version.** Set `version` under `[workspace.package]` in `Cargo.toml` (0.1.0 for the first
   release), and commit everything: `build` refuses a checkout with any uncommitted change or
   untracked file. **Bump the plugins in the same commit**: every plugin whose package will differ from
   the published one needs a higher patch version, in `plugin.json`, `package.json` and
   `backend/Cargo.toml` (then its `backend/Cargo.lock`), and a line in its `CHANGELOG.md` if it
   has one. Almost every Papote release changes them: their `Cargo.lock` follows the workspace
   version through `papote-plugin-sdk`, so a Papote bump alone rebuilds them with different bytes.
   A published version is immutable: `publish` skips it, and warns when the bytes differ, so a
   plugin left unbumped keeps its old package and its new build is not published until a release
   that bumps it.
2. **Build** (15 to 30 minutes from cold):

   ```bash
   winpty node tools/release/release.mjs build
   ```

   `winpty` gives Node a console for the hidden password prompt. Without it, Git Bash's terminal is
   not a TTY, and the script refuses and says so. Another way that needs no winpty is to set the
   variable for the session and clear it afterwards:

   ```bash
   read -rsp 'Update key password: ' TAURI_SIGNING_PRIVATE_KEY_PASSWORD; echo; export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
   node tools/release/release.mjs build
   unset TAURI_SIGNING_PRIVATE_KEY_PASSWORD
   ```

   Before compiling, `build` checks that the checkout is clean (no uncommitted change, no
   untracked file) and takes `HEAD`'s commit, that `init` ran, that all five keys exist, and that
   the `.pub` is the pubkey in `tauri.conf.json`. It also signs a throwaway file with the update key
   and your password and verifies the signature against that pubkey, so a wrong password fails now,
   not after the build.

   It then runs its own steps rather than `tauri.conf.json`'s `beforeBuildCommand`, so that no
   compiler, crate build script, npm dev dependency or Vite plugin runs with a key, a key's path or
   the password in its environment. Each step's environment is the build's own with every
   `TAURI_SIGNING_*`, `PAPOTE_TUF_*`, `PAPOTE_RELEASE_KEYS`, `PAPOTE_UPDATE_PUBKEY`,
   `PAPOTE_RELEASE_URL` and `PAPOTE_BUNDLE_REQUIRE_KEYS` removed, plus what the step needs:

   | Step | Gets |
   |---|---|
   | `pnpm install --frozen-lockfile` | no key |
   | `cargo build --release --locked -p papote-server -p papote-plugin-runner`, then `-p papote-artifacts --bin papote-publish` | no key; `PAPOTE_CATALOGUE_ROOT=<repo>\metadata\1.root.json` (embedded in `papote-server` as the Papote catalogue's trust anchor) |
   | `node tools/rtk/fetch.mjs release` | no key |
   | `node tools/notices/build.mjs app`: `THIRD-PARTY-NOTICES.txt` in `..papote-targetelease`, which the installer puts beside the app | no key |
   | `node tools/release-plugins/build.mjs --build-only`: the 16 plugins, each backend `cargo build --locked` against its own `Cargo.lock` (`PAPOTE_CARGO_LOCKED=1`) | no key |
   | `pnpm --dir shell build` | no key |
   | `node tools/release-plugins/build.mjs --skip-build --require-keys --publish <the papote-publish just built>`: packs and signs the export; compiles nothing | the four `PAPOTE_TUF_<ROLE>_KEY` paths only |
   | `tauri build --no-bundle --config {"build":{"beforeBuildCommand":null}} -- --locked`: compiles papote-app | no key |
   | `tauri bundle --config {"build":{"beforeBuildCommand":null}}`: the NSIS installer and its `.sig` | `TAURI_SIGNING_PRIVATE_KEY` (the path) and its password only |

   With the TUF keys, the built-in plugins are signed with the production keys, never the dev key.
   Before the bundling it checks again that the checkout is clean and still at the same commit.
   After it, it checks the following:
   - `..\papote-target\release\builtin-plugins` holds exactly the 16 plugins of
     `tools/release-plugins/plugins.json`, with no `demo` or `dice-faces` (`bundle.mjs`).
   - That export's root names the repository's keys, which is what gives its plugins the Papote badge.
   - `papote-server.exe` embeds the root, and neither exe names the release test's `https://localhost:8443`.
   - The installer's `.sig` verifies against the pubkey and names the version.

   Only then does it copy the installer and `.sig` to `installers\` and the 16 packages to
   `plugins\<version>\`, and write `installers\build-<version>.json`: the commit built and the
   sha256 of each of those files.
3. **Release notes** in a file outside the checkout, e.g. `notes-0.1.0.md` in the release folder
   (an untracked file inside the checkout stops `build` and `release.sh`).
4. **Publish** to the local repository:

   ```bash
   node tools/release/release.mjs publish --notes-file /c/path/notes-0.1.0.md
   ```

   This runs `add-release` (channel `stable`) with the targets, snapshot and timestamp keys, then
   `add-plugin` for each of the 16 packages, then
   `feed --base-url https://papotelabs.com/releases`. The app rewrites installer URLs onto
   whichever mirror served the feed. Without `--notes-file` the notes are "Papote <v>.".
5. **Upload**, then confirm:

   ```bash
   node tools/release/release.mjs upload
   node tools/release/release.mjs status --remote
   ```

6. **Try it**: install the new version on a test machine, or check from an older install with
   Settings › General › Check now.

## How `upload` works

1. **The server's newer timestamp is adopted first.** The server's job re-signs `timestamp.json`
   and raises its version. Pushing the PC's older copy over it would look like a rollback, and
   clients refuse rollbacks. So `upload`, `publish` and `refresh` first read
   `https://papotelabs.com/releases/metadata/timestamp.json`. When it is newer, carries a valid
   Ed25519 signature by the timestamp key the local repository's newest root lists, and names
   exactly the local snapshot (its version and its sha256), it replaces the local copy, and the next
   signing continues from it. When its signature does not verify, it gives no sha256 of the
   snapshot, or it names another snapshot, the command refuses: either someone other than the job
   wrote it, or the server has metadata the PC lacks. A 404 means nothing
   has been uploaded yet. When the server cannot be reached, `publish` and `refresh` refuse unless
   you pass `--offline`.
2. `ssh <host>` lists `/var/www/releases` with `sha256sum`. Only files that differ are sent.
3. One tar stream goes over ssh into `/var/www/releases/.upload/`. It is written by Node, so no
   rsync is needed and Git Bash's tar is not used.
4. Each file is moved into place with `mv`, which is a rename on the same filesystem, so a client
   reads either the old file or the new one. The order is: installers and packages, then
   `N.root.json`, `targets.json`, `snapshot.json`, and `timestamp.json` last, then the
   `updater/<channel>/latest.json` feeds. A client never sees metadata naming a file that is not
   there yet, or a feed pointing at a missing installer. A client that reads `timestamp.json` and
   then `snapshot.json` while they are being replaced can still see one check fail. It succeeds on
   its next check.
   The metadata and feeds are moved while holding an `flock` on `/var/www/releases/metadata`. The
   timestamp job takes the same lock. Before moving them, the script checks that the server's
   `timestamp.json` is still the one step 1 read. If the job re-signed it in between, no metadata
   is moved and `upload` says to run it again, so the job's newer timestamp is never rolled back.
   A file moved into a setgid folder (`metadata/` once `server-setup` ran) takes that folder's
   group and group write, so the job can rewrite `timestamp.json`.
5. **Deletions: none.** Packages are immutable and a yanked version stays (the wiki's rule), so
   nothing is removed from the server. A file only the server has is listed as a warning. Remove it
   by hand over ssh if it really must go.
6. Each release address is read back over HTTPS: its `timestamp.json` and feeds must be the local
   ones. A mismatch on the first address fails; on the IP address it is a warning (TLS or DNS).

An upload that fails partway can simply be run again: files already in place are skipped.

## Refresh duties

The TUF signatures lapse: **timestamp 7 days, snapshot 30 days, targets 365 days, root 3 years**.
`status` prints each role's version and expiry and flags what is due. `status --remote` adds the
server's timestamp.

| When | What | Who |
|---|---|---|
| Daily (must be under 7 days) | `refresh --only timestamp` | The server's job (below). If it is not running: `node tools/release/release.mjs refresh --only timestamp` at least every 6 days |
| Every 3 to 4 weeks (must be under 30 days) | `node tools/release/release.mjs refresh --only snapshot` | You. Re-signs snapshot and timestamp, then uploads |
| Yearly (must be under 365 days) | `node tools/release/release.mjs refresh` | You. Re-signs targets, snapshot and timestamp, then uploads |
| Before 3 years | A new root: `papote-publish rotate-root` with the same keys | You (Rotate the root key, below) |

Each `refresh` uploads when done, unless you pass `--no-upload`. A release resets all three of
targets, snapshot and timestamp, because `publish` signs them.

## Rotate the root key

`papote-publish rotate-root` writes `metadata/<N+1>.root.json`, signed by the current root key and
the new one, then re-signs targets, snapshot and timestamp with the keys it lists. Installs trust
`1.root.json` and follow the chain on their next read, so no new build is needed for them to accept
it. The same command renews the root before its 3 years run out (give the same keys) and replaces a
lost or leaked targets, snapshot or timestamp key (a new key for that role, the same root key). A
lost root key cannot be rotated: see the wiki, Keys: rotation and loss.

1. **Make the new key(s)** outside the checkout, in PowerShell, and back them up offline:

   ```powershell
   openssl genpkey -algorithm ed25519 -outform DER -out C:\projects\keys\release\tuf-root-2.der
   ```

2. **Take the server's timestamp first**, so the new one is signed above it (How `upload` works):

   ```bash
   node tools/release/release.mjs upload
   ```

3. **Rotate**, from Git Bash at the checkout's root. Every role's key is given; a role that keeps
   its key gets its current file:

   ```bash
   K=/c/projects/keys/release
   ../papote-target/release/papote-publish --repo "$LOCALAPPDATA/papote-release/repo" rotate-root \
     --old-root-key $K/tuf-root.der --root-key $K/tuf-root-2.der \
     --targets-key $K/tuf-targets.der --snapshot-key $K/tuf-snapshot.der \
     --timestamp-key $K/tuf-timestamp.der
   ```

   It refuses, writing nothing, an old root key the current root does not list and any key inside
   the repository.
4. **Publish**: `node tools/release/release.mjs upload`, then `status --remote`. The upload sends
   `<N+1>.root.json` before the other metadata.
5. **Put the new keys in place**: rename the new files to the names in Where things are (keep the
   old ones offline), or point `PAPOTE_TUF_<ROLE>_KEY` at them. A new timestamp key must reach the
   server: run `server-setup` again. Until then the job refuses the old key and writes nothing.

## The server's timestamp job

The VPS re-signs `timestamp.json` itself, so a release does not lapse when your PC is off for a
week. It holds **only `tuf-timestamp.der`**. A leaked timestamp key can freeze or replay what was
already signed, but cannot sign new content (wiki: Keys: rotation and loss). The snapshot, targets
and root keys never leave your PC.

Set it up, or update it, from Git Bash at the checkout's root:

```bash
node tools/release/release.mjs server-setup
```

It takes the key like the other commands (`<keys>\tuf-timestamp.der`, `--keys <dir>` or
`PAPOTE_TUF_TIMESTAMP_KEY`). Before anything reaches the server, it checks that the key's public key
is the one the repository's newest root lists for the **timestamp** role and for no other role. The
root, targets or snapshot key, a stranger's key or a file that is no key is refused. The first run
takes about 15 minutes, most of it the build; a re-run builds only what changed. Run it again after
`crates/papote-artifacts` changes, so the server signs as your PC does. `--keep-key` updates the
rest and leaves the key already on the server.

What it does on the server (`ssh <host>`, as `ubuntu` with sudo):

1. Installs `build-essential cmake pkg-config curl` when missing, and rustup for `ubuntu` with the
   workspace's Rust (`rust-version` in `Cargo.toml`).
2. Makes the system user and group `papote-release` (no home, no shell), and adds `ubuntu` to the
   group. `/var/www/releases/metadata` gets that group, setgid and group write. Nothing else in
   `/var/www/releases` changes; Caddy still only reads.
3. Sends the workspace (`Cargo.toml`, `Cargo.lock`, `.cargo`, `crates/`) **as it is in your
   working tree**, uncommitted changes included, to `~/papote-publish-build/src`. It builds
   `papote-publish` there with `cargo build --locked --release`, so its glibc is the server's own.
   It installs it to `/usr/local/bin/papote-publish`.
4. Sends the key over ssh's stdin, written by `papote-release` straight into
   `/etc/papote-release/tuf-timestamp.der` (folder 0700, file 0600). No copy is left in a temp
   folder on either side, and the key is never printed.
5. Writes `/etc/systemd/system/papote-timestamp.service` and `.timer` (daily, at a random time in
   the first hour, `Persistent`) and enables the timer. The service runs
   `flock /var/www/releases/metadata papote-publish --repo /var/www/releases refresh --only timestamp --key /etc/papote-release/tuf-timestamp.der`
   as `papote-release`. It is hardened: `ProtectSystem=strict` with write access to the metadata
   folder only, no network, no capabilities, `NoNewPrivileges`, `PrivateTmp`, and a system-call
   filter. `sudo systemd-analyze security papote-timestamp` rates it.
6. Runs the job once and prints its journal and the timer's next run. Back on the PC, it reads
   `https://papotelabs.com/releases/metadata/timestamp.json`, which must now have a higher version
   and a later expiry. It then takes that timestamp into the local copy and prints `status --remote`.

The job refuses, and writes nothing, once `snapshot.json` has expired. Its log then says which
refresh is due, and your PC must run `refresh --only snapshot`. Its stderr warns ahead of time
when the snapshot or targets will lapse before the new timestamp. Read its log with
`ssh <host> 'sudo journalctl -u papote-timestamp --no-pager | tail -20'`, its next run with
`ssh <host> 'systemctl list-timers papote-timestamp.timer'`.

Your PC's next `publish`, `refresh` or `upload` adopts the job's newer timestamp (How `upload`
works, above). `upload` moves the metadata under the job's lock, and stops if the job re-signed the
timestamp after it was read. Then run `upload` again.

If `upload` then says it cannot give a file the group of `metadata`, its ssh session predates
`ubuntu`'s joining `papote-release`. With ssh connection sharing (`ControlMaster`), close the
shared connection with `ssh -O exit <host>`.

**To stop the job and remove the key:**

```bash
ssh <host> 'sudo systemctl disable --now papote-timestamp.timer && sudo shred -u /etc/papote-release/tuf-timestamp.der'
```

From then on, run `refresh --only timestamp` from your PC at least every 6 days. To remove the rest
too: `sudo rm /etc/systemd/system/papote-timestamp.{service,timer} && sudo systemctl daemon-reload`,
`sudo rm -r /etc/papote-release ~/papote-publish-build /usr/local/bin/papote-publish`, and
`sudo userdel papote-release`. The metadata folder can keep its group.

## The files

| File | Does |
|---|---|
| `release.sh` | A whole release in one command: build, publish, upload, status, and server-setup on request |
| `release.mjs` | The commands; `init`, `publish`, `refresh` |
| `server-setup.mjs` | `server-setup`: the timestamp key's check, the sources sent, the steps over ssh |
| `server-units.mjs` | The systemd units and the shell scripts `server-setup` runs on the server |
| `build.mjs` | `build`: the clean-checkout check, the steps and the environment each gets, the checks before and after, the build record |
| `upload.mjs` | `upload`: the listing, the plan and its order, the server-side script, the read-back |
| `tar.mjs` | The streaming ustar writer `upload` sends |
| `metadata.mjs` | Reads the TUF metadata; checks a signature against the root (canonical JSON, Ed25519); adopts the server's newer timestamp once its signature verifies |
| `status.mjs` | `status` |
| `paths.mjs` | Folders, keys, server and release addresses from the environment |
| `password.mjs` | The hidden password prompt |
| `*.test.mjs` | `node --test tools/release/release.test.mjs tools/release/upload.test.mjs tools/release/server-setup.test.mjs tools/release/build.test.mjs` (no key or server needed; `build.test.mjs` makes a throwaway git repository) |

Shared with `tools/release-test`: `tools/release-common/` (`common.mjs` arguments and version,
`keys.mjs` key paths and the minisign check, `publish.mjs` running papote-publish,
`tauri-build.mjs` the signed Tauri build and its bundle check, `which.mjs` programs found on
`PATH` only). The release test still runs a plain `tauri build` with its `beforeBuildCommand` and
its test keys.
