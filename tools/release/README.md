# Production release

**To make a release, follow [RELEASING.md](RELEASING.md)**: the steps in order (`prepare.mjs`,
then `release.sh`), the pitfalls and how to resume. This page is the reference for each command.

Builds, signs and publishes a Papote release. Since 0.1.13 it lives on GitHub only:

- the **signed release repository** (TUF `metadata/`, the plugin packages `targets/plugins/`, the
  Tauri feeds `updater/<channel>/latest.json`) is served by **GitHub Pages at
  `https://papotelabs.github.io/releases`**, from the `site/` folder of the small repository
  **papotelabs/releases** (its clone: `C:\projects\papotelabs-releases`);
- the **installers** are assets of papotelabs/papote's **GitHub releases**; the feed names
  `https://github.com/papotelabs/papote/releases/download/v<version>/<installer>`;
- the **timestamp** is re-signed daily by a scheduled workflow of papotelabs/releases, which holds
  only the timestamp key (The timestamp workflow, below).

papotelabs.com keeps only its website. The design is `.papote/wiki/backend/updates-and-distribution.md`
(Artifact server, Publishing, Papote updates, Keys: rotation and loss). `tools/release-test/` is
the same path on `localhost`, with test keys.

**You run this, in your own terminal. Never an agent:** it uses the private keys and the update
key's password. The script takes keys **by path** and passes the paths to `papote-publish` and the
Tauri CLI. It never opens, prints or copies a private key, and it never prints or writes the
password: the password reaches the Tauri CLI only through its environment. The one exception is
`timestamp-key`, which reads the timestamp key to check its role, and prints nothing of it.

```text
node tools/release/release.mjs init                    the repository, with the four role keys
node tools/release/release.mjs build                   the signed installer and the listed plugins
node tools/release/release.mjs publish [--notes-file F] [--version V] [--channel stable|beta] [--offline]
node tools/release/release.mjs plugins <zip|id>... [--channel stable|beta] [--offline]
                                                       plugin packages alone, no installer or app version (Publish plugins alone, below)
node tools/release/release.mjs github [--version V] [--channel stable|beta] [--draft] [--repo owner/name]
                                                       the release and its installer on GitHub's Releases page (below)
node tools/release/release.mjs github-token            checks the GitHub token may write releases; makes nothing
node tools/release/release.mjs pages [--version V] [--message M] [--no-wait]
                                                       push the repository to GitHub Pages, then read it back (below)
node tools/release/release.mjs refresh [--only snapshot|timestamp] [--no-push] [--offline]
node tools/release/release.mjs status [--remote]       versions and expiry dates of the metadata
node tools/release/release.mjs verify [--version V]    the Pages feed and GitHub's latest release, read back
node tools/release/release.mjs timestamp-key           checks the timestamp key before it goes into the workflow's secret
node tools/release/prepare.mjs <version> [--dry-run] [--commit] [--date D] [--since C] | commit
                                                       the version, plugin bumps and changelogs (no key; fetches dev and main
                                                       and reads the Pages catalogue for free plugin versions; RELEASING.md, step 0)
```

A version is `x.y.z` (stable, `0.2.0`) or `x.y.z-beta.N` (beta, `0.2.0-beta.1`, N from 1): nothing
else is accepted. `publish`, `github` and `verify` take the channel from it, so `--channel` is
optional; one that contradicts the version (`--channel stable` with `0.2.0-beta.1`) is refused.
`prepare.mjs` writes no changelog on a beta (`[Unreleased]` stays, in CHANGELOG.md and each
plugin's), counts a stable release's plugin changes from the last stable build, and warns when the
checkout is not on `dev`; its `commit` ends with what to push (`git push origin dev` for a beta;
for a stable release, push `dev`, a pull request into `main`, then `release.sh` from `main`).

Every command also takes `--keys <dir>`. Each one refuses clearly when an earlier step is missing,
and each can be run again: `init` refuses an existing repository, `publish` skips what is already
published, `github` reuses the release and skips the assets already there, `pages` copies only what
differs and pushes nothing when nothing does.

`upload` and `server-setup` are gone: releases no longer use a server of their own.

## Where things are

| What | Default | Override |
|---|---|---|
| Keys folder | none: the commands that sign refuse without one | `--keys <dir>` or `PAPOTE_RELEASE_KEYS` |
| Update key (minisign) | `<keys>\papote-update.key`, `.pub` beside it | `TAURI_SIGNING_PRIVATE_KEY` (a **path**), `PAPOTE_UPDATE_PUBKEY` |
| TUF keys, one per role | `<keys>\tuf-root.der`, `tuf-targets.der`, `tuf-snapshot.der`, `tuf-timestamp.der` | `PAPOTE_TUF_ROOT_KEY`, `…_TARGETS_KEY`, `…_SNAPSHOT_KEY`, `…_TIMESTAMP_KEY` |
| Update key's password | asked, hidden | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` |
| Release folder | `%LOCALAPPDATA%\papote-release\` | `PAPOTE_RELEASE_DIR` |
| … the repository | `repo\` (the master copy of what Pages serves, installers included) | |
| … signed installers | `installers\Papote_<v>_x64-setup.exe` and `.sig` | |
| … plugin packages | `plugins\<papote version>\<id>-<version>.zip` (the 16 the build carried) | |
| … build records | `installers\build-<v>.json`: the commit built, when, and the sha256 of the installer, its `.sig` and each package | |
| Pages clone | `C:\projects\papotelabs-releases`, a clone of papotelabs/releases (The Pages repository, below) | `PAPOTE_RELEASE_PAGES` |
| Served at | `https://papotelabs.github.io/releases` (`PAGES_URL` in `paths.mjs`) | edit `paths.mjs` |
| Installer addresses | `https://github.com/papotelabs/papote/releases/download/v<v>/<file>` (`INSTALLER_BASE`) | edit `paths.mjs` |
| Addresses the app reads | `crates/release-repositories.json` (compiled in); `publish` warns when it does not list the Pages address | edit that file |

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
   must be on `PATH`: the scripts look for them there only, never in the checkout. One exception:
   when PATH has no cargo, `prepare.mjs`, `release.mjs` (every command, `build` included) and
   `release.sh` take it from rustup's folder (`$CARGO_HOME/bin`, else `~/.cargo/bin`), which
   `release.mjs` and `release.sh` put first on PATH for every step. `release.sh` stops before
   anything when a build has no cargo at all, and `prepare.mjs` before writing anything.
4. **The Pages repository** papotelabs/releases and its clone (The Pages repository, below).
5. **The repository**, once:

   ```bash
   node tools/release/release.mjs init
   ```

   This makes `repo\` signed by the four role keys. The build embeds its `metadata/1.root.json`, so
   `init` must run before the first `build`. A second `init` would make a new root that installed
   Papotes do not trust, so it is refused once the folder holds anything.

## The Pages repository (once)

papotelabs/releases holds what Pages serves (`site/`), the two workflows (`Deploy`, `Timestamp`)
and `signer/papote-commit`. Its first commit (README, `.gitattributes`, `.nojekyll`,
`site/index.html`, the workflows) is in the local repository `C:\projects\papotelabs-releases`.
Nothing else is ever written there by hand: the release script and the timestamp workflow write it.

**State: steps 1 to 5 were done on 2026-12-13** (repository public, first commit `370d4b8` pushed,
Actions allowed by the organisation's policy, Pages from Actions answering 200, `TUF_TIMESTAMP_KEY`
set). Step 6 waits for 0.1.13. The steps stay below for a rebuild of the repository.

1. **Create the repository** on GitHub: owner **papotelabs**, name **releases**, **public** (Pages
   on a free organisation needs it; everything in it is public anyway), no README, no licence, no
   `.gitignore` (the local repository has the first commit).
2. **Push the first commit**, in Git Bash:

   ```bash
   cd /c/projects/papotelabs-releases
   git remote add origin https://github.com/papotelabs/releases.git
   git push -u origin main
   ```

   Pushing must then work without a question (Git Credential Manager, or an ssh remote
   `git@github.com:papotelabs/releases.git`): `release.sh` checks `git ls-remote origin main` first.
   The push starts **Deploy**, which fails until step 3 is done: run it again from the Actions tab
   afterwards (or wait for the first release's push).
3. **Pages from Actions**: papotelabs/releases › Settings › Pages › Build and deployment › Source:
   **GitHub Actions**. The site is then `https://papotelabs.github.io/releases`. Leave the custom
   domain empty: the app and the feed name this address.
4. **The timestamp key's secret**. First check that the file is the timestamp key, and no other
   role's (it reads the key and prints nothing of it):

   ```bash
   node tools/release/release.mjs timestamp-key     # with PAPOTE_RELEASE_KEYS or --keys, as for publish
   ```

   Then put it in the secret **`TUF_TIMESTAMP_KEY`**, base64 of the DER file on one line, without
   it ever reaching the screen. With the GitHub CLI (`gh auth login` once, an account that
   administers papotelabs/releases):

   ```bash
   base64 -w0 /c/projects/keys/release/tuf-timestamp.der | gh secret set TUF_TIMESTAMP_KEY --repo papotelabs/releases
   ```

   Without `gh`: `base64 -w0 /c/projects/keys/release/tuf-timestamp.der | clip` copies it to the
   clipboard; paste it in papotelabs/releases › Settings › Secrets and variables › Actions › New
   repository secret, name `TUF_TIMESTAMP_KEY`; then copy anything else so the clipboard no longer
   holds it (Windows' clipboard history, Win+V, keeps it otherwise: clear it there). Never paste it
   anywhere else.
5. **Actions permissions**: papotelabs/releases › Settings › Actions › General › Workflow
   permissions: the default "Read repository contents" is fine (each workflow asks for what it
   needs: Timestamp `contents: write`, Deploy `pages: write` and `id-token: write`). If the
   workflows don't start at all ("Actions disabled"), the organisation's policy turns them off:
   github.com/organizations/papotelabs/settings/actions › Policies, allow all repositories (or
   papotelabs/releases). If it restricts which actions may run, allow `actions/checkout`, `actions/cache`,
   `actions/configure-pages`, `actions/upload-pages-artifact` and `actions/deploy-pages`.
6. **The first release's push** fills `site/` and writes `signer/papote-commit`; from then on the
   daily Timestamp run re-signs. Its first run after each release builds papote-publish (about 15
   minutes; it is cached after). Run it once by hand from the Actions tab (Timestamp › Run
   workflow) after that first release, and check it pushed "Re-sign the timestamp (version N)"
   and that Deploy followed.

## A release in one command: `tools/release/release.sh`

Use `tools/release/release.sh` for every release (RELEASING.md). It runs steps 2 to 7 below in one
go, and works from any folder.

1. Prepare the version, the plugins and the changelogs with `prepare.mjs`, then commit and push
   (step 1 below; RELEASING.md, step 0).
2. Write the notes in `%LOCALAPPDATA%\papote-release\notes-<version>.md` (`PAPOTE_RELEASE_DIR`
   moves that folder).
3. In Git Bash:

   ```bash
   tools/release/release.sh                 # build, publish, github, pages (+ status --remote), verify
   tools/release/release.sh --from <step>   # resume at build, publish, github, pages or verify
   tools/release/release.sh --only <step>   # one step
   tools/release/release.sh --skip-build    # the same as --from publish
   ```

   The channel comes from Cargo.toml's version, which the script prints: `0.2.0-beta.1`
   (`x.y.z-beta.N`) is a beta, built from `dev`; `0.2.0` (`x.y.z`) is stable, built from `main`;
   any other version is refused. Nothing asks for the channel, a resumed run included. `stable`,
   the main channel, needs a y on its own question. A beta goes to `updater/beta/latest.json` and
   is a GitHub pre-release, not the latest. A stable release is prepared on `dev`, merged into
   `main` by a pull request, and built from `main` (RELEASING.md, Beta and stable).

`github` comes before `pages`: the installer must be on GitHub Releases before the feed that names
it goes live (`pages` refuses otherwise).

It defaults `PAPOTE_RELEASE_KEYS` to `C:/projects/keys/release` and `PAPOTE_RELEASE_PAGES` to
`C:/projects/papotelabs-releases`.
Git Bash does not convert paths in environment variables, so it turns a `/c/...` path variable
into `C:/...` (the release commands do the same, and refuse any other `/...` path). Before anything
starts, it checks that the notes file exists, that the checkout has no uncommitted change and no
untracked file (`git status --porcelain`; ignored files do not count), that HEAD is on
`origin/dev` (a beta) or `origin/main` (a stable release; the script fetches that branch and the
message names it), that the keys' folder holds its files, and that the Pages clone exists, is clean and
reaches its `origin` without a question (`git ls-remote`), and that Git may push there (a dry run,
which sends nothing). A release is always a commit: commit or remove anything else first.

**Everything is asked at the start**, then the script runs to its end alone. It shows the release
notes and asks you to confirm the version, then asks for the GitHub token, which it checks at once
(`github-token`), the crates.io token for the crates step (not asked when `CARGO_REGISTRY_TOKEN` is
already set, nor with `PAPOTE_SKIP_CRATES=1`), and the update key's password, which the build checks
before compiling. All are hidden, kept in the script's memory, given to their own step only, and
cleared after it. The
`github` step makes a draft, uploads the assets and publishes it without stopping: to look at a
draft first, run the steps by hand (below). The script stops at the first step that fails and
prints the `--from` that resumes there. Every step can be run again.

The steps it runs are described below, for a release run by hand or a failure to understand.

## A release, step by step (Git Bash)

1. **Version.** Set `version` under `[workspace.package]` in `Cargo.toml` (0.1.0 for the first
   release), and commit everything: `build` refuses a checkout with any uncommitted change or
   untracked file. **Bump the plugins in the same commit**: every plugin whose package will differ from
   the published one needs a higher patch version, in `plugin.json`, `package.json` and
   `backend/Cargo.toml` (then `plugins/Cargo.lock`, the backends' one lockfile; Monitor's own `backend/Cargo.lock`), and a line in its `CHANGELOG.md` if it
   has one. Almost every Papote release changes them: their `Cargo.lock` follows the workspace
   version through `papote-plugin-sdk`, so a Papote bump alone rebuilds them with different bytes.
   A published version is immutable: `publish` skips it when the bytes are the same, and refuses
   when they differ (`packageAction` in `plugins.mjs`), so a plugin left unbumped stops the release
   until it is raised. `node tools/release/prepare.mjs <version>` does all of this but the changelog
   text (and writes none on a beta), and `prepare.mjs commit` makes the two commits (RELEASING.md, step 0).
   It gives each plugin the patch above every version of its `x.y` line used on `origin/dev`,
   `origin/main` (it fetches both), the catalogue Pages serves or the local release repository
   (`versions.mjs`), so a beta prepared on `dev` and a patch prepared on `main` never share a
   number; it needs the network and the other branch's preparation pushed, and stops, writing
   nothing, when one of them cannot be read.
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
   | `node tools/release-plugins/build.mjs --build-only`: the listed plugins, each backend `cargo build --locked` against `plugins/Cargo.lock` (`PAPOTE_CARGO_LOCKED=1`) | no key |
   | `pnpm --dir shell build` | no key |
   | `node tools/release-plugins/build.mjs --skip-build --require-keys --publish <the papote-publish just built>`: packs and signs the export; compiles nothing | the four `PAPOTE_TUF_<ROLE>_KEY` paths only |
   | `tauri build --no-bundle --config {"build":{"beforeBuildCommand":null}} -- --locked`: compiles papote-app | no key |
   | `tauri bundle --config {"build":{"beforeBuildCommand":null}}`: the NSIS installer and its `.sig` | `TAURI_SIGNING_PRIVATE_KEY` (the path) and its password only |

   With the TUF keys, the built-in plugins are signed with the production keys, never the dev key.
   Before the bundling it checks again that the checkout is clean and still at the same commit.
   After it, it checks the following:
   - `..\papote-target\release\builtin-plugins` holds exactly the plugins of
     the bundled entries of `tools/catalogue/catalogue.json`, with no `demo` or `dice-faces` (`bundle.mjs`).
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

   This first pulls the Pages clone and takes in the timestamp the workflow pushed (How `pages`
   works, step 1), then runs `add-release` (channel `stable`) with the targets, snapshot and
   timestamp keys, `add-plugin` for each of the 16 packages, and
   `feed --base-url https://papotelabs.github.io/releases --installer-base https://github.com/papotelabs/papote/releases/download/`:
   the feed's installer is the GitHub release's asset. Without `--notes-file` the notes are
   "Papote <v>.". Nothing is public yet.
5. **GitHub**: `node tools/release/release.mjs github --draft`, check the draft, then `github`
   (The release on GitHub, below). The installer is now downloadable; no installed Papote is
   offered it yet.
6. **Pages**, then confirm:

   ```bash
   node tools/release/release.mjs pages
   node tools/release/release.mjs status --remote
   ```

   From the push on, **every installed Papote is offered the version** (How `pages` works, below).
7. **Verify**: `node tools/release/release.mjs verify` reads back the Pages feed (its version, its
   bytes against the local ones, and its installer address, which must be
   `https://github.com/papotelabs/papote/releases/download/v<v>/<installer>` and the release
   asset's own), GitHub's latest release (its tag, public, the three assets' sizes and sha256
   against the build record) and the installer's GitHub download (200, full size). It changes
   nothing.
8. **Try it**: install the new version on a test machine, or check from an older install with
   Settings › General › Check now.

## Publish plugins alone: `plugins`

```bash
node tools/release/release.mjs plugins <zip|id>... [--channel stable|beta] [--offline]
```

Publishes chosen plugin packages to the signed repository without building or publishing an
installer. A package is a zip from `node tools/catalogue/build.mjs` (default folder
`..\papote-target\catalogue-packages`; a bare id names its one `<id>-<version>.zip` there) or one
downloaded from the GitHub Actions artifact. `--channel` defaults to stable. Needs the targets,
snapshot and timestamp keys (by path, never opened or printed here; no root key).

1. **Checks, before any key is used.** Each zip's `plugin.json` is read from the package, the one
   Papote's installer would install (`plugins-zip.mjs`: Finder litter skipped, the root's, else the
   one top folder's); a zip with no single answer is refused (two entries of one path, names that
   differ only by case, two top items, a name the installer refuses, extra fields that could rename
   an entry). Its `id` is looked up in `tools/catalogue/catalogue.json`; a package with no entry is
   refused. For an outside entry (one with `repository`) the manifest's permissions must be exactly
   the reviewed ones, account scopes included in any order, and it may not be `power` (the checks of
   `tools/catalogue/checks.mjs`, imported). One refusal stops the whole call with nothing added; so
   does a version already published with other bytes. A version is found by its id and version,
   whatever the zip's file name: in the signed targets.json and in its `targets/plugins/<id>/<version>/`
   folder; a version folder that already holds two packages is refused, naming both.
2. **`papote-publish add-plugin`** per package, with `--id`, `--version`, `--channel`, and
   `--publisher`: the entry's `publisher` for an outside plugin (plus `--reviewed`), `Papote` for
   a Papote one. The publisher never comes from the zip's manifest. `publish` also passes
   `--publisher Papote` for the bundled plugins, so every Papote package carries the same signed
   publisher.
3. **`refresh`** re-signs targets, snapshot and timestamp, then **`pages`' push** copies the files
   to the Pages clone, commits "Plugins: <id> <version>, …", pushes and reads the site back (How
   `pages` works). A version already published with the same bytes, under any file name, is skipped; with nothing new, only
   an earlier unpushed change is pushed. `--offline` skips the pull of the Pages clone, as in
   `publish`.

`tools/release-test/release.mjs plugins` runs the same checks and the same `add-plugin` arguments
against the localhost repository (`tools/release-test/README.md`, section 7b).

## Publishing the plugin crates

Six Apache-2.0 crates are published on crates.io so a plugin can live in its own repository. In
dependency order:

1. `papote-plugin-sdk` (`crates/papote-plugin-sdk`, carries `wit/plugin.wit`)
2. `papote-plugin-common` (`crates/papote-plugin-common`, needs 1)
3. `papote-plugin-support` (`plugins/shared/plugin-support`, needs 1)
4. `papote-keyed-provider-plugin`, `papote-cli-provider-plugin` (`plugins/shared/`, need 1 and 3)
5. `papote-language-server-plugin` (`plugins/shared/language-server`, needs 1 and 2)

Their versions are their own (they start at `0.1.0`), not the app's, and each path dependency
between them also names `version = "0.1"`. They follow `plugin.wit`'s API (`papote:plugin@0.1.0`):
while at `0.x`, a change of the WIT an existing plugin cannot build against, or that a runner
could refuse, is a new minor version of the SDK (`0.2.0`) and of the crates that depend on it;
anything compatible is a patch. Bump a crate only when its packaged files changed (`cargo package
--list` shows them), and the crates that depend on it when they must name the new version.

Dry run (no login needed), from the repository's root:

    cargo publish --dry-run -p papote-plugin-sdk -p papote-plugin-common

It packages and builds both from the tarball, the second against the first. The four crates in
`plugins/` are another Cargo workspace and depend on the SDK of this one: cargo looks the SDK up
on crates.io, so their dry run (`cargo publish --dry-run -p <crate>` in `plugins/`) can only pass
once `papote-plugin-sdk` (and, for the language-server crate, `papote-plugin-common`) is
published. Before that, `cargo package --list --no-verify -p <crate>` in `plugins/` shows what
each one ships. Publish with your own token (`cargo login`, or `CARGO_REGISTRY_TOKEN`), one crate
at a time, waiting until the index shows each before the next.

### The crates step (`crates.mjs`)

    node tools/release/release.mjs crates [--dry-run]

The crate list, in the order above, is `CRATES` in `tools/release/crates.mjs` (with each crate's
folder, the Cargo workspace it publishes from, and the crates of the list it needs). For each crate,
in order:

1. It reads the crate's `version` from its Cargo.toml.
2. It asks the crates.io sparse index (`https://index.crates.io/pa/po/<name>`, lower case) whether
   that version is listed (a yanked one counts: crates.io never takes a version twice). If so, it is
   **skipped**: a re-run after a failure resumes at the crate that failed, and a release that did not
   bump a crate does nothing for it. An index that cannot be read stops the step; it is never taken
   as "not published".
3. Otherwise `cargo publish --locked -p <name>` runs from the workspace's folder (the repository's
   root for the first two crates, `plugins/` for the others), then the step polls the index every 5 s
   until it lists the version, for at most 5 minutes (a clear error after that, and the next crates
   are not tried: run the step again).

`--dry-run` needs no token: it runs `cargo publish --dry-run --locked -p <name>` for each crate whose
needed crates are on the index, and lists the others as "not checked" (they cannot pass before the
crates they need are published; the README's two-crate dry run above covers the SDK and common).

**The token.** cargo reads `CARGO_REGISTRY_TOKEN` from the environment: the person's crates.io API
token, made at crates.io › Account Settings › API Tokens with the scopes **publish-new** and
**publish-update** (restricted to these crate names once they exist). `release.sh` asks for it at
the start, hidden, and gives it to `publish` alone; run by hand, set it in the shell that runs the
release (Git Bash: `read -rsp 'crates.io token: ' CARGO_REGISTRY_TOKEN; echo; export
CARGO_REGISTRY_TOKEN`), which `release.sh` also takes instead of asking. The Node scripts only test that it is set (a real run stops at once, before any
cargo call, when it is not); they never read it into a value, print or log it, or pass it as an
argument. cargo is started directly, with no shell.

**In the release.** `release.mjs publish` runs the crates step last, after it signed the installer
and the plugin packages and wrote the feed. Nothing is public yet at that point (`github` and
`pages` make it so), so a missing token stops `publish` before anything is signed, and the crates
are the only irreversible thing `publish` does, done once the local release is complete. A failure
in the step is reported in one message saying that the local release stands and nothing was
undone, and how to resume (`release.mjs crates`); `release.sh --from publish` also resumes, as
`publish` skips what it already signed. `release.mjs crates` runs the step alone.

**Skipping it.** `publish --skip-crates`, or `PAPOTE_SKIP_CRATES=1` in the environment, leaves the
crates out (and the token is then not needed). The release test (`tools/release-test/`) has its own
`release.mjs`, which never starts this step and never reaches crates.io; the variable is for a run of
the production `publish` against a scratch setup.

**Versions.** `prepare.mjs` does not bump the crates: their versions follow `plugin.wit`, not the
app. Bump them by hand by the rule above (a new minor for an incompatible WIT change, else a patch,
and only for a crate whose packaged files changed); the step then publishes exactly those, and skips
the rest. A check that `plugin.wit` changed without a bump is not automated: the last published
SDK's commit is not recorded anywhere cheap to read.

`plugin.wit` is read from `crates/papote-plugin-sdk/wit/`, by the SDK and by the runner's `bindgen!`.

## The release on GitHub

`https://github.com/papotelabs/papote/releases` shows each release as a download page and a
changelog, and its assets are the installers the update feed names: installed Papotes download
their update from it, after reading the feed and the TUF repository on Pages (which `github`
does not touch). Run it after `publish` and before `pages`, in Git Bash:

```bash
read -rsp 'GitHub token: ' GITHUB_TOKEN; echo; export GITHUB_TOKEN
node tools/release/release.mjs github                     # the newest published version
node tools/release/release.mjs github --version 0.1.9     # an older one (not made "latest")
unset GITHUB_TOKEN
```

**The token** is read from `PAPOTE_GITHUB_TOKEN`, else `GITHUB_TOKEN`. Make a fine-grained
personal access token (GitHub › Settings › Developer settings › Fine-grained tokens) with
**Repository access: only `papotelabs/papote`** and **Repository permissions › Contents: Read and
write** (Metadata: Read comes with it); nothing else. The script puts it in the `Authorization`
header only: it is never printed, logged or written, and an error gives the address and GitHub's
message, never a header.

What it does:

1. **The version**: `--version`, or the newest published and not yanked in `repo\`. It must be
   published: the **notes** are the ones `publish` signed into `targets.json` (from
   `--notes-file`, so `notes-<v>.md`). The version is `x.y.z` or `x.y.z-beta.N`, and its channel
   follows it (`--channel` is optional, and refused when it contradicts the version). A beta makes
   a pre-release.
2. **The commit**: the one in `installers\build-<v>.json`, never `HEAD`. It refuses when the
   record, the installer or its `.sig` is missing, when a file's sha256 is not the record's, and
   when the commit is not on GitHub (push it first). Versions built before the records existed
   (0.1.0 to 0.1.2) are refused.
3. **The tag** `v<version>`, on that commit. A tag already on another commit is refused, not moved.
4. **The release** `Papote <version>`, the notes as its text. It is made as a draft; an existing
   release of the tag, draft or not, is reused (its name and notes are left as they are, with a
   warning when they differ). It is marked latest only when it is stable and the newest stable
   published version that is not yanked, whatever betas stand above it (a 0.1.19 patch after
   0.2.0-beta.1 is made the latest).
5. **The assets**: the installer, its `.sig`, and `SHA256SUMS` (both sha256s, from the build
   record). One already there with the same size (and sha256, when GitHub gives one) is skipped.
   One that differs is **refused, never replaced**: delete it on the release page if the local one
   is right, then run `github` again. An upload GitHub left unfinished is removed and sent again.
6. **Published**: the draft is made public, unless `--draft` (run it again without `--draft` to
   publish it). The release page's address is printed.

The repository is `origin`'s (`git remote get-url origin`), or `--repo owner/name`.

## How `pages` works

1. **The clone is checked and pulled.** `PAPOTE_RELEASE_PAGES` must be a git checkout of `main`
   with an `origin`, no uncommitted change, and a `.gitattributes` that turns off line-end
   conversion (`* -text`: with Git for Windows' `core.autocrlf=true`, a signed JSON file would
   otherwise change bytes on checkout). `git pull --ff-only origin main` brings in what the
   timestamp workflow pushed.
2. **The workflow's newer timestamp is adopted first.** The workflow re-signs `timestamp.json`
   and raises its version. Pushing the PC's older copy over it would look like a rollback, and
   clients refuse rollbacks. So `pages`, `publish` and `refresh` read the clone's
   `site/metadata/timestamp.json`. When it is newer, carries a valid Ed25519 signature by the
   timestamp key the local repository's newest root lists, and names exactly the local snapshot
   (its version and its sha256), it replaces the local copy, and the next signing continues from
   it. When its signature does not verify, it gives no sha256 of the snapshot, or it names another
   snapshot, the command refuses: either someone other than the workflow wrote it, or the Pages
   repository has metadata the PC lacks. When the pull fails (no network), `publish` and `refresh`
   refuse unless you pass `--offline`; `pages` always refuses, as it must push anyway.
3. **The copy.** Every file of the local repository but `targets/papote/` (the installers, which
   are GitHub release assets) is copied into the clone's `site/` when its bytes differ, in this
   order: packages, then `N.root.json`, `targets.json`, `snapshot.json`, `timestamp.json`, then
   the `updater/<channel>/latest.json` feeds. The order matters less than it did on the VPS: Pages
   deploys the whole commit at once.
4. **The installers first.** Before a changed feed is pushed, each installer it names must answer
   200 on GitHub (a draft release's assets answer 404): no installed Papote is offered an update
   it cannot download. Publish the GitHub release first, then run `pages` again.
5. **The signer.** `signer/papote-commit` gets the commit of `installers\build-<v>.json`: the
   timestamp workflow builds its papote-publish there, so it signs as this PC does.
6. **Commit and push**: one commit, "Papote <v>" (`--message` names another, e.g. for a root
   rotation), `git push origin HEAD:main`. When nothing differs, nothing is committed. When the
   push fails (the workflow pushed in between, the network, a refused credential), the commit is
   undone (`git reset --hard` to what was pulled) and nothing went public: run `pages` again.
7. **Deletions: none.** Packages are immutable and a yanked version stays (the wiki's rule). A
   file only the Pages repository has under `metadata/`, `targets/` or `updater/` is listed as a
   warning.
8. **Read back.** The push starts the Deploy workflow. `pages` then reads
   `https://papotelabs.github.io/releases` (a query string past Pages' 10-minute cache) every 20
   seconds, up to 15 minutes, until its `snapshot.json` and feeds are the local ones and its
   `timestamp.json` is the local one or newer. `--no-wait` skips this. A timeout means the deploy
   failed or is slow: look at papotelabs/releases' Actions tab.

The repository grows with every release (about 6 MB of plugin packages; the installers are not in
it). GitHub's limits for Pages are 1 GB for the site and 100 MB per file; at that pace it lasts
well over a hundred releases.

## Refresh duties

The TUF signatures lapse: **timestamp 7 days, snapshot 30 days, targets 365 days, root 3 years**.
`status` prints each role's version and expiry and flags what is due. `status --remote` adds the
timestamp Pages serves.

| When | What | Who |
|---|---|---|
| Daily (must be under 7 days) | the timestamp | The Timestamp workflow (below). If it is not running: `node tools/release/release.mjs refresh --only timestamp` at least every 6 days |
| Every 3 to 4 weeks (must be under 30 days) | `node tools/release/release.mjs refresh --only snapshot` | You. Re-signs snapshot and timestamp, then pushes to Pages |
| Yearly (must be under 365 days) | `node tools/release/release.mjs refresh` | You. Re-signs targets, snapshot and timestamp, then pushes to Pages |
| Before 3 years | A new root: `papote-publish rotate-root` with the same keys | You (Rotate the root key, below) |

Each `refresh` pulls the clone and takes the workflow's timestamp first, signs, then pushes to
Pages ("Refresh snapshot, timestamp") and reads it back, unless you pass `--no-push` (then `pages`
pushes it later). A release resets all three of targets, snapshot and timestamp, because
`publish` signs them.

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

2. **Take the workflow's timestamp first**, so the new one is signed above it (How `pages` works).
   With nothing else changed, this pulls, adopts and pushes nothing:

   ```bash
   node tools/release/release.mjs pages --no-wait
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
4. **Publish**: `node tools/release/release.mjs pages --message "Rotate the root (N+1)"`, then
   `status --remote`. The commit carries `<N+1>.root.json` with the re-signed metadata.
5. **Put the new keys in place**: rename the new files to the names in Where things are (keep the
   old ones offline), or point `PAPOTE_TUF_<ROLE>_KEY` at them. A new timestamp key must reach the
   workflow: `release.mjs timestamp-key`, then the secret `TUF_TIMESTAMP_KEY` as in The Pages
   repository, step 4. Until then its runs refuse the old key and write nothing.

## The timestamp workflow

papotelabs/releases' **Timestamp** workflow (`.github/workflows/timestamp.yml`) re-signs
`site/metadata/timestamp.json` every day at 04:17 UTC, so a release does not lapse when your PC is
off for a week. It holds **only the timestamp key**, as the repository secret `TUF_TIMESTAMP_KEY`
(The Pages repository, step 4). A leaked timestamp key can freeze or replay what was already
signed, but cannot sign new content (wiki: Keys: rotation and loss). The snapshot, targets and
root keys never leave your PC.

What it does:

1. Nothing when `site/metadata/timestamp.json` does not exist yet (before the first release).
2. Refuses, before building anything, when `snapshot.json`, `targets.json` or the newest root has
   expired (a new timestamp cannot mend that: its log says which `refresh` is due), and warns when
   one lapses within 7 days.
3. **The signer**: papote-publish, built from papotelabs/papote at the commit
   `signer/papote-commit` names (the last release's build commit, written by `pages`) with
   `cargo build --locked --release`, the Rust of that commit's `rust-toolchain.toml`. The binary is
   cached per commit (`actions/cache`), so only the first run after a release builds it (about 15
   minutes). Why build rather than a release asset: the release builds on Windows only, there is
   no Linux papote-publish to download, and building from the very commit the PC signed with
   keeps the two signers the same code (as `server-setup` did on the VPS). papotelabs/papote is
   public, so no token is needed to check it out.
4. **Signs**: the secret, base64, is decoded into a 0600 file under the runner's temp folder
   (outside the repository, where papote-publish refuses keys), used by
   `papote-publish --repo site refresh --only timestamp --key <file>`, and removed (`shred -u`) when
   the step ends, whatever its outcome. The secret is in that one step's environment only;
   GitHub masks it in logs. papote-publish refuses a key the root does not list for the timestamp
   role, bumps the version and sets the expiry to 7 days.
5. Commits "Re-sign the timestamp (version N)" as `github-actions[bot]` and pushes. A refused
   push means a release pushed in between, with a fresh timestamp: the run fails, nothing is
   forced, and the next day's run signs again.
6. **Deploy** follows (it runs on Timestamp's successful completion: a push made with the
   workflow's token starts no workflow by itself).

Run it by hand: papotelabs/releases › Actions › Timestamp › Run workflow. Its runs and logs are
there; a failed scheduled run is e-mailed to whoever last changed the schedule.

Your PC's next `publish`, `refresh` or `pages` adopts the workflow's newer timestamp (How `pages`
works, above).

**To stop it**: Actions › Timestamp › ⋯ › Disable workflow, and delete the secret
`TUF_TIMESTAMP_KEY`. From then on, run `refresh --only timestamp` from your PC at least every 6
days. **A new timestamp key** (Rotate the root key): put it in the secret the same way, right
after the rotation's `pages`; until then the workflow's runs fail and write nothing.

## The plugins page on papotelabs.com

https://papotelabs.com/plugins/ is one static file, `plugins-page.html`. It reads the live catalogue
in the visitor's browser: a plugin published with `plugins` or `publish` shows there by itself.
The page only displays the catalogue; Papote checks the signatures when it installs.

- **A new outside plugin** needs one change by hand: add its id and the address of its code to the
  `OUTSIDE` list in the page's script, then upload the page. Without it the plugin is listed with
  no "Code on GitHub" link.
- **To upload it**, by hand, with access to the site's server: in the site's folder, copy the
  current `plugins/index.html` to `plugins/index.html.bak-<date>`, then put `plugins-page.html` in
  its place as `plugins/index.html`, readable by the web server. Open the page and one plugin.
- **To undo**, copy the backup over `plugins/index.html`. To take the page down, remove the
  `plugins` folder and the home page's "Browse the plugins" link (the home page is not in this
  repository; its copy from before the link is beside it as `index.html.bak-2026-12-29`).

## The files

| File | Does |
|---|---|
| `RELEASING.md` | The release, end to end: what to run, in which order, and how to resume |
| `prepare.mjs`, `changelog.mjs` | `prepare.mjs`: the version, the listed plugins' patch bumps and lockfiles, the changelog sections, the two commits |
| `versions.mjs` | The plugin versions used on `origin/dev`, `origin/main`, the Pages catalogue and the local release repository, and the next free one `prepare.mjs` gives each plugin |
| `release.sh` | A whole release in one command: build, publish, github, pages, status, verify; it passes Cargo.toml's version to `github`, so a stable patch is released even when a newer beta is published |
| `release.mjs` | The commands; `init`, `publish`, `refresh`, `timestamp-key` |
| `build.mjs` | `build`: the clean-checkout check, the steps and the environment each gets, the checks before and after, the build record |
| `pages.mjs` | `pages`: the clone's checks and pull, the copy and its order, the installers' check, the commit and push, the read-back |
| `metadata.mjs` | Reads the TUF metadata; checks a signature against the root (canonical JSON, Ed25519); adopts the workflow's newer timestamp once its signature verifies; checks a key file is the timestamp key |
| `plugins.mjs` | `plugins`: the arguments, the package found, its manifest read from the zip, the catalogue lookup and checks, the `add-plugin` arguments (shared with `tools/release-test`) |
| `plugins-zip.mjs` | Which plugin.json of a package zip is checked: the one the installer would install, or a refusal |
| `status.mjs` | `status` |
| `github.mjs` | `github`: the release, its tag and its assets on GitHub, through its REST API |
| `verify.mjs` | `verify`: the Pages feed and GitHub's latest release, read back against the local files |
| `paths.mjs` | Folders, keys, the Pages clone and addresses from the environment; a Git Bash `/c/...` path becomes `C:/...` |
| `password.mjs` | The hidden password prompt |
| `download-page.html` | papotelabs.com/download/: GitHub's latest release, else the Pages feed, else a link to the latest release on GitHub |
| `plugins-page.html` | papotelabs.com/plugins/: the catalogue's plugins, read live from the Pages `metadata/targets.json`, so publishing one needs no redeploy. See The plugins page on papotelabs.com, above |
| `*.test.mjs` | `node --test tools/release/*.test.mjs` (no key, network or GitHub needed: `github.test.mjs` and `verify.test.mjs` play GitHub and Pages in memory; `pages.test.mjs` pushes to a bare repository made in a temp folder; `prepare.test.mjs` prepares a throwaway repository, cargo played by a function; `versions.test.mjs` prepares `dev` and `main` clones of a bare origin, with a made-up catalogue; `release-sh.test.mjs` runs `release.sh` with Git Bash in a throwaway repository, its `node` a stub that only records its arguments; `build.test.mjs` makes a throwaway git repository) |

Shared with `tools/release-test`: `tools/release-common/` (`common.mjs` arguments and version,
`keys.mjs` key paths and the minisign check, `publish.mjs` running papote-publish,
`tauri-build.mjs` the signed Tauri build and its bundle check, `which.mjs` programs found on
`PATH` only). The release test still runs a plain `tauri build` with its `beforeBuildCommand` and
its test keys.
