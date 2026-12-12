# Updates and distribution

Papote's releases, its server image and plugin packages are distributed from a TUF repository of static files, published with `papote-publish` (`crates/papote-artifacts`). Papote updates itself with Tauri's updater (`crates/papote-app`); plugins are installed, and updated, from saved sources by the server.

## Experimental flags
Two Papote-wide switches gate most of this page. **`updates` is on by default (since 2026-12-04); `remoteMarketplace` is off by default.** They are for this computer, not per workspace, and are set in Settings › Experimental (`/settings/experimental`, [[URL format]]). A third flag, `experimentalPlugins`, only shows plugins whose manifest says `"experimental": true` in the Marketplace, and is off by default. Plugin updates need both `updates` and `remoteMarketplace`, so on a fresh install Papote's own updates are checked and plugin updates are not. Checked 2026-12-11 against `ExperimentalFlags::default` in `crates/papote-core/src/experimental.rs` (`updates` on, the others off); the file's top comment still says "all off by default", which the code contradicts.

| Flag | Turns on | Needs |
|---|---|---|
| `remoteMarketplace` | Network plugin sources (the Papote catalogue, company copies, community registries): their listing, checks, installs | nothing |
| `updates` | Papote's own updates (the app's); plugin updates too, when `remoteMarketplace` is on as well | `remoteMarketplace`, for plugin updates only |
| `experimentalPlugins` | Marketplace listing of experimental plugins, with an **Experimental** badge. A plugin already added stays listed and runs | nothing |

Not behind a flag: installing from a folder or a zip, saved local-folder sources, offline-export sources (including the built-in one), installed plugins, and `--plugins-dir` folders. Everything below that says "checks", "offers" or "updates" is gated as the table says.

Code: `crates/papote-core/src/experimental.rs` (types, file format), `crates/papote-server/src/experimental.rs`, `experimental_methods.rs`, `source_gate.rs`, `crates/papote-app/src/experimental_flag.rs`; shell `state/experimental.ts`, `api/experimentalWire.ts`, `ui/settings/Experimental.tsx`.

**The file.** `experimental.json` in the data folder, beside `papote.db` and the app's `updates.json`: `{ "remoteMarketplace": bool, "updates": bool, "experimentalPlugins": bool }`. The defaults are `updates` on, `remoteMarketplace` and `experimentalPlugins` off. A missing file gives the defaults; a missing field gives that field's default; a damaged file (bad JSON, a non-boolean) gives the defaults and logs a warning. An explicit `"updates": false` stays off. **Decision 2026-12-04:** `updates` went on by default because installs had no `experimental.json` and so never checked for updates (0.1.0 installs never saw 0.1.1). Those 0.1.0 installs still need the toggle turned on once by hand. Unknown fields are ignored. The server writes a temporary file and renames it over.

| Method | Params | Answer |
|---|---|---|
| `experimental.get` | none | the flags object |
| `experimental.set` | `{ flag, enabled }` | the whole flags object after the change |
| notification `experimental.changed` | the flags object | to every connection when a flag actually changed |

An unknown `flag` is `-32602`; the file is written before the answer, and a failed write is `-32603` with nothing changed.

**The gate** is per source kind, not per method, and turns off only what fetches from the network. `usable_while_off(kind)` (`source_gate.rs`) says which kinds work while `remoteMarketplace` is off: `local-folder` and `offline-export` (read through the filesystem only). Adding a kind there promises that reading it does no network IO. While off:
- `plugin.sources` lists only those two kinds; `plugin.sourceAdd` and `plugin.sourceProbe` accept only them.
- `plugin.sourceUpdate`, `sourceRemove`, `sourceCheck { id }`, `sourcePlan`, `remoteLogo` and `sourceMove` work when the source named is one of those kinds. An id saved nowhere goes on to `unknown-source`.
- `plugin.remoteList` answers the offline-export plugins, none from network sources.
- Everything else that names a network source, Check now (`sourceCheck` with no id) and `plugin.updateSettings` refuse with `-32008` (`FEATURE_DISABLED`, `data { flag }`).
- `plugin.updates` answers empty (no offers, none withdrawn, no `checkedAt`) unless **both** flags are on. Plugin updates stay behind both flags even for offline exports: nothing runs unattended checks while `remoteMarketplace` is off, so an offline copy's offers would be stale.

**Background work.** With `remoteMarketplace` off nothing is fetched: the check at start and the daily schedule wait on the flag, and turning it on starts them as at boot. The indexes already on disk are read at boot with no fetch. With either flag off there are no offers and no auto-update pass; changing a flag recomputes the offers and every window hears `plugin.updatesChanged`.

**Papote's own updates.** The app does not speak the server's WebSocket, so it reads `experimental.json` itself: at start, before each `update_*` command, and every 5 s. `updates` is on by default; while it is off (turned off by hand) there is no automatic check, nothing is installed on quit, and all seven `update_*` commands refuse with "Papote's updates are an experimental feature, off in Settings › Experimental." Turning it on starts the schedule (first check 20 s later); a download already running finishes.

**The shell** treats a flag as off until the server has answered. A `-32008` is read as "off", not as an error. With `updates` off there is no gear dot, no update toast, and General shows a note linking to Experimental. With `remoteMarketplace` off the Marketplace shows installed and local plugins and offline-export cards, with a note linking to Experimental, and Advanced › Sources lists local-folder and offline-export rows only (`visibleSources`, `addKindsFor`).

**Why a flag and not a build option:** a feature can be tried and switched off with no restart, and `updates.json` and `sources.json` stay as they are while it is off. **Cost:** the app polls one file every 5 s, and two programs read it.

## Principles
- **The person decides**: updates are offered and accepted unless they set a policy ([[Agent–user interaction]]); one notification per piece of news.
- **Nothing is lost**, or the update does not happen. **Reversible, or said not to be.**
- A plugin update is previewed (permission diff), and undone alone.

## Artifact server
A **TUF repository of static files** ([The Update Framework](https://theupdateframework.io)) holds Papote releases, server images and plugin packages. There is no server to run: any static host, or a folder, serves it. Clients use `tough` (the awslabs Rust TUF client); `papote-publish` edits the repository with tough's `RepositoryEditor`.

**Why TUF:** a signed index with expiry and replay protection; mirrors need no trust; a company copy, a mirror or an offline export is a copy of the folder. **Cost:** someone must run `refresh` before the signatures lapse, and instances must work when the repository is unreachable.

```
metadata/   root, targets, snapshot, timestamp
targets/
  papote/<version>/<installer and .sig>
  papote-server/<version>/image.json
  plugins/<id>/<version>/<package.zip>, logo.<ext>
updater/<channel>/latest.json     Tauri's feed, one per channel
```
- **Records** per version are custom fields of the target: `channel` (`stable` or `beta`), `yanked` (a non-boolean fails closed), `papote` (the compatibility range), `api`, `notes`, `published`, and for plugins the card fields (see Sources and the remote catalogue below). Checksum and length come from TUF. Packages are immutable.
- **Channels:** `stable` (default) and `beta`; `beta` is also offered `stable`. A bad version is *yanked*, not deleted: the file stays, so going back remains possible.
- **Trust:** the repository's anchor is `metadata/1.root.json`. The Papote catalogue's `root.json` is embedded in `papote-server` at build time (`PAPOTE_CATALOGUE_ROOT`); a company copy brings its own root, added in Settings › Marketplace › Advanced. `consistent_snapshot` is off. All plugins of a source sit under the top-level targets role, one key per source.
- **Tauri's feed:** `updater/<channel>/latest.json` is generated from the repository's state by `papote-publish feed`. The updater checks the installer's minisign signature; the app does not check the TUF metadata for its own updates.

### Publishing
`papote-publish` (`crates/papote-artifacts`, `--repo <folder>`, default `.`, built on `tough 0.24.0`) **never makes a key**: the person makes each one outside the repository (Ed25519 DER, e.g. `openssl genpkey -algorithm ed25519 -outform DER -out <path>.der`), and a key inside the repository folder is refused. Every change loads the repository through tough's client, verified against `metadata/1.root.json`, edits it and signs.

| Subcommand | Does |
|---|---|
| `init [--key] [--root-key] [--targets-key] [--snapshot-key] [--timestamp-key]` | A new repository; one key may serve several roles |
| `add-release <installer> --channel [--notes \| --notes-file] --key …` | Adds a Papote installer under `targets/papote/<version>/`; version and platform come from the Tauri installer's file name; its `.sig` must sit beside it |
| `add-plugin <package.zip> --channel [--id] [--version] [--papote <range>] [--security] --key …` | Adds the plugin's install zip under `targets/plugins/<id>/<version>/`. Id, version, range and card come from its `plugin.json`, read with the installer's own reader (`Incoming::read`), so publishing refuses what installing refuses. `--id`, `--version` and `--papote` only check and must match exactly; `--security` flags a security fix |
| `add-image <version> --channel --key … [--reference] [--api] (--digest … --platform … \| --from-inspect <file>)` | Records a server image as `targets/papote-server/<version>/image.json`; no network (see Hosted server updates below) |
| `verify-image <version> --root <root.json> [--state <dir>]` | Checks a local copy of the repository against the operator's trusted root and prints the image reference by digest |
| `promote <target> --to <channel> --key …` | Moves a version (e.g. `papote/0.3.0`, `papote-server/<version>`) to another channel |
| `yank <target> --key …` | Marks the target `yanked`; the file stays |
| `refresh --key …` | Re-signs the metadata with new expiry dates. It re-signs `targets.json` too, so it needs the targets key as well as snapshot and timestamp |
| `refresh --only timestamp --key <timestamp>` | Re-signs `timestamp.json` alone (7 days, version +1); snapshot, targets and root stay byte-identical |
| `refresh --only snapshot --key <snapshot> --key <timestamp>` | Re-signs `snapshot.json` (30 days, +1) and `timestamp.json`, which names the new snapshot; targets stay byte-identical |
| `rotate-root --old-root-key <k> --root-key <k> --targets-key <k> --snapshot-key <k> --timestamp-key <k>` | Writes `metadata/<N+1>.root.json` signed by the old and the new root key, then re-signs targets, snapshot and timestamp under it (Keys: rotation and loss below) |
| `export <dest> [--channel stable] [--plugins-only]` | An offline copy: all metadata and the files the channel offers |
| `feed --base-url <https url>` | Writes each channel's `latest.json` |

- **Writes are atomic and checked.** Every metadata file a change writes (root, targets, snapshot, timestamp, in that order, the timestamp last) is written under a new random name, opened with `create_new`, then renamed over the old one; a leftover temporary file is swept. `commit` stages each new target file inside `targets/` and checks it against the hash about to be signed: a file that changed after it was hashed signs and writes nothing. `export` copies each file beside its place, hashes it as it streams, checks it against the signed length and SHA-256, then renames it: a file changed after signing is refused.
- **Expiry:** root 3 years, targets 365 days, snapshot 30 days, **timestamp 7 days** (`repo.rs`). Something must re-sign the timestamp more often than every 7 days, or clients that verify the metadata refuse the repository. Editing ignores expiry, so the full `refresh` works after a lapse.
- **Partial refresh** (`crates/papote-artifacts/src/ops_refresh.rs`, `main.rs`). **Built 2026-12-03.** Decided by the person: a scheduled job on the release server holds **only the timestamp key** and runs `refresh --only timestamp` more often than every 7 days. The snapshot, targets and root keys stay on the person's PC, from which they run `refresh --only snapshot` at least monthly and the full `refresh` yearly (targets). Rules:
  - It loads and verifies against `metadata/1.root.json`, following the chain to the newest root, with expiry not enforced, so a lapsed timestamp can be mended.
  - It refuses, writing nothing: a key inside the repository; a key the root does not list; a key of a role other than those being signed, even beside the right one (a file serving several roles is accepted when one of them is a role signed); missing keys; an expired snapshot at timestamp level (the message says to run `--only snapshot` or the full `refresh`); an expired targets at either level (full `refresh`); an expired root (needs `rotate-root`, see Keys: rotation and loss below).
  - It prints "Re-signed timestamp.json (version N, naming snapshot version M), valid until <date>." and warns on stderr when the snapshot or targets will expire before the new timestamp, so the job's log says which refresh is due.
- **Plugin targets:** the plugin's logo is published beside the zip as `plugins/<id>/<version>/logo.<ext>` with its own record. A logo the reader dropped publishes the version without one. `add-plugin` sets `published`; `add-release` sets it too.
- **Feed:** one installer per platform, NSIS preferred over MSI. A channel that offers nothing has its `latest.json` removed. `beta` also sees `stable`. A yanked version is never offered. When the newest version lacks a platform, each platform gets its own newest installer and the feed announces the oldest of those versions: a platform no longer built holds the announced version back for every platform.
- **Bundles:** only AppImage is recognised by name besides the Windows installers.

#### The production release script
**Built 2026-12-04.** `tools/release/` (`release.mjs`, `build.mjs`, `upload.mjs`, `status.mjs`, `password.mjs`, with `tools/release-common/` shared with `tools/release-test/`; `tools/release/README.md` has the steps) is the production counterpart of the local `tools/release-test/` harness. The person runs it in their own terminal, never an agent: it uses the private keys and the update key's password. It takes keys by path and never opens, prints or copies one; the password and the update key's path reach only the environment of the `tauri bundle` step, and the TUF key paths only that of the plugin export-signing step (below).

| Command | Does |
|---|---|
| `init` | Makes the repository (`papote-publish init`, four role keys). Refused once the folder holds anything: a second root would orphan every install's trust |
| `build` | The signed installer. Asks the update key's password, hidden (`winpty` in Git Bash, or `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`); first signs a throwaway file to catch a wrong password and checks the `.pub` against `tauri.conf.json`'s pubkey. **Refuses `PAPOTE_RELEASE_URL`** (it would replace `crates/release-repositories.json`). Embeds the repository's `metadata/1.root.json` as `PAPOTE_CATALOGUE_ROOT`; the 15 built-in plugins are signed with the production keys (`--require-keys`, a flag of the signing step; `PAPOTE_BUNDLE_REQUIRE_KEYS` is removed from every step's environment). **Refuses a checkout that is not clean** (`git status --porcelain --untracked-files=all` not empty; ignored files do not count), takes `HEAD`'s commit, and checks again before bundling that the tree is still clean and `HEAD` has not moved. It runs its own steps, not `tauri.conf.json`'s `beforeBuildCommand`, each in the build's environment with every key, key path and password variable removed: `pnpm install --frozen-lockfile`; `cargo build --release --locked` of `papote-server`, `papote-plugin-runner` and `papote-publish`; `tools/rtk/fetch.mjs release`; `tools/notices/build.mjs app` (the third-party notices, below); `tools/release-plugins/build.mjs --build-only`; `pnpm --dir shell build`; `tauri build --no-bundle` (papote-app, `-- --locked`), all without a key. Then the plugin export is signed (`build.mjs --skip-build --require-keys --publish <papote-publish>`) with the four TUF key paths only, and `tauri bundle` makes the NSIS installer and its `.sig` with `TAURI_SIGNING_PRIVATE_KEY` and its password only. Both tauri steps run with `--config {"build":{"beforeBuildCommand":null}}`. After it checks the export holds exactly the 15, its root is the repository's, `papote-server.exe` embeds the root, neither exe names `https://localhost:8443`, and the installer's `.sig` verifies. Then it writes the record `installers/build-<v>.json`: the commit built, when, and the sha256 of the installer, its `.sig` and each package (`tools/release/build.mjs`) |
| `publish [--notes-file] [--version] [--channel stable\|beta] [--offline]` | `add-release` (default `stable`), `add-plugin` for each of the 15, then `feed --base-url https://papotelabs.com/releases` (the first address of `release-repositories.json`). Skips what is already published |
| `upload` | One tar stream over `ssh <host>` into `/var/www/releases/.upload/`, then `mv` into place, **metadata last** (`N.root.json`, `targets.json`, `snapshot.json`, `timestamp.json`, then the feeds). Sends only files whose sha256 differs; **deletes nothing**. First **adopts a newer server timestamp** when it is signed by the timestamp keys the local repository's newest root lists, at least their threshold, gives the snapshot's `hashes.sha256`, and names the same snapshot as the local one (version and sha256); it refuses one whose signatures fall short, that gives no sha256, or that names a different snapshot (`tools/release/metadata.mjs`). Reads each address back over HTTPS |
| `refresh [--only snapshot\|timestamp] [--no-upload] [--offline]` | The partial refreshes above, from the PC, then uploads |
| `status [--remote]` | Versions and expiry of each role; `--remote` adds the server's timestamp |

**Third-party notices** (**built 2026-12-12**; decided by the person: a plain text file, no UI, no licence-policy check). The installer puts `THIRD-PARTY-NOTICES.txt` beside `papote-app.exe` (NSIS hook, `crates/papote-app/windows/installer-hooks.nsh`): the licence and its full text for every Rust crate compiled into `papote-app`, `papote-server` and `papote-plugin-runner` for Windows x64 (cargo-about 0.9.3, the root `about.toml`; build and dev dependencies left out), every production npm package of the shell (plus Tailwind and Vite, whose code the bundle holds), axe-core, rtk and Lucide's icon drawings. `node tools/notices/build.mjs app` (`pnpm notices`) writes it into `../papote-target/release/`; it is built, not committed. A crate or package without a licence text, or under a licence `about.toml` does not list, stops the generation and so the release; `checkBuildTools` refuses a missing cargo-about before the build starts. Each built-in plugin's package carries its own: [The built-in source](#the-built-in-source).

Keys are read from the keys' folder, which has no default (`--keys` or `PAPOTE_RELEASE_KEYS`; `papote-update.key` and four TUF keys, `tuf-root.der`, `tuf-targets.der`, `tuf-snapshot.der`, `tuf-timestamp.der`); a key inside the checkout is refused. The local master copy of the repository is `%LOCALAPPDATA%\papote-release\repo`, beside `installers\` and `plugins\`.

The live repository is served by Caddy from `/var/www/releases` on the release server, at `https://papotelabs.com/releases/` and `https://51.79.72.130/releases/` (a short-lived Let's Encrypt certificate for the IP address). The website is at `https://papotelabs.com`, from `/var/www/papote`. 
**Built 2026-12-04, not yet run against the server (the person runs it next):** `server-setup [--keep-key]`, the server-side timestamp job. The person runs `node tools/release/release.mjs server-setup` from Git Bash; it:

1. Checks locally that the key is the repository's **timestamp** key and no other role's (root, targets, snapshot, a stranger's key or a non-key is refused before anything is sent). `--keep-key` updates the rest and leaves the key already on the server.
2. Sends the workspace sources (the working tree, uncommitted changes included; a known gap: `build` and `release.sh` hold that a release is a commit, but `server-setup` still ships whatever the tree holds) and builds `papote-publish` on the VPS with rustup (Rust from `rust-version`), installed at `/usr/local/bin/papote-publish`.
3. Creates the system user `papote-release` and puts the key at `/etc/papote-release/tuf-timestamp.der` (file 0600, folder 0700), sent over ssh stdin: no temporary copy on either side.
4. Makes `/var/www/releases/metadata` setgid, group `papote-release`, with group write, and adds `ubuntu` to that group.
5. Installs `papote-timestamp.service` and `.timer` (daily, randomized delay of up to an hour, persistent). The service is hardened (write access only to the metadata folder, no network) and runs `refresh --only timestamp` under `flock` on that folder.
6. Runs the job once and checks that the server's timestamp version went up.

`upload` takes the same `flock` for the metadata and feeds, and refuses to move them if the job re-signed `timestamp.json` since `upload` read it: it says to run `upload` again, so the job's newer timestamp is never rolled back. The metadata writes of `papote-publish` are atomic (`crates/papote-artifacts/src/ops_refresh.rs`, `write_atomic`), because Caddy serves the folder while the job runs. The README's "The server's timestamp job" has the undo steps. Until the setup has run, the person must run `refresh --only timestamp` at least every 6 days.

**The download page, built 2026-12-04.** `https://papotelabs.com/download/` (`/var/www/papote/download/index.html` on the VPS; neither it nor the site's `index.html` is in the repository) reads `/releases/updater/stable/latest.json`, takes the `windows-x86_64` installer URL and moves it onto the origin the page was loaded from, so the IP mirror serves its own copy. It shows "Papote <version>" and starts the download on Windows, with a button as fallback; other systems are told Windows only for now. Every stable release published with `release.mjs publish` and `upload` is therefore what the site offers, with no server change. The landing page says "For Windows · free to use".

## Plugin updates
- **Discovery:** at start, daily, and on demand (Check now). At boot every plugin-update piece of news folds into the one digest toast of Papote's own update: security fixes and withdrawn versions named first, then plain offers. News that arrives later in the session gets a separate toast (security, withdrawn). Offers the policy will apply itself are left out of the digest. Marketplace shows an **Updates** strip above its cards. Agents may propose an update card, never apply it.
- **Compatibility:** an offer fits only if the version's `papote` range accepts the running Papote and the plan has no blocking `problems` (required plugins, dependents).
- **Scope:** one version of a plugin per instance, added per workspace.
- **Undo:** the previous version is kept; Undo reinstalls it (refused `undo-breaks` when a found plugin requires the active version at a range the kept one leaves).
- **Permissions:** added ones always ask, even under auto-update.
- **Policy** (instance-wide, in Advanced › Plugin updates): `ask` (default), `patch-security`, `all-compatible`, `never`.

## Installed plugins
### What ships inside the app
The desktop release carries 15 plugins as an offline export, registered as the saved `built-in` source (see The built-in source below): files, git, wiki, claude, diagrams, mockups, screenshot, dashboard, browser, security, rust, typescript, docker, terminal (experimental), monitor. They are ordinary installed plugins: removable, and updated from the catalogue once it is reachable (a newer catalogue version wins by version). No plugin is added to a new workspace by default; plugins are added on demand. The installer is bigger, and the copies age until the first catalogue contact. In a debug build the repository's `plugins/` folder is read as local plugins instead ([[Plugin runtime]]).

### Where they live
Under the data folder (`app.papote`; a debug build uses its `dev` subfolder, [[Backend design]]):

```
plugins/
  installed.json          the record: per plugin active, previous, per version origin, checksum, installedAt
  sources.json            the saved sources and the update settings
  <id>/<version>/         the unpacked, verified package; read-only
plugin-sources/<source id>/  root.json, tuf-state/<root8>/, index.json, logos/<sha256>
plugin-incoming/<pid>-<n>/   candidates being read or downloaded
plugin-dev/<id>/<pid>-<n>/   copies plugins run from
plugin-data/<workspace>/<plugin id>/   a plugin's data (${data}), outside the versioned copies
```
- A package is never edited: an update unpacks the new version beside the old and swaps. The previous version is kept for Undo, older ones are pruned.
- `plugin-sources/` sits beside `plugin-dev/` and `plugin-incoming/` because `InstalledStore::sweep` removes every folder of `plugins/` that `installed.json` does not name, at each load.
- Which workspaces have a plugin added stays in `workspace_plugins`, not in `installed.json`. Pin is not recorded.

### The installer's core
Pure rules and types: `crates/papote-core/src/plugin/install.rs`, `install_plan.rs`. Disk work: `crates/papote-plugin-host/src/installed/` (`InstalledStore`); loading: `catalog.rs`.
- **`installed.json`:** each plugin records `active`, `previous` and, per version, `origin` (`file { path }`, `source { id, keyFingerprint }` or `recovered`), `checksum` (the package file's SHA-256 when known, else the unpacked tree's) and `installedAt`. Version files are read-only; folders are not, so a version can be removed. The record is written to `installed.json.tmp`, then renamed.
- **A bad record** (does not parse, breaks its invariants, or missing while version folders exist) is set aside under the first free name (`installed.json.bad`, `installed.json.bad.2`, …, so none replaces another) and only then rebuilt on disk from the folders: the highest version is active, the next kept, origin `recovered`. If the set-aside fails, the original stays as it is and the rebuild serves this run only. **A record that cannot be read** (held by another program, a lost permission) is not a bad record: the read is retried 5 times, 60 ms apart, and if it still fails the plugins are rebuilt **in memory only**: nothing is written, nothing is swept, and install, Undo and remove refuse ("nothing was changed") until the record can be read. Each load sweeps `.staging`, `.trash`, the temporary record and any folder or version the record does not name.
- **Plan, then apply.** `plan` returns an `InstallPlan`: `kind` (`new`, `update`, `reinstall`, `downgrade`, by semver), `replaces`, `checksum`, `permissions` (`added` and `removed`, the block the cards draw, and `addedItems` and `removedItems`, the requested items themselves as written, sorted, so a glob an update adds is never missed; all against the replaced version), `powers` (what the new version can do beyond its permissions, below), `conflicts` (inform, never block), `shadowedByLocal`, and `problems` that block (`incompatible` or `unreadable-papote-range`, `requirement`, `breaks-dependent`). `apply` reads the package again; it is refused `changed` unless the plan is the one shown. It moves the package into `<id>/<version>/` (a rename, or a copy through `.staging` across volumes; a Reinstall's old folder is set aside in `.trash`), marks the files read-only and writes the record. A failure before the record puts the old folder and the package back.
- **Powers beyond permissions** (`PowerChanges`, `crates/papote-core/src/plugin/install_powers.rs`, `bindings/PowerChanges.ts`): none of this is in the grant, so a reload or an update would put it in force unseen. The plan lists, against the replaced version (for a new install, everything the version has): `agentsAdded` (agent file globs), `noteChanged` (its `note`, which goes into every agent's instructions), `confirmRemoved` (tools whose `confirm` mark went down in size, large to medium, or was dropped; a stricter mark is not listed), `slotsAdded` (contributions to other plugins' slots), `sensitiveDropped` (settings no longer marked `sensitive`: a value read from the settings file then applies with no approval), `actingViewsAdded` (views newly marked `actsForPerson`), `linksAdded` (`shell.link` schemes), `fenceLangsAdded` (`shell.fence` languages) and `globalKeysAdded` (`shell.command` ids whose keys fire while Papote is not in front). Any of them keeps an update from being applied by the policy, and the update's review lists each (`InstallSections.tsx`).
- **Undo** swaps `active` and `previous`: refused `no-previous`, `not-installed` or `undo-breaks`.
- **Uninstall** removes every version: refused `in-use` while workspaces have the plugin added. `PluginGateway::hold_for_uninstall` holds every workspace's plugins until the removal is in force, so no add slips in (`plugin.add`, `plugin.remove` and `workspace.delete` are `-32003` meanwhile).
- **Loading:** `papote-server` reads the local folders, then each installed plugin's active version. A valid local plugin with the same id **shadows** the installed one (not loaded; the boot log says so). An installed folder whose `plugin.json` names another id or version is refused. `PluginView.origin` is `{ kind: "local", shadows }` or `{ kind: "installed", origin, installedAt, previous }`.
- **Running:** installed plugins start from a dev copy (`plugin-dev/`), so the version folder is never held by a process and Undo, a prune or a removal never meets a locked file on Windows ([[Plugin runtime]]).
- **In force without a restart:** after an install, Undo or uninstall, `PluginHost::swap_installed` swaps the catalogue entry and `PluginGateway::installed_changed` puts it in force as a Reload does. The answer's `ungranted` lists, per workspace, what the new version asks beyond the grant (the shell confirms with `plugin.grantNew`). Every window gets `plugin.installedChanged { plugin, change, version }`, and `plugin.reloaded` when what runs changed. A change is answered as made once its files and record are written: if putting it in force then fails, that is one of the answer's `warnings` (and logged), never a failure, and every window is still told `plugin.installedChanged`. `plugin.uninstall` takes the same install lock as an install, so it waits for an install under way to be in force. An install adds the plugin to no workspace: that stays `plugin.add`.
- **`plugin.installed`** (`{}` → `{ plugins: InstalledEntry[] }`, each with `id`, `active`, `previous`, `versions`, `shadowed`).

```mermaid
flowchart LR
    A[Pick a folder or a zip, or download from a source] --> B[Check checksum, signature, compatibility]
    B --> C[Permissions diff: person confirms]
    C --> D[Unpack to a temp folder]
    D --> E[Move to plugins/id/version/]
    E --> F[Record in installed.json]
    F --> G[Add to a workspace: plugin.add]
```

### Local folders
A saved source of kind `local-folder` is for developing a plugin: unsigned, read in place, never carries a badge. Added in Marketplace › Advanced › Add a source, or by choosing **Use this folder while I develop it** when installing a folder. A folder is one plugin (it holds `plugin.json`) or several (`<folder>/<plugin>/plugin.json`).
- **Added by an agent** (built 2026-12-08): `papote.add_plugin_source` adds a folder of the conversation's workspace (by default its own power plugin, `.papote/plugin`) after the person confirms a card that names the folder and its plugin, and `papote.reload_plugin_source` reads it again, as Reload does. Never a folder outside the workspace, a URL or a repository ([[Core tools and cards#`papote.add_plugin_source` and `papote.reload_plugin_source`]]).
- Its plugins carry a **local** origin badge. A local plugin with the id of an installed one **shadows** it; the installed one returns when the folder goes.
- **A network path is refused** before any disk access (it would send the person's NTLM credentials to that host, [[Threat model]]): `plugin.sourceAdd` and `plugin.sourceProbe` answer `bad-address` (`-32002`) for a folder starting with two separators. A saved one, written by hand or from before the check, breaks the file's rules: `sources.json` is unreadable and handled as any file that breaks its rules, under `sources.json` below (kept as `sources.json.bad`, or the first free `.bad.2`, …; the defaults used). The start-up read of local folders skips such a path with a log line as well (`local_sources.rs` `sync_local_folder`).
- At start the enabled saved folders join `--plugins-dir` as plugin folders. `plugin.sourceAdd`, `plugin.sourceUpdate { enabled }` and `plugin.sourceRemove` put a folder's plugins in the catalogue or take them out with no restart, sending `plugin.reloaded` per plugin.
- `plugin.sourceReload { id }` rereads a folder, adds what is new and rereads what was there: `{ plugins: PluginReload[], refused: string[] }`. It refuses a source that is not a local folder (`-32602`) or is off (`unknown-source`). New permissions are confirmed with `plugin.grantNew`. It then sends `plugin.sourcesChanged`. Dev copies and Reload: [[Plugin runtime]].
- `--plugins-dir` folders and the debug build's repository `plugins/` are listed after the saved ones as **derived** rows (`derived: true`, ids `command-line`, `command-line-2`, …): not movable, removable or switchable; Reload works. Each folder's path is cleaned (`plugin_dirs`, `clean_dir`: made absolute, `.` and `..` removed, no `\\?\` prefix), so the row reads `C:\projects\papote\plugins`.
- **Saved folders may be nested in each other** (`plugins/` and `plugins/foo`). A catalogue entry records every saved folder that lists it; a folder listed twice at start is one entry, and `plugin.sourceRemove` of one folder drops an entry only when no other saved folder lists it. Paths are compared ignoring case on Windows.
- `plugin.sources` shows a saved folder `ok` with `pluginCount`, or `unreachable` ("This folder is not there.").
- **`lastChecked` of a local folder** (derived and saved rows) is when the server last read the folder: at start-up, on Reload, and when a saved folder is added or turned on. The server keeps it in memory per folder path and does not write it to `sources.json`, so it resets at restart. Background checks skip local folders.

### Installing from a folder or a zip
**Install from folder or zip…** in Settings › Marketplace's search row (`ui/settings/InstallPicker.tsx`). In the desktop app it opens the system dialog through `@tauri-apps/plugin-dialog` (`capabilities/default.json` grants `dialog:allow-open` only) as a menu of **Folder…** and **Zip…**; in a browser, Papote's own `ui-file-dialog`, browsing the server's machine.
- **A folder** asks **Use this folder how?**: **Install a copy** (a snapshot goes into `plugins/<id>/<version>/`) or **Use this folder while I develop it** (a local-folder source). A zip is always installed as a copy.
- **Reading a package** (`crates/papote-plugin-host/src/installed/package.rs`, `unzip.rs`): into `<app data>/plugin-incoming/<pid>-<n>/`, on the same volume as `plugins/` so the install is a rename. A zip's SHA-256 is the checksum. Every zip entry is checked before it is written and refused as `unsafe-entry` with a `kind`: `outside` (absolute, a drive, `..`), `link`, `device`, `bad-name` (`:`, `\`, `<`, `>`, `"`, `|`, `?`, `*`, any control character, a Windows device name, a part ending in a dot or a space), `duplicate`. The bytes written are counted, not the sizes declared: `MAX_PACKAGE_BYTES` 512 MiB unpacked, `MAX_PACKAGE_ENTRIES` 20,000 (`too-large`, `too-many-entries`).
- `plugin.json` must be at the root, or inside the one top folder that is all the zip holds (else `no-manifest`). Finder's `__MACOSX/` and `.DS_Store` entries are skipped first.
- **Only what `plugin.json` names is taken**, from a folder and a zip alike (`crates/papote-plugin-host/src/named_files.rs`): the manifest, the component or the native program and its argument files, views, logo, screenshots and images of `about`, guide, agent files, plus `README.md`, `GUIDE.md` and `THIRD-PARTY-NOTICES.txt` when present. A named file that is missing is `missing-file { path }`; a link leading outside is `unsafe-entry` `link`.
- **The `papote` range** of the manifest ([[Plugin manifest]]) is checked by the plan (`incompatible` blocks) and at every load and Reload. The manifest's range counts over a source's. The version checked is `PAPOTE_VERSION`.
- **Trust:** an unsigned plugin from a file is allowed. It carries the **From a file** badge and the confirmation says no publisher vouches for it. Origin recorded: `file { path }`, absolute. Nothing but the person's judgement stands behind it.
- **Reinstall and downgrade:** the same version is offered as Reinstall, an older one as Downgrade, with a confirmation. A newer one is an update, with the previous version kept for Undo. If a source offers the same id, the card says **Also available from <source>**; the source never replaces a file install by itself.

| Method | Does |
|---|---|
| `plugin.installPlan { path, mode }` | Reads and plans. Answers `planId`, `expiresInMs`, `expiresAt`, `plan`, `details` (as `plugin.details` builds it) and `logo` inline. `mode: "develop"` is refused `not-built`; the shell adds a local-folder source with `plugin.sourceAdd` instead. A network `path` (two leading separators, `\\?\` forms included) is refused `-32602` before any disk access, and so is a relative one (it would be read from the server's working folder, not the person's; on Windows `/x` and a bare device name count as relative). `expiresInMs` is how long from the answer the plan is kept (10 minutes, `PLAN_TTL`): the install view counts down from it, from the time the answer arrived. `expiresAt` is the **server's** clock, not to be compared with the browser's (a hosted server's clock may differ) |
| `plugin.install { planId }` | Applies the plan exactly as shown; used once (`plan-expired` after) |
| `plugin.undoInstall { plugin }` | Undo |
| `plugin.uninstall { plugin }` | Uninstall; `in-use` while a workspace has the plugin added |

Plans are kept for 10 minutes, at most 8, the oldest dropped first (`install_pending.rs`). Methods: `crates/papote-server/src/install_methods.rs`, types in `install_rpc.rs`. A refusal is `-32002` with `InstallRefusalData` (an `InstallRefusal` or a `PackageRefusal`, tagged by `reason`).

**The shell** (`shell/src/`): the install view is `/settings/marketplace/install/file?ws=<ws>` ([[URL format]]); it names no plan (the plan is kept in memory, `state/pluginInstall.ts`), so a page opened afresh says "Nothing to install". It shows the logo, the **From a file** badge, the button of the plan's kind (**Install**, **Update to X**, **Reinstall**, **Downgrade to X**; off while `problems` block it), the blocking problems, notes for `shadowedByLocal` and `conflicts`, **Permissions** (added ones marked "new in X"), **Dependencies** and **Details**. A refusal takes the view's place with its sentence (`state/installStrings.ts`). The confirmation (`InstallConfirmDialog.tsx`) offers **Install** and, for a new plugin, **Install and add to <workspace>** (`plugin.install`, then `plugin.addPlan`, then `plugin.add` at once if nothing new is asked, else the Add dialog). A toast with **Undo** follows an update, reinstall or downgrade; `ungranted` goes to `GrantNewDialog`. An installed plugin's store page has **Uninstall…**, off with a reason while any workspace has it added (read from `WorkspaceEntry.plugins`). A removed plugin is published as `set ["plugins", <id>]` with `null`; `PluginsSnapshot.plugins` is `{ [key]: PluginView | null }`.

## Sources and the remote catalogue
A **source** is a place plugins come from, saved in `sources.json`, in priority order. The first four kinds below are TUF repositories and differ in label, default text and whether the address is a URL or a folder.

| Kind | What |
|---|---|
| `papote-catalogue` | The default; one; can be turned off, never removed. Its address and root come from the build |
| `company-copy` | A copy of a repository on the company's host (https), with its own root |
| `community-registry` | Another published repository (https) |
| `offline-export` | A folder holding a repository, made by `papote-publish export` |
| `local-folder` | Not a TUF repository; see Local folders above |

### `sources.json`
`<data>/plugins/sources.json`, written to `sources.json.tmp` then renamed, under one lock. A file that does not parse or breaks its invariants is kept as `sources.json.bad` (the first free `sources.json.bad.2`, … when one is there, so a second bad file never replaces the first) and the defaults are used (the Papote catalogue alone, on), with a warning in the log and on the boot screen. A file that cannot be read at all (locked, a lost permission) is **not** set aside: a read serves the defaults with a warning and sweeps nothing, and a change is refused ("nothing was changed"). Types: `crates/papote-core/src/plugin/` (`sources.rs`, `sources_edit.rs`, `sources_view.rs`); store: `crates/papote-plugin-host/src/sources.rs`.

```json
{
  "version": 1,
  "updates": { "policy": "ask", "checkAtStart": true, "checkDaily": true },
  "sources": [
    { "id": "acme", "kind": "company-copy", "name": "Acme internal",
      "address": "https://plugins.acme.example/papote",
      "rootFingerprint": "4f9a 33c1 …", "channel": "stable", "enabled": true,
      "badge": "Acme", "lastChecked": 1795597920000, "unreachableSince": null, "problem": null },
    { "id": "papote", "kind": "papote-catalogue", "name": "Papote catalogue",
      "channel": "stable", "enabled": true, "badge": "Papote",
      "lastChecked": 1795597920000, "unreachableSince": null, "problem": null }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | A slug of the name, `-2`, `-3` when taken. Reserved: `papote`, `local`, `file`, `builtin`. Never changes; `installed.json` and `plugin-sources/` name it |
| `kind` | As the table above |
| `address` | An https URL (plain http is refused) or an absolute folder path. Not stored for the catalogue (the build gives it). Not editable: remove the source and add it again |
| `rootFingerprint` | The fingerprint of the root the person confirmed; the root itself is `plugin-sources/<id>/root.json` |
| `channel` | `stable` (default) or `beta`; per source |
| order | The array's order is the priority: the first source wins |
| `enabled` | Off: not read, not listed, not updated from; its installed plugins stay |
| `badge` | The name shown as the origin badge of every plugin from the source; `null` for none. Never on a local folder (`badge-not-allowed`; one written by hand is dropped on read) |
| `lastChecked`, `unreachableSince`, `problem` | Set by checks, in milliseconds. `problem` is `unreachable`, `expired`, `untrusted` or `null`. `unreachableSince` is the first failure of a run and clears at the next success |
| `updates` | `policy` (`ask`, `patch-security`, `all-compatible`, `never`), `checkAtStart`, `checkDaily` (both default on) |

The catalogue entry is re-added last when missing, with its name, badge, address and fingerprint reset. At start, folders of `plugin-sources/` that no source names are removed. Reserved names and badges: `Papote`, `Local`, `From a file`, `Built in`, "Papote catalogue" (compared ignoring case, spaces and punctuation). Name at most 60 characters, badge at most 30.

### The Papote catalogue source
One repository holds releases and plugin packages, so the catalogue's addresses are the release repositories': the same list as the app's updater (Papote updates below), `crates/release-repositories.json`, read through `papote_core::release_repositories`, or `PAPOTE_RELEASE_URL` at build time, which replaces the whole list with its one address (https only). **Built 2026-12-04.** Decided by the person:
- **Debug builds ignore the list** unless `PAPOTE_RELEASE_URL` is set, so a dev server never browses the real catalogue; the row then says "This build has no catalogue address." Release builds read the list. In a debug server `--catalogue-url` comes before `PAPOTE_RELEASE_URL`. A bad list or override is logged on stderr (`papote-server: the Papote catalogue has no address: …`) and the row says "no catalogue address", so a debug `--catalogue-url http://…` now shows that, not "unusable".
- **The addresses are mirrors** (`crates/papote-server/src/catalogue_mirrors.rs`). `CatalogueConfig.addresses` is a `Vec<String>`; the row shows the first. The source check and the plan (`plugin.sourcePlan`) try each address in order: any error (unreachable, the transport's 15 s timeout, metadata that fails verification or has expired) falls through to the next, and the first verified answer stops. The metadata is always checked against the embedded root and the saved TUF state, whichever address served it, so a mirror needs no trust. When all fail, the row shows the first address's error, and each failure is logged as `papote-server: plugin source <id>: <address>: <error>`. Other sources have one address and go through the same code.
- **Packages** come from the repository the plan's metadata was opened from. **Logos** come from the address that last answered for that source (kept in memory only); before any check since the server started, from the addresses in order. A logo is always checked against the length and SHA-256 of the verified index.
- Any non-https address makes the row "The catalogue address is unusable: …".

Its `root.json` is embedded from `PAPOTE_CATALOGUE_ROOT` (a path, at build time) by `papote-server`'s `build.rs` (`crates/papote-server/src/catalogue.rs`). A debug build takes `--catalogue-url` and `--catalogue-root <file>`, each replacing only its part; a release build refuses them, as it refuses `--allow-origin`. A root file named but unreadable fails the start. With no address the source is `not-configured` ("This build has no catalogue address."); with no root, "This build has no catalogue root to trust."; a non-https address says why. Turning off or changing the channel works; renaming or rebadging it, or removing it, is refused `built-in`.

### Trust, fingerprint and badges
- **One key per source.** Papote verifies a source's metadata from its trusted root (root, timestamp, snapshot, targets) and takes the source's targets key as vouching for every package in it. A mirror needs no trust of its own: a copy of a repository verifies against the original's root.
- **The person confirms the root**, not a bare key. Adding a source gives Papote the repository's `root.json`: a file the person picks, or fetched from `<address>/metadata/1.root.json` (trust on first use). Papote shows its **fingerprint**: the SHA-256 of the root's targets-role key ids, sorted and concatenated, shown as 16 groups of four hex digits (`root_fingerprint` in `client/`). It names the key, so a root version bump that keeps the key keeps the fingerprint.
- **Root rotation** (a newer root signed by the old one) is followed through the TUF chain with no re-confirmation; the next install records the new fingerprint.
- **The badge follows the root.** A source whose metadata verifies against the Papote catalogue's root (an offline export of it, a company copy, the built-in plugins) shows **Papote**; a source with another root cannot take that name. A source with a badge asks for a confirmation when added or rebadged: "Every plugin from this source will show 'Acme'. Continue only if you trust whoever runs it." A plugin cannot claim a badge.
- **`installed.json`** records `origin: source { id, keyFingerprint }`. A removed source's id may be reused; the fingerprint tells them apart.
- **https only** for remote sources, and Papote's https client also trusts the OS certificate store (reqwest `rustls-tls-native-roots`), so a company copy behind an internal CA works.

### The index of a source
A card needs name, description, category, publisher, keywords and logo before any download. They are custom fields of the package's target, so a listing is the TUF load itself (timestamp, snapshot, targets, cached in `tuf-state`) with no second fetch, and `add-plugin` writes them from the zip's own `plugin.json`, so they cannot drift from the package.

| Custom field | From | For |
|---|---|---|
| `name`, `description`, `category`, `publisher` | `plugin.json` | the card |
| `keywords` | `plugin.json` | the search |
| `logo` | the target name of the logo | the card's logo, fetched lazily, verified, cached in `logos/` |
| `icon` | the manifest's `icon` | the card's tile when there is no logo or mark |
| `mark` | the manifest's `mark`, as JSON text (its floats are refused by canonical JSON) | the card's tangram tile ([[Plugin manifest]]); dropped without failing the card when it breaks the manifest's rules |
| `published` | the time of `add-plugin` | Recently updated |
| `security` | `add-plugin --security` | "patch and security only"; the strip's flag |

- **The card is a preview.** The install view shows the package's own manifest. A card that disagrees with the package on `id` or `version` refuses the install (`package-mismatch`).
- **Client** (`crates/papote-artifacts/src/client/`): `HttpsTransport` is a tough transport over the workspace's reqwest: https only, at most 3 redirects (all https), 15 s per request, user agent `Papote/<version>`, 403, 404 and 410 read as file not found; plain http only to loopback, in tests. `SourceClient::refresh` loads against the trusted root with tough state in `plugin-sources/<id>/tuf-state/<root8>/` (`root8` is the first 8 bytes of the root's SHA-256, hex); a rollback is refused.
- **`index.json`** (format 1, written atomically): `checked`, `channel`, `rootFingerprint`, `madeOn`, `plugins`; each version has its package and logo target, length and SHA-256. One entry per `plugins/<id>/<version>/<file>.zip` on the channel; yanked versions are hidden and kept in a `yanked` list; a version folder with two zips or an unreadable record is left out, and so is a version whose `papote` range cannot be read (not text, or over 200 characters): a malformed range never reads as "fits every Papote". Card limits: name 64, publisher 64, keywords 10 of 32, description 500, category 64; an absent, over-long or non-text field is dropped.
- **The offered version** is the highest by semver whose `papote` range accepts the running Papote. Pre-releases order by semver precedence: numeric identifiers as numbers (`beta.2 < beta.10`), a pre-release below its release, build metadata ignored (`papote-core/src/plugin/semver.rs`, used by `remote.rs`). If versions exist but none fits, the newest is listed `incompatible` ("Needs Papote 0.5 or later") and Add is off.
- **Most used** has no data: a static repository counts nothing. **Recently updated** sorts by `published`.

### Checks and states
Checks run at server start (after `boot.ready`, when `checkAtStart`), daily (`checkDaily`), after a source is turned on or changes channel, and on `plugin.sourceCheck { id? }`. Sources are read in parallel, at most 4 at once, never the same one twice; a failing source never blocks another. Off sources, an unconfigured catalogue and saved local folders are skipped. A source other than the catalogue is read against `plugin-sources/<id>/root.json`; missing or a fingerprint mismatch is `untrusted`. Code: `crates/papote-server/src/source_checks.rs`, `crates/papote-core/src/plugin/sources_check.rs`.

| State | Cause | Marketplace |
|---|---|---|
| `ok` | loaded and verified | lists it |
| `unreachable` | DNS, connection, TLS, timeout, an HTTP error, a missing folder, a failure of the local state folder | notice: its plugins are not listed, except those installed |
| `expired` | the signed metadata's expiry has passed (the timestamp lapses 7 days after the last `refresh`) | notice: nothing can be installed or updated until its publisher renews the signatures |
| `untrusted` | a signature or the root does not verify, a version goes backwards, the root changed, a wrong hash | notice, same shape; stays until the person removes the source or it verifies again |
| `not-configured` | the catalogue in a build with no address | none |
| `off` | `enabled: false` | none |
| `checking` | never checked | none |

- **A source with a problem lists no new plugin**, not even from `index.json`, which is not used to offer installs or updates. What stays is the person's own: installed plugins from it, shown with a problem tag (`stale: true`), running as before.
- **Offline:** with every source unreachable, installed plugins keep running; only installs and updates from sources wait. Install from a folder or a zip works. Nothing in the app waits for a source.
- **Expiry of a folder source:** timestamp and snapshot expiry are **not enforced** (an export would lapse in a week); rollback protection stays, and root and targets expiry still apply, so an installed offline copy reads for about a year. Its row says "made on <date>" (the timestamp expiry minus 7 days, carried in the row's `since` field). https sources enforce every expiry.
- **Nothing raises a toast for a source going unreachable.**

### Priority, shadowing and the card
- **Priority:** when several enabled, healthy sources offer the same plugin id, the one higher in the list wins for browsing and new installs. The card shows the winner's version, source and badge, and **Also in <source> <version>** for each other offer. Versions are never compared across sources.
- **An installed plugin updates from its own source only** (`origin.source.id`), whatever the order says. If that source is off or removed, the card says so and offers nothing. A plugin installed from a source that still lists it shows that source's card.
- **Installed from a file:** the card says **Also available from <source> <version>**; **Install from <source>…** switches it, as a normal plan for the source's package (update, reinstall or downgrade by version, with its confirmation and Undo); the origin then becomes `source`.
- **Local folders** shadow an installed plugin of the same id; an update of a shadowed plugin is still offered and applied, and the local copy keeps running.
- Removing a source deletes its `plugin-sources/<id>/`; plugins installed from it stay.

### Methods and notifications
All instance-wide; a refusal is `-32002` with `reason` (`InstallRefusalData`, `SourceRefusal`); a disk failure is `-32603`. Types: `crates/papote-server/src/sources_rpc.rs`, `source_add_rpc.rs`, `remote_rpc.rs`, `source_install_rpc.rs`; listed in [[Backend design]].

| Method | Params | Result, errors |
|---|---|---|
| `plugin.sources` | `{}` | `{ sources: SourceView[], updates: PluginUpdateSettings }`. `SourceView` has `id`, `kind`, `name`, `address`, `channel`, `enabled`, `builtIn`, `derived`, `badge`, `rootFingerprint`, `state`, `since`, `lastChecked`, `pluginCount`, `message`. Order is priority |
| `plugin.sourceProbe` | `{ kind, address, root?: string }` | `{ fingerprint, rootVersion, rootExpires, fetched, suggestedName, badge, problem, message, pluginCount }`. Reads the root (the given text, or `<address>/metadata/1.root.json`, at most 1 MiB) in a temporary folder and saves nothing. `bad-address`, `source-unreachable`, `not-a-repository` |
| `plugin.sourceAdd` | `{ kind, name, address, rootFingerprint?, root?, channel?, badge?, confirmBadge? }` | the `SourceView`, then `plugin.sourcesChanged` and a background check. The root is read again: a different fingerprint is `root-changed { fingerprint }`. Also `duplicate { id }` (addresses compared trimmed of trailing `/` or `\`, ignoring case), `name-reserved`, `bad-name`, `badge-needs-confirmation`, `badge-not-allowed`; the catalogue kind is `-32602`. A new source goes last, a local folder first. `root.json` is written before `sources.json` |
| `plugin.sourceUpdate` | `{ id, name?, enabled?, channel?, badge?, confirmBadge? }` | the `SourceView`; not the address or the root |
| `plugin.sourceMove` | `{ id, before: string \| null }` | `{ order }`; derived rows are not movable |
| `plugin.sourceRemove` | `{ id }` | `{ installedFrom: PluginId[], warnings }` (plugins whose active version came from it); `built-in` for the catalogue |
| `plugin.sourceCheck` | `{ id? }` | `{}` at once; unknown id is `unknown-source` |
| `plugin.sourceReload` | `{ id }` | see Local folders above |
| `plugin.remoteList` | `{}` | `{ plugins: RemotePlugin[] }`, sorted by id, merged by priority (below) |
| `plugin.remoteLogo` | `{ source, plugin, version }` | `PluginAssetResult \| null`, downloaded from `<address>/targets/<target>`, length and SHA-256 checked against `index.json`, kept in `logos/<sha256>` and checked again on read; limits as `plugin.asset` (2 MiB, 512 KiB for SVG). A source with a problem serves only logos already kept |
| `plugin.sourcePlan` | `{ source, plugin, version? }` | as `plugin.installPlan` plus `source`, `origin { kind: "source", id, keyFingerprint }` and `replacesOrigin` |
| `plugin.updates` | `{}` | `{ offers: UpdateOffer[], withdrawn: WithdrawnVersion[], checkedAt, settled }` |
| `plugin.updateSettings` | `{ policy?, checkAtStart?, checkDaily? }` | `PluginUpdateSettings` |

**Notifications** (to every connection): `plugin.sourcesChanged {}` (read `plugin.sources` and `plugin.remoteList` again), `plugin.updatesChanged { count }`, `plugin.autoUpdated { plugin, name, from, to, source, change, security }`, and `plugin.installedChanged`, `plugin.reloaded`.

**`RemotePlugin`** (`crates/papote-core/src/plugin/remote.rs`): the card of the version listed (`id`, `name`, `description`, `category`, `publisher`, `keywords`, `mark`), `version`, `published`, `security`, `papote`, `compatible`, `source`, `offers: [{ source, version, compatible }]` (priority order, healthy sources only), `hasLogo`, `stale`, `localCopy`, `installed: { version, origin, update } | null`. Within a source the version listed is the highest that fits, else the newest with `compatible: false`. **Healthy** means the row is `ok` and its `index.json` is for its current channel.

### Installing from a source
1. The person opens a remote plugin: `/settings/marketplace/install/<source id>/<plugin id>?ws=<ws>` (five segments; `file` is a reserved id; never a plan id). A card's **Add to <ws>…** on a plugin not installed opens this page.
2. **`plugin.sourcePlan`** (`crates/papote-core/src/plugin/source_install.rs`, `papote-plugin-host/src/installed/package.rs`, `papote-artifacts/src/client/download.rs`): a source that is off or not configured is refused first; one recorded unreachable, expired or untrusted gets a fresh load and is refused with the current problem only if that fails; then a fresh TUF load, and the download goes through verified metadata (`read_target`, so a yank or an expiry since the last check is seen), streamed into `plugin-incoming/`, length and SHA-256 checked; more than `MAX_PACKAGE_BYTES` is refused before the download. The package is then read through the zip path with origin `source`; its `plugin.json` must name the target's id and version. Without `version`, the highest that fits, else the newest (the plan then shows `incompatible`). A requested `version` must be semver, since it becomes a folder name of the install: one that is not is `not-offered`, even when the source's index lists it.
3. Refusals: `source-off`, `source-not-configured`, `source-unreachable`, `source-expired`, `source-untrusted`, `not-offered` (also a saved local folder), `yanked`, `package-mismatch { expected, found }`, `too-large`; an unknown source is `unknown-source`.
4. `plugin.install { planId }`, `plugin.undoInstall` and `plugin.uninstall` are as for a file. The confirmation names the source ("Signed by <name>'s key (4f9a…c21e)") and offers **Install** and **Install and add to <ws>**.
5. The view (`SourceInstallView.tsx`) shows **Downloading…** (no progress bar), then the install view of the package, or **Refused** with the server's message, **Back to Marketplace** and **Try again**.

### Updates and the policy
- **`plugin.updates`** computes the **offers**: for each installed plugin whose active version has `origin: source`, the highest version its own source offers (healthy, index matching the channel, fits the Papote range, not yanked) above the active one. Never for a file install, never a downgrade. `UpdateOffer { plugin, installed, offered, source, security, change: "patch" | "minor" | "major", activeYanked, automatic }`; `security` is true when any version in (active, offered] is a security release. `requires` and dependents are not resolved in the offer: the Update's plan refuses what does not fit. A local copy shadowing the plugin does not hide the offer.
- **Withdrawn:** an active version yanked with nothing newer is in `withdrawn: [{ plugin, version, source }]`; an active version yanked with an offer stays in `offers` with `activeYanked`. The card and strip warn "withdrawn by its source", with no Update where nothing newer exists.
- **`plugin.updatesChanged { count }`** (offers plus withdrawn) goes out when the set changes. Offers are recomputed after each source check, `plugin.install`, `undoInstall`, `uninstall`, `sourceUpdate` and `sourceRemove`. `settled` is false until the check at start has ended or been skipped, then true (always true while a flag keeps plugin updates off); `updatesChanged` is sent when it turns true.
- **`automatic`** is true when the policy will apply the offer: patch or security under Patch and security only, every offer under All compatible, none under Ask or Never. It is cleared when the plan was found to need the person (added permission, power, conflict), known only after the download. `UpdateOffer` code: `crates/papote-core/src/plugin/updates.rs`, `papote-server/src/updates_methods.rs`.

| Policy | Does |
|---|---|
| **Ask** (default) | offers listed and announced; applies nothing |
| **Patch and security only** | applies an offer that is a patch (same major and minor) or flagged `security`; the rest wait |
| **All compatible** | applies every offer that fits this Papote and the plugins around it |
| **Never** | nothing is applied and no toast is raised; the list still shows what is available |

- **Automatic application** (`crates/papote-core/src/plugin/auto_update.rs`, `papote-server/src/auto_updates.rs`) uses the same plan and install path as a manual Update, and happens only when the policy allows it, the plan has no `problems`, `permissions` adds nothing (`added` and `addedItems` both empty: an added glob counts), the plan's `powers` are empty and there are no `conflicts`, and no turn is in progress in any workspace where the plugin is added (`Engine::turn_in_progress_where_added`: a conversation `working` or `needs-you`, or driven by the loop; checked before the download and before installing, retried when a conversation is let go). A plan that needs the person stays an offer. One background task runs a pass after each recomputation, after `plugin.updateSettings` and when a deferred conversation is let go; automatic plans never enter the person's pending plans (a lock in `PendingInstalls` serialises them against manual installs). Nothing is applied before the first check after start.
- **It tells the person after:** `plugin.autoUpdated`, `plugin.reloaded` if what runs changed, `plugin.installedChanged`, then a bell entry of kind `plugin-updated` ("Files updated to 1.2.1 (patch)") with **Undo** (`plugin.undoInstall`).
- **The shell** (`shell/src/state/pluginUpdates.ts`, `updateRun.ts`, `updateStrip.ts`, `pluginUpdateNews.ts`; `ui/settings/UpdatesStrip.tsx`, `UpdateAllDialog.tsx`):
  - **Update** on a card or store page downloads the offered version through `plugin.sourcePlan`, then opens the confirmation, with the permission change listed ("new permission", removed ones, or "the same permissions as x"; the requested items as `plugin.json` writes them, which show a glob; and each power gained, `state/updateRun.ts` `addsPermission`, `UpdateDiffLines.tsx`), and an Undo toast afterwards.
  - The **Updates strip** lists each offer from → to, with security and withdrawn marked, and **Update**, **Update both** or **Update all** (also when only Papote's own update is pending). Update all downloads each offer in turn and shows one confirmation. **Decided 2026-12-08 (code being changed to match):** an offer whose plan adds a permission (a requested item included, `addedItems`) or a power is listed in that confirmation with what it adds: the new permissions, the requested items or globs and the powers, the same lines as the single-update confirmation (`UpdateDiffLines.tsx`). It has an **Allow** control per item, and **Allow all** when there are several. An allowed item joins the batch, and its grant is applied as the card's **Review update** applies it; one not allowed is left out and stays an offer. An offer that names a conflict or whose plan is refused is still left out, with its reason ("Review update" on its card for a conflict). The policy is unchanged: it never applies a permission-adding update on its own (Automatic application above). Installs run one after another (no all-or-none across plugins); a failure leaves the others installed and one Undo puts all back, last first. **Papote itself:** when Papote's own update is available (Papote updates, below), Update all lists it in the same confirmation ("Papote X → Y, restarts Papote"), and it runs after every plugin install has finished. If a plugin install fails, Papote's update still runs, and the toast names the failure before the restart. Undo all covers the plugins only. With the `updates` flag off, or a build that cannot update itself, the item is absent. The toast names every failure: one reads "1 updated; files failed: disk full", several "1 updated; 2 failed. files: disk full · security: offline" (`batchText` in `state/updateRun.ts`). It takes every pending update, however many: the server keeps every plan until it is installed or expires after 10 minutes (no cap since 2026-12-08, when a cap of 8 made the person click Update all several times). Offers with `automatic` are marked "applied by the update policy".
  - **News:** until `settled` (or a 45 s wait, `SETTLE_WAIT_MS`, for an older server) the shell tells nothing. The first release is one digest toast: security first, then withdrawn, then plain ("2 updates are available"; **Update now** calls `openUpdateAll` (`state/pluginUpdateNews.ts`) and opens Settings › Marketplace with the same Update all confirmation as the strip, Papote's own update listed first when it is on offer; it no longer updates the plugins and then Papote separately. When only Papote has an update, the same dialog opens in its Papote-only state ("Update Papote?", **Update and restart**). Without the plugin news wired, the button is **Update now** for Papote alone, or **View**); Papote's own update item waits for the same moment. `automatic` offers are left out of the digest and the security notice. Later news is split again, minus what the digest told, and told once per version per run; nothing under Never.
  - **Add a source** (`ui/settings/SourceAddForm.tsx`): kind, address or folder, root (a file picked and read in the shell, at most 1 MiB, or fetched), the probe's fingerprint box, channel, badge and its confirmation. **Edit…** on a saved source row changes its name and badge through `plugin.sourceUpdate` (not on the catalogue or derived rows; the badge is locked to "local" for a local folder and "Papote" for the catalogue's root). **Remove** asks first and names the plugins installed from the source, which stay.
  - **Marketplace cards:** one per plugin id, local and remote merged, with a source filter, Sort (Relevance, Recently updated, Name), a per-source count line and notices linking to Advanced.

### The built-in source
Checked against `tools/release-plugins/{plugins.json,build.mjs}`, `crates/papote-server/src/builtin_source.rs` and `crates/papote-app/tauri.conf.json`.

**The set.** `tools/release-plugins/plugins.json` is the one list (the 15 above); `list.mjs` refuses `demo`, `dice-faces`, repeats and bad ids.

**Making the export.** `node tools/release-plugins/build.mjs [--out] [--plugins] [--skip-build] [--require-keys]` runs as `beforeBuildCommand` of `tauri.conf.json` for the release test only, after the release cargo build and `rtk/fetch.mjs` and before `pnpm --dir shell build`. The production build runs it twice as steps of its own ([Production release script](#the-production-release-script)): `--build-only` with no key, then `--skip-build --require-keys --publish <papote-publish>` with the TUF key paths, which packs and signs and compiles nothing.
1. `pnpm --filter @papote/plugin --filter ./plugins/<id> … -r run build` builds the 15 (wasm backend with `cargo build --release --locked` against each backend's own `Cargo.lock`, through `PAPOTE_CARGO_LOCKED=1`; views with esbuild). Then each plugin's third-party notices are written into `../papote-target/builtin-plugins-work/notices/<id>-<version>.txt` (below); a failure fails the build.
2. Each is packed deterministically (`zip.mjs`) into the zip Install from zip takes: `plugin.json`, all of `dist/`, and each file the manifest names, as regular files inside the plugin's real folder only, plus its notices as `THIRD-PARTY-NOTICES.txt` at the zip's root (a plugin that has its own file of that name fails the build). A symbolic link or junction is never packed: a named file that is one fails the build, and one under `dist/` (or a `dist/` that is one) is left out.
3. A throwaway TUF repository is made in `../papote-target/builtin-plugins-work/repo`; `papote-publish add-plugin … --channel stable` adds each; `papote-publish export --plugins-only` writes `../papote-target/builtin-plugins/`. The script fails unless the export holds exactly the 15.

**Third-party notices of a plugin** (**built 2026-12-12**; decided by the person: each package carries its own, so a plugin installed or updated apart from the app keeps them). `tools/notices/plugin.mjs` lists, with their licence texts:
- the backend's crates when the plugin has `backend/Cargo.toml`: cargo-about 0.9.3 with the root `about.toml`, on the backend's own `Cargo.lock`, for `wasm32-wasip2` (Monitor's native backend: Windows x64). Papote's own `publish = false` crates (the plugin's, `papote-plugin-sdk`, `papote-plugin-common`, `plugins/shared/*`) are left out;
- the production npm packages of its `package.json` (`@types/*` left out), plus esbuild when there are any, whose helpers the bundle holds. Only Diagrams has some (Mermaid and its dependencies); a package the bundle tree-shakes away is still listed;
- nothing vendored: no released plugin copies a script, icon set or font. Browser's audit runs the server's axe-core, listed in the app's notices.

A plugin with none (Screenshot) gets a two-line file saying it holds no third-party software. `node tools/notices/build.mjs plugin <id>` or `plugins` makes them alone. The zip is published and exported as packed. The installed copy keeps it: `named_files.rs` takes it when present, as `README.md` and `GUIDE.md`.

**Keys.** `PAPOTE_TUF_KEY`, or per role `PAPOTE_TUF_{ROOT,TARGETS,SNAPSHOT,TIMESTAMP}_KEY`, are paths to Ed25519 PKCS#8 DER files (refused inside the checkout). With none, a throwaway dev key is made once in `../papote-target/builtin-plugins-work/dev-key/` and a warning printed: the bundle verifies against its own root and gets **no Papote badge**. `--require-keys` (or `PAPOTE_BUNDLE_REQUIRE_KEYS=1`) refuses the dev key; a real release passes the flag to its signing step.

**Bundling.** `bundle.resources` maps `"../../../papote-target/builtin-plugins"` to `builtin-plugins`, which the NSIS installer puts beside `papote-server.exe`. `node tools/release-test/release.mjs build` fails unless `../papote-target/release/builtin-plugins` holds the 15. `crates/papote-app/build.rs` makes an empty `../papote-target/builtin-plugins` when it is missing, because Tauri refuses a missing resource. Check an export: `node tools/release-test/bundle.mjs check [folder…]`.

**Registered at start.** `papote_server::builtin_source::register_at_start` (called from `plugin_sources()` in `main.rs`) does nothing in a debug build (`cfg!(debug_assertions)`). In a release build it saves a source: id `built-in`, name "Papote (built in)", kind `offline-export`, channel stable, on, address the `builtin-plugins` folder beside the executable, root the export's `metadata/1.root.json` kept as `plugin-sources/built-in/root.json`.
- A moved app rewrites the address; a new root replaces the old one and its trust state; the person's choices (off, order, channel) stay.
- `plugin.sourceRemove` works on it, and the next start registers it again. Turning it off sticks.
- It works with `remoteMarketplace` off: `start_source_checks` spawns one check of `built-in` at start when it is enabled. An install's origin is `source { id: "built-in", keyFingerprint }`. It adds no plugin to any workspace.
- The Docker image carries no such export (Hosted server updates, below).

## Papote updates
**Tauri's updater only** (`tauri-plugin-updater`, pinned `~2.12.0`: 2.13 and later need Rust 1.90, the workspace is on 1.89). It downloads the new signed installer, closes the app and installs it (Windows: NSIS, passive mode). It replaces the whole install, `papote-server` included. Gated by the `updates` flag (Experimental flags above). **Decided 2026-12-08:** it is also an item of **Update all** on the Updates strip, run last, after the plugin installs (The shell, above); the download comes first, then the install, which closes and restarts the app.

- **Signing:** the updater installs only builds signed with Papote's update key (minisign, Tauri's `signer`). The person generates it with `pnpm --dir shell tauri signer generate -w <path outside the repo>` and keeps the private key outside the repository; only the public key goes into `tauri.conf.json` (`plugins.updater.pubkey`, a placeholder in the repository; `pubkey` is the contents of the `.pub` file, not a path). The build reads `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; the default build fails without the first. The production release gives them to its `tauri bundle` step only, never to a compile step ([Production release script](#the-production-release-script)). With the placeholder, checking says "This build cannot update itself: Papote's update key has not been set."
- **Release repositories (a list).** **Built 2026-12-03.** The build holds a list of addresses, tried in order, not one. They are in `crates/release-repositories.json` (moved 2026-12-04 from `crates/papote-app/`), embedded once with `include_str!` in `papote-core` (`papote_core::release_repositories`: `REPOSITORIES_FILE`, `base_url`, `repositories`, `list_for_build`) and used by both the app and `papote-server`'s plugin catalogue (The Papote catalogue source above). The file is inside the Docker build context. Shape: `{ "repositories": ["https://papotelabs.com/releases", "https://51.79.72.130/releases"] }`. An unknown key is refused, and a test checks the shipped file. `PAPOTE_RELEASE_URL` at build time replaces the whole list with its one address, for the app and the server (blank counts as unset); `tools/release-test` is unchanged. **Debug builds** (`cfg(debug_assertions)`) of both ignore the list unless `PAPOTE_RELEASE_URL` is set, so a dev app never offers to replace itself with the release: the app says "No release repository is configured."; release builds read the list (decided by the person, 2026-12-04). Rules per entry: https, no query or fragment, no user name or password; a duplicate is tried once; one bad entry fails the whole list (a mistake of the build, not a mirror that is down); an empty list is "No release repository is configured."; the update key is checked first. Code: parsing and vetting in `crates/papote-core/src/release_repositories.rs` (tests in `release_repositories_tests.rs`); the app's use in `update_source.rs`, tests in `update_source_tests.rs`.
- **Feed:** `<base>/updater/<channel>/latest.json` in each release repository (the repository is one folder served at several addresses, so each has the same feed; `papote-publish feed` is unchanged and writes one feed with absolute URLs). The channel (`stable` default, `beta`) is an instance setting. `requireSignedVersion` is on: the CLI writes `version:` into the signature's trusted comment, so the signed version is the rollback defence; the version in the installer's address is only a consistency check.
- **Check order** (`release_mirrors.rs`): one updater per repository, in order. An unreachable repository, an error, a timeout, a panic or a refused offer falls through to the next; "nothing newer" is an answer and stops the check. 30 s per repository, so 30 s × the count overall. When all fail the person sees the first repository's error, plus "Papote's other release addresses failed too." when there were several; each failure is logged with its repository.
- **Download rules:** at check time the feed's installer URL must be under `/targets/papote/` of one of the listed repositories (https, same origin, no username or password, no encoded `/` or `\` after that folder); any other host is refused. It is then rewritten onto the repository that served the feed (keeping any query) and vetted again against that one, because the feed's absolute URL names only one of the addresses the folder is served at; before the download it is vetted against the whole list (`update_offer.rs`, tests in `update_offer_mirrors.rs`). The download is capped at 512 MiB and at the announced size, stopped after 60 s with no data (connecting included) or 60 minutes overall. Each ends in an error state: "Downloading Papote X was stopped: …".
- **No versioned copies for the app and its sidecar:** the updater replaces the install. `papote-server` runs from beside the app's executable, so a running app locks `papote-server.exe` against rebuilds in development. Plugins keep their versioned folders.
- **Rollback:** the updater keeps no old version, so there is no automatic rollback of the app. Going back means installing an earlier installer (the repository keeps them unless yanked). Update all's Undo all (The shell, above) covers the plugins only, never the app. The SQLite database is snapshotted before a migration and restored if it fails (The snapshot before a migration, below); an older build refuses a data version newer than it knows.
- **Plugin contract:** carries an API version; releases state the supported versions, plugins a range. Within a major only additions.
- **Hosted:** the operator decides and updates, in a maintenance window; Papote does not update itself ([[Deployment]]; Hosted server updates below).

```mermaid
flowchart LR
    A[Check: latest.json of the channel] --> B[Tell once] --> C[Download installer]
    C --> D[Updater verifies the minisign signature]
    D --> E[Pre-flight: running turns]
    E --> F{Person confirms}
    F --> G[App closes, installer runs, new Papote starts]
    G --> H[Snapshot database, migrate data]
    H -. migration fails .-> R[Restore the snapshot]
```

### The app (`crates/papote-app`)
| File | Does |
|---|---|
| `update_settings.rs` | Settings in `updates.json` in the data folder (`dev` subfolder in a debug build). Missing: defaults. Damaged: a warning and defaults |
| `update_source.rs` | The app's side of the release repositories: takes the list from `papote_core::release_repositories` (`crates/release-repositories.json`, none in a debug build) or the one address of `PAPOTE_RELEASE_URL` at build time (`option_env!`), and builds the feed `<base>/updater/<channel>/latest.json` per repository. The parsing and vetting live in core. Placeholder pubkey: state `not-configured`; no repository: "No release repository is configured." |
| `release_mirrors.rs` | Tries the repositories in order, 30 s each; the first answer decides (Check order above) |
| `update_offer.rs` | Vets the offer and the installer URL against the repositories, and rewrites it onto the one that served the feed |
| `update_state.rs` | A pure state machine. A check never downloads or installs, except that under `on-quit` a found update starts downloading; only a downloaded update installs. The last check is kept in memory only |
| `updater.rs` | First check 20 s after start, then daily when the setting says so. Stops `papote-server` cleanly before the installer runs; if the install fails, the app starts the server again (a new token and port, as after any restart) and the status says "Installing Papote's update failed: <reason>.", so Papote is not left without a backend until it is restarted. `on-quit` installs at exit, after the sidecar stopped, and relaunches. Logs each step |
| `error_chain.rs` | `with_cause`: ends an error text with the innermost cause when it differs ("…: No connection could be made because the target machine actively refused it. (os error 10061)") |
| `app_logger.rs` | `log::Log` into `LogFile` for `papote_app*` and `tauri_plugin_updater*`, info and above; installed in `setup()`. Log: `%LOCALAPPDATA%\app.papote\logs\papote.log` (a debug build: `logs\dev\`) |
| `update_commands.rs` | Seven commands: `update_status`, `update_check`, `update_download`, `update_cancel`, `update_install`, `update_settings_get`, `update_settings_set`; the event `update-status` carries the whole status. Main window only; `capabilities/default.json` grants these and none of the updater plugin's own JS commands |

### The installer
`tauri.conf.json`: bundling on, **NSIS only**, `installMode: currentUser`, `createUpdaterArtifacts: true`, Windows updater install mode `passive`. It installs per user in `%LOCALAPPDATA%\Papote\`. `papote-server.exe` is placed beside `papote-app.exe` by `windows/installer-hooks.nsh` (which also places `papote-plugin-runner.exe`, `rtk.exe` and `rtk-LICENSE.txt` there), not as Tauri's `externalBin`, which would copy the sidecar into `../papote-target/<profile>/` on every build over the server cargo builds there. The hook reads `../papote-target/release`, so a custom `CARGO_TARGET_DIR` is not supported and a signed build must use the default `..\papote-target\release`.
- **Build:** a plain `pnpm --dir shell tauri build` fails without `TAURI_SIGNING_PRIVATE_KEY`. The production release does not run a plain build: it runs `tauri build --no-bundle` without a key, then `tauri bundle` with it. Without the key: `pnpm --dir shell tauri build --config tauri.unsigned.conf.json`. Git Bash cannot answer `tauri signer generate`'s password prompt: use PowerShell or cmd.
- **Bundling `rtk`**, the command-output compactor of [[Token savings]]: `tools/rtk/pin.json` holds the pinned version (1.2.0, the `rtk-oss` build) and a SHA-256 per platform asset (Windows x64, macOS arm64 and x64, Linux x64 and arm64, musl). `tools/rtk/fetch.mjs <debug|release> [--optional]` downloads into `../papote-target/rtk/<version>/`, checks the hash and puts `rtk(.exe)` and `rtk-LICENSE.txt` into `../papote-target/<profile>/`. Tauri's `beforeBuildCommand` runs it as required (the release test's build); the production release runs `fetch.mjs release` as a step of its own; `beforeDevCommand` and `shell/scripts/papote-app-dev.mjs` run it with `--optional`. At start the server (`crates/papote-server/src/rtk.rs`, `RTK_VERSION`) runs `rtk --version` once; if `rtk` is missing or the version is wrong it logs once and output stays raw. It never uses `PATH`.

### Testing a release locally
`tools/release-test/` (its README is the how-to): `cert.mjs` makes a local CA and a localhost certificate and imports the CA into the CurrentUser Root store (`cert.mjs remove` removes it); `serve.mjs` is an HTTPS static server on 127.0.0.1:8443 over `%LOCALAPPDATA%\papote-release-test\repo`; `release.mjs init | build [--version next] | publish --version …` takes key *paths* only (env `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, `PAPOTE_TUF_KEY`); `paths.mjs` holds the paths. Unlike production, the release test keeps the plain `tauri build` with its `beforeBuildCommand`, its test keys in the environment of the whole build (`tools/release-common/tauri-build.mjs`). The updater trusts a CA in the Windows store (reqwest uses `rustls-platform-verifier`). The version override through `--config` reaches the version the app reports and the installer's file name.

### Settings › General
Route `/settings/general`, first under Papote ([[URL format]]); instance-wide, `?ws` only picks the frame. Files: `shell/src/ui/settings/General.tsx`, `PapoteCard.tsx`, `UpdatePreflight.tsx`, `GeneralAdvanced.tsx`; `state/updates.ts`, `updateClient.ts`, `runningWatch.ts`, `updateRunning.ts`.
- **New workspaces go in** (**Built 2026-12-04**): an instance-wide folder setting, default `~/Papote` (`general.get` / `general.set`, [[Backend design]]); buttons **Save** and **Use default** (the latter puts the default back, `null`). It is the parent of the folders the Assistant makes with `papote.create_workspace` for a `new` or `clone` choice, as `<root>/<slug>` ([[Core tools and cards#`papote.create_workspace`]]). A `path` in the call overrides it.
- **Auto title** (server built 2026-12-09, not shown here yet): `autoTitle` and `autoTitleModel` of the same `general.get` / `general.set` ([[Conversations and agents#Auto title]]).
- **States:** not checked, up to date, checking, available (**Download**), downloading (**Cancel**), ready (**Install and restart**), error, not configured.
- **Advanced** (collapsed): **Update channel**, **Check for Papote updates**, **Install updates**.
- **Pre-flight** before installing: only when a turn is working (a conversation waiting on the person does not count), read across all workspaces. **Install when they finish** waits, then installs. A workspace that cannot be read is said, not assumed idle. While the socket to the server is down the shell's snapshots of the workspaces may be old, so the answer is "unknown" with every workspace named, never "clear" (`createRunningWatch` takes `connection.isReady()`); the short window after the socket returns, before the workspaces' fresh snapshots arrive, is not covered.
- **Discovery:** a dot on the Settings gear on `available` and `ready`; **Later** hides it for that version until restart. At boot one digest toast (`state/updateDigest.ts`, `state/updateToast.ts`, desktop app only): "Papote <v> is available", **Update now** opens the Update all confirmation of Settings › Marketplace, in its Papote-only state ("Update Papote?", **Update and restart**) when Papote is the only item (The shell, above); one toast per version per run; none for progress, errors, or a version put off with Later. It has tone `primary` and stays up to `TOAST_MAX_MS` (30 s), held while the pointer or focus is on it. Several items read "N updates are available" (Plugin updates above).
- **In a browser** the card says "Updates are handled by the desktop app." (`NOT_DESKTOP_TEXT`), Advanced is hidden and the Tauri modules are never loaded.

## Keys: rotation and loss
The runbook for changing a key or losing one. Checked 2026-12-03 against `crates/papote-artifacts/src/repo.rs`, `crates/papote-server/src/catalogue.rs` and the sections above. There are two independent signing systems: the **updater key** (minisign) signs Papote's installers, and the **TUF keys** (root, targets, snapshot, timestamp) sign the release repository's metadata. The updater does not read TUF metadata, so each can be replaced without the other.

**Keep:** both keys backed up offline, in two places, outside the repository; who holds the TUF root key written down. The root key signs only at `init` and rotation, so it can stay offline between them. **Where each lives** (decided by the person): the timestamp key on the release server, for the scheduled `refresh --only timestamp`; the snapshot, targets and root keys on the person's PC.

### TUF keys
**What trusts the root.** The Papote catalogue's root is embedded in `papote-server` at build time (`PAPOTE_CATALOGUE_ROOT`); the built-in source trusts the root of the export the installer carries, and a new root there replaces the old one; a source the person added trusts the root they confirmed; a hosted operator passes `verify-image --root`.

**Planned rotation, old root key at hand.** `papote-publish rotate-root` (`ops_rotate.rs`, built 2026-12-11). Clients follow it as they follow any new root (Trust, fingerprint and badges above). The production how-to is `tools/release/README.md` (Rotate the root key).
1. Make the new key(s) outside the repository.
2. Run `papote-publish rotate-root --old-root-key <current root key> --root-key <new root key> --targets-key <k> --snapshot-key <k> --timestamp-key <k>` (or `--key` for every role not given its own, as for `init`). A role that keeps its key gets its current file. It writes `metadata/<N+1>.root.json`, which lists the keys given, one per role at a threshold of one, and expires in 3 years. It is signed by the old root key and the new one (one signature when they are the same). Both signatures are checked as a client checks them before anything is written. It then re-signs targets, snapshot and timestamp with the keys the new root lists, every version bumped and every expiry fresh.
3. It refuses, writing nothing: an old root key that the newest root does not list for its root role; any key inside the repository.
4. Regenerate the feed if needed, and publish the folder (`<N+1>.root.json` before the other metadata). A new timestamp key must also reach the release server's job, which refuses the old key once the new root is there.
5. Clients follow the chain from `1.root.json` on their next load. A source's index then shows the new root's fingerprint (it names the targets key, so it changes only when that key does).

Every later change (`add-*`, `promote`, `yank`, `refresh`) signs under the newest root of the chain, not `1.root.json`, so the old keys sign nothing after a rotation. `1.root.json` stays the trust anchor that `PAPOTE_CATALOGUE_ROOT` embeds.

A lost targets, snapshot or timestamp key is the same procedure: the new root names a replacement for that role, with the same root key as old and new. The root expires after 3 years, so before then run it with the same keys to renew it.

**Root key lost, or rotation without the command.**
1. Make new keys; `papote-publish init` a new repository at the same address; add the releases and plugins again (`add-release`, `add-plugin`, `add-image`); `feed`.
2. Build Papote with the new root as `PAPOTE_CATALOGUE_ROOT`, and its built-in plugins with the new keys (`PAPOTE_TUF_KEY`, `--require-keys`). Sign it with the updater key and publish it: the app's own update does not depend on TUF, so installs receive it through the updater.
3. Until they update, installs refuse the catalogue (its metadata no longer verifies against the embedded root).
4. A source the person added from this repository (a company copy, an offline export) needs its new root confirmed again. A hosted operator replaces the root given to `verify-image`.
5. To check when it happens: how the plugins installed under the old fingerprint are offered updates from the new root.

**Key leaked.** Rotate at once, as above. How bad depends on the role:
- **timestamp:** can only freeze or replay what was already signed, until the snapshot expires. This is the one key the release server's scheduled `refresh --only timestamp` holds (Publishing above); the others stay on the person's PC.
- **snapshot:** can mix older metadata versions; no new content.
- **targets:** can sign plugin packages and server images. Rotate now; yank what it signed.
- **root:** can rotate to keys of its own, and installs follow. Only a new root fixes it, through a new build (as for a lost root).

### The updater key (minisign)
Its public key is compiled into the app (`plugins.updater.pubkey`), and the updater installs only installers signed with the matching private key.

**Planned rotation, old key at hand.**
1. Make a new key pair (`pnpm --dir shell tauri signer generate -w <path outside the repo>`).
2. Build a release with the **new** public key in `tauri.conf.json`, signed with the **old** private key (`TAURI_SIGNING_PRIVATE_KEY`). Publish it.
3. Wait until the installs are on it.
4. Sign every later release with the new key.

**Lost.** No recovery through the updater. Make a new key pair, build with the new public key, and ask every user to install that build by hand; updates work again after it. The TUF repository is unaffected.

**Leaked.** Rotate as planned, at once. Until an install has the release carrying the new public key, whoever holds the old key and controls the feed can push it a build.

## Hosted server updates
For the operator of a hosted backend ([[Deployment]]), where `papote-server` runs in a Docker container. Tauri's updater does not apply there. **The operator updates a hosted server by swapping its image on the same data volume; Papote never updates itself in a container.** The registry is GHCR, `ghcr.io/papotelabs/papote-server`; one multi-platform image (linux/amd64, linux/arm64); images are signed by TUF alone, no cosign: the digest in the signed target is the check.

```mermaid
flowchart LR
    R[Release] --> I[Server image pushed to GHCR]
    R --> T[Signed TUF target with the image digest]
    T --> V[Operator verifies the digest]
    I --> V
    V --> S[Stop the container gracefully]
    S --> N[Start the new image on the same volume]
    N --> P[Snapshot the database]
    P --> M[Migrate data]
    M --> OK[Serving]
    M -. migration fails .-> X[Restore the snapshot, exit with a message]
```

### The release artifact
Each release records its image as a signed TUF target, `targets/papote-server/<version>/image.json`, with tags by version and channel on the registry. The operator checks the digest against TUF and deploys **by digest, not by tag**, because a tag can be moved.

```
papote-publish add-image <VERSION> --channel stable|beta --key <k>… \
  [--reference ghcr.io/papotelabs/papote-server] [--api <N>] \
  ( --digest sha256:<index> --platform linux/amd64[=sha256:…] … | --from-inspect inspect.json )
```
- `--from-inspect` takes the output of `docker buildx imagetools inspect <ref> --format '{{json .Manifest}}'`; it requires a multi-platform index and skips attestation manifests. No network access.
- `image.json` holds only what never changes: `reference`, `digest` (of the index), `version`, `platforms` (each with its manifest digest). `channel`, `yanked`, the `api` range `{min, max}` and `published` are the target's TUF custom fields, so `promote` and `yank` change them without rewriting a signed file. The `api` range is `{1, 1}`, because the server compares `papote_core::API_VERSION` for equality; `--api` defaults to the number compiled into `papote-publish`, right only when built from the same commit as the image.
- Only `sha256:` digests. The same version with the same record: "Already recorded, unchanged", exit 0. The same version with a different digest, reference, platforms or channel is refused. A yanked version keeps its digest.

```
papote-publish --repo <local copy> verify-image <version> --root <trusted root.json>
```
`--state <dir>` defaults to `%LOCALAPPDATA%\papote-publish\tuf-state` on Windows, `~/Library/Application Support/papote-publish/tuf-state` on macOS and `$XDG_STATE_HOME/papote-publish/tuf-state` (else `~/.local/state/papote-publish/tuf-state`) elsewhere, one subfolder per trusted root, so versions only move forward. A `--root` or `--state` inside `--repo` is refused: the repository must not hold the operator's trust. It checks the metadata against the root (expiry enforced) and the file's hash, then prints `ghcr.io/papotelabs/papote-server@sha256:…` first (what to give `docker pull`), then the channel, the api range and the platforms. It exits 1 on a yanked, unknown, tampered or untrusted target. It reads a local copy of the repository only, so the operator downloads the repository first.

### How the operator updates
1. Read the new target and verify the digest: `papote-publish verify-image` (above).
2. Pull the image by digest.
3. Stop the container gracefully (`docker stop`; give it `--stop-timeout 10`, the server's limit is 8 s).
4. Start the new image on the **same data volume**, by digest.

The run line, hardening flags and Compose equivalent are on [[Deployment]]. Stop the old container before starting the new one: the server holds an OS lock on `<data>/papote.lock` ([[Deployment]]). Do it in a maintenance window, never in the middle of work. Going back means running the previous image; if the newer version had migrated the data, restore the snapshot first.

### The graceful stop
Files: `crates/papote-server/src/shutdown.rs`, `os_signals.rs`, `main.rs`; `crates/papote-core/src/engine/shutdown.rs`, `signal.rs`, `hold.rs`, `drive.rs`, `choose.rs`; `crates/papote-plugin-host/src/shutdown.rs`; `PluginHost::shutdown` in `crates/papote-core/src/plugin/mod.rs`.
- **What starts it:** SIGTERM or SIGINT (unix); Ctrl-C, Ctrl-Break and console close (Windows); stdin closing under `--exit-on-stdin-close`. The desktop sidecar's stop goes through the same path.
- **In order:** the listener closes; new actions get `-32002` "Papote is stopping"; running turns are interrupted; the engine runs `recover()`; plugin processes are stopped (unix: SIGTERM, then a kill after 5 s; Windows: killed); the Activity queue is written. The 8 s are shared: the last second is kept for that write, the turns get half of the rest, and the plugins' processes are then stopped whether or not the turns let go in time (a turn stuck in a wait must not leave every runner, terminal and run process behind). Two log lines: "stopped in N ms; K turn(s) interrupted, to be resumed".
- **An interrupted turn** ends as after a crash: `waiting`, `interrupted: true`, the `turn-failed` card with the reason `interrupted` and **Resume** / **Stop** ([[Agent protocol]]). A cut-off tool call is reported to the model as interrupted and not rerun.
- **Time limit: 8 s**, inside Docker's 10 s default. Past it the server logs what was still running and exits with 1. A clean stop exits 0. A second signal exits at once with 1.
- **Limits:** a signal during start-up (before serving, for example during a migration) still kills the process. If the plugins' processes still are not all stopped when their time runs out, that is logged and the server exits; the Job object kills what is left on Windows, the container's end in Docker.

### The snapshot before a migration
Files: `crates/papote-store-sqlite/src/upgrade.rs`, `snapshot.rs`, `schema.rs`; `crates/papote-server/src/boot_out.rs`. It serves the desktop app too. Migrations are numbered scripts in `schema.rs`, tracked by SQLite's `user_version`, one transaction per step.
- **When:** opening a database older than the build. A new database, or one at the current version, gets no snapshot.
- **The snapshot** is made with `VACUUM INTO` (it includes the WAL) to `<db file>.before-v<N>.<UTC time>.sqlite` beside the database (e.g. `papote.db.before-v16.20261122T094734Z.sqlite`), written to `<name>.partial` (exclusive, owner-only) and renamed when complete; leftover `.partial` files are removed at the next snapshot. Then the data is migrated.
- **If a step fails:** the store closes, the snapshot is copied over the database (`-wal` and `-shm` removed), the snapshot is kept, and Papote refuses to start.
- **"Database busy" or "locked"** is not a step error: the start fails with `MigrationBusy` and does not restore (rusqlite waits 5 s first). The failed step is rolled back and earlier steps stay committed.
- **Exclusive lock:** before it binds or opens the store, the server takes an OS lock on `<data>/papote.lock` for the life of the process; a second server waits 5 s, then refuses to start. On the desktop a second launch of the same flavour (installed or development build) exits at once and brings that flavour's running window forward (`tauri-plugin-single-instance`); the two flavours have separate data folders ([[Backend design#Two flavours side by side]]).
- **A migration that keeps failing reuses the snapshot it took** while the database is byte-identical to the newest snapshot of the same version and the `-wal` is empty.
- **Retention:** the snapshots of the last 3 migrations per database (`KEEP`), pruned only after a success. `papote.db` and its `-wal` and `-shm` are 0600 on Unix, each snapshot 0600. A conversation the person purged stays in the kept snapshots until they are pruned.

| Case | Message |
|---|---|
| Newer data | "this data was written by a newer Papote (data version {found}; this build knows up to {known}). Run a newer Papote, or restore a backup made by this version." |
| Migration failed | "the data migration from version {from} to {to} failed, so the data was restored from {snapshot} (cause: step {k}: {SQLite message})." |
| Restore failed too | "… and restoring the data failed too ({restore}). With Papote stopped, copy {snapshot} by hand over the database file in the same folder (its name up to .before-v)." |
| Snapshot failed | "the data could not be saved before its migration from version {from} ({cause}), so it was left as it was." |

The server prints one line on stderr and exits 1; the desktop app shows it as "Papote couldn't start: <reason>" with **Retry** (cut at 400 characters).

### The image
`Dockerfile` and `.dockerignore` at the repository root; what the image holds, its user, health check and data folder are on [[Deployment]]. Build notes: `rust:1.88-bookworm`, cross-compiled for the target platform with BuildKit cache mounts; base images pinned by digest through the build args `RUST_IMAGE` and `RUNTIME_IMAGE` (how to bump them is in a comment in the `Dockerfile`); `rtk` comes from a stage that reads `tools/rtk/pin.json` with `jq`, downloads over https and checks the hash with `sha256sum --check --strict` before extracting. `/opt/papote/plugins` is empty (passed as `--plugins-dir`), so the image carries no plugin and no built-in export (`register_at_start` does nothing without a `builtin-plugins` folder beside the executable). The Claude Code CLI is left out.

```
docker buildx build --platform linux/amd64,linux/arm64 \
  --build-arg VERSION=<v> --build-arg REVISION=$(git rev-parse HEAD) \
  -t ghcr.io/papotelabs/papote-server:<v> -t ghcr.io/papotelabs/papote-server:<stable|beta> \
  --push .
```

### Clients
The desktop app, a browser and a phone app may run a different version than the server. `hello { api }` is answered with the server's `api`, its version and its `host` name (`HelloResult` in `crates/papote-server/src/rpc.rs`); any difference of `api` is an error (`api mismatch`), carrying the server's answer as `data` ([[Backend design]]). A desktop app connected to a remote backend still updates itself through Tauri, separately from the server. In a browser, Settings › General says "Updates are handled by the desktop app."
