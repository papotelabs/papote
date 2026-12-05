# Security plugin

**Security finds what in the workspace's repository could leak a secret or be attacked, keeps the results, lists them in a Security tab, and lends the agent tools and an investigator agent.** It is for a developer who wants to know what a repository exposes before it is pushed or published. It lives in `plugins/security/`, follows the structure of [[Git plugin]], and is not Papote's own secret store ([[Secrets]]).

## What it does
- **Built-in checks** (no program but `git`, always on): credential files and dumps (committed, or not ignored), token-shaped lines committed, staged or only on disk, tokens removed but still in the **history**, literal secrets in Dockerfiles, compose files and CI workflows, remotes whose URL holds a password, `credential.helper store`.
- **Seven opt-in scanners**, each off until the person turns it on, each running in the background for minutes: `gitleaks`, `trufflehog` (sends each secret to its provider to learn if it works: the person must accept that), `dependencies` (`cargo audit`, `pnpm audit`, `npm audit`), `osv` (OSV-Scanner), `trivyConfig`, `trivyImage`, `semgrep`. Each runs the program from the PATH, else its Docker image.
- **Findings** in four sections: Secrets, Dependencies, Code, Infrastructure. Each has an `id` (the first 16 hex digits of SHA-256 over NUL-joined parts), a `kind`, a `path`, a `line` or `commit`, what it is, `foundBy`, a `severity` where there is one, and `accepted` with the reason when marked safe. Some also carry `rule`, `link`, `fix` and, for dependencies, `package` (`fixedVersion`, `direct`, `ecosystem`). **A secret's value is never given**, not to the tab, not to the agent.
- **Safe marks** with a reason, by the person or an agent, by id or for a whole path; kept in a committed allowlist; also `papote:allow-secret` on the line.

## How it runs
- **One wasm component** ([[Plugin runtime]]): tools and view handlers in the same plugin, settings from `initialize` and `papote/settings.changed`. No HTTP, no second process.
- **Git** runs through the runner as the [[Git plugin]] runs it: `safe.directory` is the workspace's host path (learnt with `rev-parse --sq-quote ${workspace}`), `core.fsmonitor=false`, `GIT_OPTIONAL_LOCKS=0`, 30 s a command, a clean home, and the rest of the Git plugin's hardening (no hooks, no transport but https and local folders, no credential helper or askpass, no submodule recursion, no textconv or external diff; the same `hardening.rs`, [[Git plugin]]). A scan is refused, naming the key, when the repository's local config names a program (a filter, a diff or merge driver, `core.sshCommand`, a URL rewrite, an include…): it is checked right after `open_repo`, before anything reads the repository and before any scanner starts, since Gitleaks and TruffleHog run git there too (`check_config` in `git.rs`, called in `tools.rs`). `open_repo` refuses a folder that is not a repository, a subfolder of one, a bare one, or a git directory outside the workspace. Only a `.git` *folder* inside the workspace is supported. A `credential.helper store` set in the person's **global** git config is therefore not seen; every `scan`'s notes say so.
- **Jobs** are spawned children (`papote:plugin/process` `spawn`, then `poll` and `kill`), polled by a runner timer (`Outbox::every`). No call lasts longer than the 15 s handler limit. The component holds the WIT `process.child` resources, closes stdin at once and drains both streams (64 MiB a stream at most, in memory only).
- **The `jobs` timer** ticks every 2 s while a job runs (set after `scan`, stopped when none runs): it polls the step, reads it when it ended, and starts the next. A step's time limit is the scanner's setting; the whole job's is that plus 10 min, then it is killed and fails.
- **A scanner that cannot run is not started.** Before starting one, `Jobs::start` probes its program (`<program> --version`, `gitleaks version`, 15 s) and Docker (`docker info --format {{.ServerVersion}}`, kept a minute). When neither can run, the scanner shows `unavailable` with why, `start` and `run_all` say "X was not started: …", and the person's on/off settings are not changed. The state is in memory only. A scanner that is missing is told apart from one that is not granted (Detect again in Settings › Marketplace › Security).
- **A run whose steps all gave no result fails** ("none of its n steps gave a result; the notes say why"), and `scan` shows a failed run's notes. Docker's own failure is said plainly, with "Start Docker Desktop (or the Docker engine), then run it again" when the engine is unreachable or a Compose plugin is missing.

### The scanners
| Scanner | Command | Notes |
|---|---|---|
| Gitleaks | `git <repo> --log-opts=--all` (skipped with no commit yet), then `dir <repo>`, both `-f sarif -r - --no-banner --exit-code 0 -l error` | The snippet is hashed into the id and dropped; a redacted one gets a line-based id and a note. As an image: `zricethezav/gitleaks:v8.30.1@sha256:c00b…` |
| Dependencies | One step per tracked lockfile, run in its folder: `cargo-audit audit --json --file Cargo.lock` (the `cargo-audit` binary run directly), `pnpm audit --json` (`pnpm-lock.yaml`), `npm audit --json` (`package-lock.json`). An advisory's link from pnpm or npm is kept only when it is `https://` | A missing program is a note (a missing `cargo-audit` says `cargo install cargo-audit --locked` installs it); the other lockfiles are still audited |
| OSV-Scanner | `scan source --format json -L <repo>/<lockfile>…` | On the lockfiles the audits leave (`poetry.lock`, `go.mod`, `yarn.lock`, `requirements*.txt`…). Exits 1 on findings, so only whether stdout parses says it ran. One finding per group of aliases of a package |
| TruffleHog | `git <file:// URL> --json --results=verified --no-update` | The URL is the workspace's host path (`file:///C:/…`), or `file:///src` in the container. Only `Verified` lines are kept; `Raw` is hashed into the token id and dropped; `SecretParts` is never read. `verified: true` |
| Trivy, configuration | `config --format sarif --quiet --skip-version-check <repo>` | One misconfiguration per result; as an image it keeps its database in the Docker volume `papote-security-trivy-cache` |
| Trivy, images | `docker compose -f <file> config --images` per tracked compose file, then `trivy image --image-src docker --format sarif --quiet --skip-version-check --scanners vuln,secret <image>` | From the local Docker engine only, so an image is **never pulled**; one not built here is a note. `trivy` must be installed: Docker's socket is never mounted, so Trivy's image is not used |
| Semgrep | `scan --config <.semgrep.yml \| .semgrep \| p/default> --sarif --metrics=off --quiet --disable-version-check --timeout 30 .` | The finding's words are the rule's own first sentence, never the result's message (it holds the matched code). `dockerfile.*` rules are left to Trivy |

- **Docker fallback:** a scanner missing from the PATH runs as its pinned image: `docker run --rm --name papote-security-<scanner>-<ms> --cap-drop=ALL --security-opt=no-new-privileges --pids-limit=512 -v ${workspace}:/src:ro [--network=none] <image> …`. `--network=none` is added for Gitleaks and for Semgrep with the project's own rules, which read every secret and need no network; only OSV-Scanner (osv.dev), TruffleHog (verifying), Trivy config (its checks) and Semgrep with `p/default` (the registry's rules) get the network (`Network` in `jobs.rs`, `jobs/plan.rs`). The setting `docker: never` turns that off and the job fails saying so.
- **Paths** a scanner gives under the workspace's host path or the container's `/src/` are made relative to the repository.
- **Parsers** are in `parsers.rs`.

### The history read
`plugins/security/backend/src/history.rs` reads the history in parts, because a first read can take longer than the 15 s handler limit.
- **A pass** lists the commits to read: `rev-list --all HEAD`, minus the tips the last finished pass read up to (given on standard input as `--not` lines, to stay under Windows' command-line limit). It reads them **100 at a time** with `git log -p -U0 -G<every shape> --no-walk=unsorted --stdin -- . <binary excludes>`, for **60 s** per `scan` at most. The next `scan`, or a restarted component, goes on where it stopped. An unfinished pass says "The history is being read in parts: N of M commits so far. Call scan again to read on".
- **Later passes** read only the commits added since. A tip the last pass read that is gone (a rebase, then a gc) makes `rev-list` fail, and the history is read again from the start.
- **State** is in `history.json`, written atomically after each batch: the finished tips, the pass under way, and each token found with its finding and its **SHA-256 (`value_digest`), never the token**. The built-in checks give the digests of what the files still hold, so those tokens are left to them.
- **Findings** of kind `history` name the oldest commit of the pass that added the token, at most 100 (`truncated`). `scan { history: false }`, or the setting off, says the history was not read.

## The built-in checks
`leaks.rs` runs one git command after another: `ls-files` (tracked, unignored), `git grep -I -n -z -E` with every shape in HEAD, the index and the work tree, literals in build files, `config --get-regexp remote…url`, `config --show-origin --get-all credential.helper`. `shapes.rs` holds the 30-odd token shapes, `literals.rs` the literal rules. At most 100 token findings (`truncated`). **`pushed`** is set on the kinds HEAD holds (`committed`, `token`): `git branch -r --contains HEAD` is not empty. The plugin computes it so the investigator needs no shell.

## The allowlists
- **Read and written:** only `.papote/security-allow.json`, written atomically (beside-and-rename). The line marker is `papote:allow-secret`; no other file or marker is read.
- Reasons are trimmed and capped at 500 characters; an id must be 16 hex digits; a path may not hold `..`.

## The agent's tools
Names as the agent sees them: `security__scan`, `security__allow`, and so on. Schemas have `additionalProperties: false`; a refusal is a result with `isError`.
- **`scan { history?: bool = true, start?: scanner[] }`**: reads the kept results, merged; with `start`, starts those scanners first **if they are on**, else a note "X is off in the plugin's settings; ask the person to turn it on." Answers `{ findings, truncated, notes, scans }`. Each `scans` row says `running` (steps done of all, the current step), `done` with `fresh` (its commit is HEAD) and its count, `failed`, `interrupted`, `stopped`, `unavailable`, `notRun`, or `notAvailable`. A done result's findings join the answer; one with the id of the plugin's own adds to its `foundBy` instead. A result of an older commit adds a note to run it again.
- **`run_all { history? }`**: starts every scanner that is on and not running, then answers as `scan`; with none on, its first note says so.
- **`stop { scanners? }`**: kills each named scanner's step (none named: all running) and keeps its run as `stopped`, with no findings; answers `{ stopped, notRunning }`.
- **`allow { id?, path?, what?, reason }`**: marks safe, `by: agent`; answers the allowlist.
- **`revoke { id?, path? }`**: takes a mark back; answers the allowlist.
- **`allowlist {}`**: answers `{ file, accepted }`, each mark with its reason, who and when.
- A scanner that is off is never started by the agent.

### The investigator
`agents/investigator.md` ships with the plugin, so it is `security.investigator` ([[Agent protocol]]). It has no shell: its tools are `files.read`, `files.search`, `git.*`, `security.*` and `notify`, and "how far it went" comes from `pushed`, `git.log` and `git.status`.

## The tab
One **Security** tab (`shell.tab` `security`, icon `shield-check`, `when.workspaceHas: [".git/"]`), `views/tab.ts`, one `ui-splitter`. Mockup: [papote/dev#dev-security](../../../.papote/design/papote/dev/dev-security.html).
- **Left, the scanners:** the built-in checks, the history with its progress, and each scanner with its state badge (`stopped` amber, `unavailable`), **Run** or **Run again**, **Stop**, **Turn on…** (a link to `papote:settings/plugins/security`; for TruffleHog it first opens a consent dialog naming what leaves the machine), **Try again** for an unavailable one. Above: **Run all (n)** (not counting unavailable scanners), **Stop all (n)** while any runs, and a "Turn scanners on…" link when none is on.
- **Right:** the notes, the four section chips with open counts, **Show marked safe**, and each finding with its kind, what, where (path:line, commit), severity, found by, pushed or verified, how far it went, fix, the reason when marked safe, **Open in Files** (a `file:` link), Read more, **Mark safe…** or **Take back**. The Mark safe dialog covers this finding or every one under its folder; a reason is required and trimmed. Take back is not offered for marks made with the `papote:allow-secret` marker on the line.
- The view reads again every 10 s while a scanner runs, and when the tab is shown again.
- **Backend handlers:** `findings` (takes `scan`'s arguments, `start` included, then sets the jobs timer), `runAll`, `stop`, `allow` and `revoke`. The last two take the tools' arguments but mark **as the person** (`by: person`).
- Build: `package.json` has `build:views` (esbuild), `typecheck` and `test` (`vitest run && cargo test …`); the view's tests are in `test/tab.test.ts` over `test/fakeShell.ts`.

## Settings
`history` (on); `dependencies`, `osv`, `gitleaks`, `trufflehog`, `trivyConfig`, `trivyImage`, `semgrep` (all off); the seven `<scanner>Timeout` (1–240 min, default 20, `advanced`); and **`docker`** (`auto` | `never`, default `auto`): whether a scanner missing from the PATH may fall back to its Docker image. Settings follow [[Plugin manifest]].

## Permissions
| Key | Content |
|---|---|
| `files.read` | `${workspace}` |
| `files.write` | `${workspace}` (the allowlist under `.papote/`, the store under `.git/papote-security/`) |
| `programs.always` | `git>=2.38` |
| `programs.detect` | `gitleaks`, `trufflehog`, `osv-scanner`, `trivy`, `semgrep`, `cargo-audit` (granted and run directly; a missing one says `cargo install cargo-audit --locked`), `pnpm`, `npm`, `docker` |
| `network` | none of its own: the scanners are programs and reach the network themselves ([[Plugin sandbox]]) when run from the PATH; in Docker only OSV-Scanner, TruffleHog, Trivy config and Semgrep `p/default` get it, the others run with `--network=none`. The add card says which do |
| `secrets`, `embed` | none |

A program's arguments never hold a secret. TruffleHog's verification sends secrets off the machine: its setting's description says so, and the tab asks before turning it on.

## Storage
Under `<git dir>/papote-security/`, invisible to `git status` and under the `${workspace}` grant:
- `results/<scanner>.json`: state (`done` or `failed`), commit, times, at most 500 findings worst first, notes, `via: docker`. The built-in checks are read again on each call.
- `jobs/<scanner>.json` while a job runs (commit, start); `history.json` as above.
- Written atomically. If the git dir cannot be written, results stay in memory and a note says so.
- A job file with no job behind it when a `scan` first looks (the component was restarted, its children with it) becomes an **`interrupted`** result.

## Tests
The backend's tests (`tests.rs`) run natively against temporary repositories, as Git's: tool names and schemas, scanner ids against the manifest, id digests, shapes, each leak kind by how far it went (with no token value in the answer), allowlists and both markers, the history, each scanner through its ticks with fake programs, and the failure messages. To build from a Papote sandboxed run, which has no `LIB`, pass the MSVC and Windows SDK library folders on the command line: `cargo test --manifest-path plugins/security/backend/Cargo.toml --config 'env.LIB="<MSVC>/lib/x64;<SDK>/um/x64;<SDK>/ucrt/x64"'`. The same works for `cargo clippy` and `cargo build --target wasm32-wasip2`; `node scripts/build-backend.mjs` builds `dist/backend/security.wasm`.

See also [[Prepared conversations]] and [[Docker plugin]], which shares the Docker probes' approach.
