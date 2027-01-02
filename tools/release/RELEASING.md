# Releasing Papote

The whole release, from `dev` or `main` to an installed Papote updating itself. Each command's
details are in [README.md](README.md); this page is the order and the pitfalls. The examples are
0.1.13 (stable) and 0.2.0-beta.1 (beta): put the version you release in place of them.

## Beta and stable

Every pull request goes to `dev`. The version names the channel; nothing asks for it.

| Version | Channel | Prepared on | Built from | Changelog |
|---|---|---|---|---|
| `0.2.0-beta.1` (`x.y.z-beta.N`, N from 1) | beta | `dev` | `dev` (HEAD on `origin/dev`) | `[Unreleased]` stays, in CHANGELOG.md and each plugin's; no `## [0.2.0-beta.1]` section |
| `0.2.0` (`x.y.z`) | stable | `dev` | `main` (HEAD on `origin/main`) | `[Unreleased]` moves under `## [0.2.0]` |

Nothing else is a version (no `-rc`, no build metadata). Order: 0.1.18 < 0.2.0-beta.1 <
0.2.0-beta.2 < 0.2.0-beta.10 < 0.2.0 < 0.2.1. Plugins are still raised by a patch version on every
build, beta or stable (published packages are immutable).

`dev` and `main` are prepared apart, so `prepare.mjs` gives each plugin a number neither branch
nor any published build uses (a beta on `dev` takes alpha 0.15.5, a patch on `main` then takes
0.15.6). For that it needs:

- a network connection: it fetches `dev` and `main` from origin itself, and reads the catalogue
  Pages serves;
- the other branch's preparation pushed: an unpushed one cannot be seen, and would get the same
  numbers. Prepare, commit and push one branch before preparing the other.

When one of them cannot be read (no network, a branch missing on origin, the catalogue
unreachable, a manifest that is not JSON) it stops and writes nothing: fix what it names and run
it again. It never guesses a number.

- **A beta:** `prepare.mjs 0.2.0-beta.1` and `prepare.mjs commit` on `dev`, `git push origin dev`,
  then `tools/release/release.sh` from `dev`.
- **A stable release:** `prepare.mjs 0.2.0` and `prepare.mjs commit` on `dev`, `git push origin
  dev`, open a pull request from `dev` into `main` and merge it, then `git checkout main`, `git
  pull` and `tools/release/release.sh` from `main`.
- **An urgent patch:** `prepare.mjs 0.2.1` may be run on `main` directly: push `main`, then
  `release.sh`.

| Step | Who | Command | Goes public |
|---|---|---|---|
| 0. Prepare | an agent, then you | `node tools/release/prepare.mjs 0.1.13` | the two commits, once pushed |
| 1. Release | you, in Git Bash | `tools/release/release.sh` | see step 2 below |
| 2. Check | you | an installed previous version updates itself (from 0.1.14 on: see 4) | |

## 0. Prepare (an agent can do all of it)

Ask an agent, in a Papote conversation (a stable release, here 0.1.13):

> Prepare Papote 0.1.13 for release. First run `git status`: if anything is uncommitted, stop and
> tell me what and where (by folder), without stashing, discarding or committing it. Otherwise run
> `node tools/release/prepare.mjs 0.1.13 --dry-run`, then
> `node tools/release/prepare.mjs 0.1.13`. Write the CHANGELOG.md entries of `## [0.1.13]` (Keep a
> Changelog, user-facing) from the commits since the last stable release's build commit, and real
> entries for each plugin it lists as changed (its CHANGELOG.md section, and its `releaseNotes` in
> plugin.json). Write the release notes, a shorter user-facing version of that section, to
> `%LOCALAPPDATA%\papote-release\notes-0.1.13.md` (look at notes-0.1.12.md there). Then run
> `node tools/release/prepare.mjs commit` and push as it says.

For a beta (`0.2.0-beta.1`) the same, except: no CHANGELOG.md entry is written (prepare.mjs says so
and touches no changelog); write only the notes, `notes-0.2.0-beta.1.md`, a short text of what the
beta changes, taken from `[Unreleased]`.

prepare.mjs warns, and goes on, when the checkout is not on `dev` (a beta; a stable release too,
unless an urgent patch on `main`). `commit` ends with what to push: `git push origin dev` for a
beta; for a stable release, push `dev`, a pull request from `dev` into `main`, then `release.sh`
from `main`.

What `prepare.mjs 0.1.13` does (it refuses a dirty checkout, a version that is neither `x.y.z` nor
`x.y.z-beta.N`, or one not above Cargo.toml's):

- `[workspace.package] version` in Cargo.toml, and Cargo.lock (`cargo update -w --offline`).
- Each of the bundled plugins of `tools/catalogue/catalogue.json` raised by a patch version in
  plugin.json, package.json and backend/Cargo.toml (and its changelog heading and lockfile): the
  patch above its own and above every version of the same `x.y` line used on `origin/dev`,
  `origin/main`, the catalogue Pages serves (yanked versions too) or the local release repository
  (`publish` signs there before `pages` serves it). It first runs `git fetch` for both branches.
  A number it skips is named in its line, with where it is used (`0.15.4 -> 0.15.6 (skips 0.15.5:
  origin/dev)`). A `releaseNotes` that says "Rebuilt for Papote 0.1.12." becomes "… 0.1.13."; other
  notes are left for a person to write.
- `cargo update -w --offline` in every folder under `plugins/` with a Cargo.lock: `plugins/`
  itself (every wasm backend, `shared/language-server`), Monitor's native
  backend, and the browser and terminal e2e tests.
- Each CHANGELOG.md's `[Unreleased]` moved under `## [<version>] - <today>`, with "Rebuilt for
  Papote 0.1.13." in each plugin's Changed, and the list of the 16 rebuilt plugins in Papote's.
  **Not on a beta:** every `[Unreleased]` stays as it is.
- It then lists what is left to write by hand: Papote's entries when `[Unreleased]` was empty,
  the plugins whose files changed since the build commit of the last **stable** release (the
  newest `## [x.y.z]` of CHANGELOG.md, here 0.1.12, from `installers\build-0.1.12.json`, never a
  beta's; `--since <commit>` names another), shared plugin code that changed, and the notes file.
  On a beta it lists no entries, only the notes file.

`--dry-run` shows all this and writes nothing in the checkout (it still fetches and reads the
catalogue, so its numbers are the true ones). `--date YYYY-MM-DD` sets the date. `commit` makes
"Release 0.1.13" (Cargo.toml, Cargo.lock, and CHANGELOG.md unless a beta), then "Bump plugins for
Papote 0.1.13" (`plugins/`), in that order: the plugins' lockfiles name papote-plugin-sdk at the
workspace version. It refuses changes outside those files. `--commit` on the first run commits
right away, for when the entries were already written under `[Unreleased]`. It never pushes.

Before the release, check that the push was done (`dev` for a beta; `main`, through the pull
request, for a stable release) and `git status` is clean.

## 1. The release, one command (Git Bash)

```bash
tools/release/release.sh
```

That is all. It reads the version in Cargo.toml and prints its channel (`Papote 0.2.0-beta.1 is on
the beta channel (released from dev)`); a version that is neither `x.y.z` nor `x.y.z-beta.N` stops
it. It checks first, before asking anything: the notes file exists, the checkout is clean, HEAD is
on `origin/dev` for a beta and on `origin/main` for a stable release (it fetches that branch), the
keys' folder has its six files (`C:/projects/keys/release` unless `PAPOTE_RELEASE_KEYS` says
otherwise), and the clone of papotelabs/releases (`C:/projects/papotelabs-releases` unless
`PAPOTE_RELEASE_PAGES` says otherwise) is clean and reaches GitHub without a question. It never asks
for the channel. On a stable release, the main channel every installed Papote follows, it asks y/N
before going on. A beta is offered only to installs that follow beta and is a GitHub pre-release,
never the latest, so the download page keeps the stable one. Then it shows the version, channel,
steps, folders and release notes and asks to go on: read the notes there, since they are published
without another question. GitHub's latest release is the newest stable one, whatever
betas stand above it (a 0.1.19 patch after 0.2.0-beta.1 is still made the latest).

The `release.mjs` commands take the channel from the version too. `--channel` is optional and is
refused when it contradicts the version (`--channel stable` with `0.2.0-beta.1`, or `--channel beta`
with `0.2.0`).

papotelabs/releases must exist, serve Pages from Actions and hold the secret `TUF_TIMESTAMP_KEY`
(README.md, The Pages repository): all done on 2026-12-13, so 0.1.13 is the first release to fill it.

**The crates.io token.** `publish` also publishes the plugin crates, with cargo, which reads
`CARGO_REGISTRY_TOKEN` from the environment: your crates.io API token (crates.io › Account Settings
› API Tokens, scopes **publish-new** and **publish-update**). release.sh asks for it at the start
with the other secrets, unless `CARGO_REGISTRY_TOKEN` is already set in the shell, and gives it to
`publish` only; run by hand, `publish` stops before signing anything when it is not set. Crates are
not bumped by `prepare.mjs`: raise a crate's version by hand only when it changed (README.md,
Publishing the plugin crates); versions already on crates.io are skipped. `PAPOTE_SKIP_CRATES=1`
(or `publish --skip-crates`) leaves the step out, and release.sh then does not ask for the token. If
it fails, the local release stands: `node tools/release/release.mjs crates` resumes it.

It then asks the secrets, hidden, all before anything starts: the GitHub token (checked at once),
the crates.io token (above) and the update key's password (checked by the build in its first
minute, before compiling). After them it asks nothing more: once the build is compiling, you can
leave it. Make the GitHub token beforehand:
github.com › Settings › Developer settings › Fine-grained tokens, resource owner **papotelabs**,
**only** the repository papotelabs/papote, Repository permissions › **Contents: Read and write**.
No secret is written or printed; each is cleared after its step and never leaves the script.

## 2. What each step does, and what goes public when

| Step | Does | Public after it |
|---|---|---|
| `build` | 15 to 30 min: the signed installer and the 16 plugin packages, in `%LOCALAPPDATA%\papote-release\installers` and `plugins\0.1.13`; `installers\build-0.1.13.json` records the commit and sha256s | nothing |
| `publish` | pulls the Pages clone and takes the workflow's timestamp, then signs the release and the packages into the local TUF repository, with the notes, and writes the feed naming the GitHub asset; last, publishes the plugin crates to crates.io that are not there yet (README.md, The crates step) | the plugin crates whose version changed (nothing when none was bumped); the release itself is not |
| `github` | makes a draft with the notes, uploads three assets (installer, `.sig`, `SHA256SUMS`), then publishes it without asking, which makes the tag `v0.1.13` | the GitHub release and its installer, and the download page https://papotelabs.com/download/ (it takes GitHub's latest). No installed Papote is offered it yet |
| `pages` | checks the installer downloads from GitHub, copies the repository (installers left out) into the clone of papotelabs/releases, commits "Papote 0.1.13", pushes, waits for the Deploy workflow and reads it back; then `status --remote` | **every installed Papote is offered 0.1.13** (https://papotelabs.github.io/releases) |
| `verify` | `release.mjs verify`: the Pages feed names 0.1.13, is the local one, and its installer is the GitHub release's asset; GitHub's latest release is v0.1.13, public, with three assets of the build record's sizes and sha256; the installer's GitHub download answers 200 with the full size | |

From then on, the Timestamp workflow of papotelabs/releases re-signs the timestamp daily (README.md,
The timestamp workflow). Its first run after a release builds its signer from the release's commit
(about 15 minutes); look at it once in the Actions tab after a release that changed
`crates/papote-artifacts`.

## 3. When something stops: pitfalls and re-runs

Each step can be run again; the script ends a failed run with the `--from` that resumes it.

```bash
tools/release/release.sh --from publish   # after a good build (same as --skip-build)
tools/release/release.sh --from github    # a draft not published yet, or a token refused
tools/release/release.sh --from pages     # a push refused, or Pages slow to deploy
tools/release/release.sh --only verify    # GitHub or Pages' cache was slow: read back again
```

A resumed run derives the same channel from the version: nothing to answer.

- **Keys path.** Git Bash does not convert paths in environment variables: with
  `PAPOTE_RELEASE_KEYS=/c/projects/keys/release`, Node read `C:\c\projects\...` and refused (0.1.12).
  Now release.sh turns `/c/...` into `C:/...` (cygpath), and release.mjs does too (other `/...`
  paths are refused, with the cygpath command to use). Running release.mjs by hand, set it once per
  terminal: `export PAPOTE_RELEASE_KEYS=C:/projects/keys/release` (and `PAPOTE_RELEASE_PAGES` if
  the clone is not `C:/projects/papotelabs-releases`).
- **Forgot a variable between steps.** release.sh sets both defaults itself; by hand, each command
  says which one it lacks.
- **The password prompt** by hand needs `winpty node tools/release/release.mjs build` in Git Bash;
  release.sh reads it with `read -s` and needs no winpty. A wrong password fails in the first
  minute (build signs a test file first).
- **"uncommitted changes or untracked files".** The release is a commit: commit or remove them
  (an editor's swap file counts). Notes live outside the checkout for that reason. Usually it is
  another Papote conversation's work in progress (0.1.13's first try met 92 files of one): the
  refusal counts them by folder. Have that conversation commit and push it (it then ships in the
  release), or wait for it. Never stash or discard it to release: the conversation may still be
  writing those files.
- **"HEAD is not on origin/dev" (a beta).** `git checkout dev`, `git push origin dev`. GitHub's tag
  goes on the commit in the build record, which must be on GitHub.
- **"HEAD is not on origin/main" (a stable release).** The release is built from `main`: merge `dev`
  into `main` by a pull request, then `git checkout main` and `git pull`.
- **Build failed.** Nothing is public. Fix it, commit, push, `release.sh` again (it rebuilds).
- **"programs that do not start on a fresh Windows".** The program named imports a library that is
  neither part of Windows nor in the installer; it works on this PC only because something installed
  it. Link it statically (`static_vcruntime` in the crate's build.rs) or ship it beside the program
  (`installer-hooks.nsh`). Only for a library a fresh Windows does have, add it to the list in
  `tools/release-common/pe-imports.mjs`.
- **"no vcruntime140.dll under VC\Redist\MSVC".** Visual Studio's "Desktop development with C++"
  workload brings it; the installer ships it for rtk.
- **Publish says a plugin is already published with other bytes.** That plugin version is taken
  by another build. prepare.mjs skips every version used on `origin/dev`, `origin/main`, Pages and
  the local release repository, so the cause is one it could not see: the other branch prepared
  but not pushed when this one was, a version changed by hand (or back) after prepare.mjs, or a
  publish from another release folder. Raise that plugin by hand past the published number (its
  `plugin.json`, `package.json`, `backend/Cargo.toml` and that lockfile), or prepare the next Papote
  version (prepare.mjs only runs for a Papote version above the current one), then commit and rebuild.
- **prepare.mjs stops: "git fetch origin dev main failed", "cannot be read", "answers 404", "is
  not JSON".** It writes nothing then. Check the network and that origin has both branches; a
  manifest of the other branch that is not JSON is fixed on that branch; for the local release
  repository, look at its `metadata/targets.json`. Then run it again.
- **"no clone of papotelabs/releases", "has no remote origin", ".gitattributes must hold
  `* -text`".** The Pages repository is not set up: README.md, The Pages repository.
- **The Pages clone "has uncommitted changes".** Only the scripts write there. Look at
  `git -C /c/projects/papotelabs-releases status`; if nothing in it is yours, remove it as the
  message says, then `--from` the step.
- **"git pull --ff-only failed".** The network, or the clone diverged from GitHub (a commit made
  by hand): fix the clone (`git -C /c/projects/papotelabs-releases reset --hard origin/main` when
  nothing local matters), then `--from` the step. Never `--offline` before a release: it could
  sign below the workflow's timestamp.
- **"names snapshot version N, not the local snapshot".** The Pages repository has metadata this
  PC lacks (a release or refresh from another copy of the release folder), or the workflow ran
  twice between `publish` and `pages`. Do not force anything: compare the two repositories and ask.
- **"answers HTTP 404: publish the GitHub release first".** The GitHub release is still a draft:
  `--from github`.
- **"git push … failed".** The workflow pushed meanwhile, or the credential was refused. The
  commit was undone and nothing is public: `--from pages`.
- **"still does not serve the pushed …".** The Deploy workflow failed or Pages is slow: look at
  https://github.com/papotelabs/releases/actions. If Deploy failed, start a **new** run of it,
  never **Re-run** the failed one: Actions › Deploy › Run workflow (branch main), or
  `gh workflow run deploy.yml --repo papotelabs/releases --ref main`. It deploys main, which holds
  the push. Then `--from pages` (it pushes nothing and waits until Pages serves the release), or
  `--only verify` once Pages serves it.
- **Deploy failed with "No artifacts named "github-pages" were found".** GitHub had not yet listed
  the artifact the run had just uploaded (0.1.17). Re-running that run uploads a second one, and its
  Deploy then fails with "Multiple artifacts named "github-pages" … count is 2": start a new run
  instead, as above.
- **GitHub: an asset differs.** Never replaced: delete it on the draft's page if the local file is
  right, then `--from github`. A token refused (401/403): a new token with the scope above.
- **Stopped during the upload.** The draft stays; `--from github` reuses it.
- **"the GitHub token does not work".** Nothing was started: the line before says why (expired or
  mistyped, or without Contents: read and write). Run it again with a good token.
- **"a trial push (dry run) … was refused".** Git is not signed in to GitHub, or with an account
  that may not push to papotelabs/releases. Sign in, then run it again.

## Publish a plugin alone

A plugin (Papote's own or a reviewed outside one) goes to the catalogue without an installer or a
new app version, from the same terminal, with the targets, snapshot and timestamp keys:

```bash
node tools/catalogue/build.mjs <id>            # Papote's own plugins; an outside one comes from the Actions job's artifact
node tools/release/release.mjs plugins <id|zip>... [--channel beta]
```

Each package must have an entry in `tools/catalogue/catalogue.json`; an outside plugin's manifest
must still hold exactly the reviewed permissions. Nothing is signed when one package is refused. The
publisher (and the "reviewed" mark) comes from that list, never from the zip. It adds the packages,
re-signs, pushes to Pages and reads it back; it can be run again (a version already published with
the same bytes is skipped, with other bytes it is refused: raise the version). Try it first on
localhost: `tools/release-test/README.md`, section 7b.

## 4. Verify, and the update by hand

`verify` (the last step, or `--only verify`) prints `ok`/`BAD` per check and fails on any `BAD`. By
hand, the same:

```bash
curl -s "https://papotelabs.github.io/releases/updater/stable/latest.json?t=$(date +%s)" | head -c 400
curl -s https://api.github.com/repos/papotelabs/papote/releases/latest | grep -E '"(tag_name|name|size|digest|browser_download_url)"'
cat "$LOCALAPPDATA/papote-release/installers/build-0.1.13.json"
```

Left to you, the one check no script makes: **on a machine with the previous version installed,
Settings › General › Check now** (or wait for its own check): it offers the new one, installs it,
and Papote restarts on it with its plugins. 0.1.13 is the exception: 0.1.12 and earlier read
papotelabs.com, which 0.1.13 does not use, so they are never offered it; install 0.1.13 by hand
on the test machine, and make this check from 0.1.14 on. Also open
https://papotelabs.com/download/: it offers the new version. Then run the **Clean install** workflow
([CLEAN-INSTALL.md](../release-test/CLEAN-INSTALL.md)): it starts the release where neither Git nor
the Visual C++ runtime is installed.
