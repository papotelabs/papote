# CI pipeline

The GitHub Actions workflows of `github.com/papotelabs/papote` (`.github/workflows/`) and Dependabot's configuration (`.github/dependabot.yml`): what each runs, when, and what the person still has to set up on GitHub. For anyone sending a pull request or changing a workflow; what is left before the repository goes public is on [[TODO before going public]].

## Workflows

| Workflow | File | Triggers | Runner | Runs while private |
| --- | --- | --- | --- | --- |
| CI | `ci.yml` | pull request, push to `main` | `windows-latest` | yes |
| CLA | `cla.yml` | `pull_request_target` (opened, closed, synchronize), `issue_comment` | `ubuntu-latest` | yes |
| CodeQL | `codeql.yml` | pull request, push to `main`, weekly (Monday 04:17 UTC), manual | `ubuntu-latest` | no, skipped |
| SonarQube Cloud | `sonar.yml` | pull request, push to `main`, manual | `ubuntu-latest`, then `windows-latest` | no, skipped |
| Security | `security.yml` | pull request, push to `main`, weekly (Monday 04:41 UTC), manual | `ubuntu-latest` | no, skipped |

Common to all but CLA: `permissions: contents: read` at the top (jobs widen it where they upload results), `bash` as the default shell, and a concurrency group per workflow and ref that cancels the run a new push to a pull request replaces, while runs on `main` all finish.

**Pinning.** Every third-party action is pinned by commit SHA, with its version in a comment (`actions/checkout@11d5960… # v4.4.0`). The Semgrep image is pinned by version and digest; Trivy and Gitleaks are downloaded from their releases and checked against a SHA-256 written in `security.yml` (bump `*_VERSION` and `*_SHA256` together, from the release's `checksums.txt`). Dependabot updates the SHAs and their comments.

## CI (`ci.yml`)

The checks `CONTRIBUTING.md` asks for before a pull request, on Windows, the platform the scripts are written for. Each job has an `os` matrix of one entry (`windows-latest`) with `fail-fast: false`, so another OS is one more line; the steps already run in bash. Cargo builds into `../papote-target` beside the checkout (`.cargo/config.toml`), the plugin backends into its `plugins/`.

The three job names are the checks to require in branch protection on `main`: **Rust (windows-latest)**, **Shell (windows-latest)**, **Plugins (windows-latest)**.

| Job | Timeout | Steps, in order |
| --- | --- | --- |
| Rust | 120 min | Toolchain from `rust-toolchain.toml` (1.89.0, rustfmt, clippy) plus `wasm32-wasip2`; pnpm and Node 22; rust-cache; `cargo fmt --check`; `cargo clippy --locked --all-targets -- -D warnings`; `pnpm install --frozen-lockfile`; build the demo plugin (`pnpm --filter "papote-plugin-demo..." run build`, which builds `@papote/plugin` first); fetch the pinned rtk (`node tools/rtk/fetch.mjs debug`); `cargo test --locked`; fail if `git status --porcelain -- bindings` shows a change |
| Shell | 30 min | pnpm and Node 22; `pnpm install --frozen-lockfile`; build `@papote/plugin`; in `shell/`: `pnpm typecheck`, `pnpm lint`, `pnpm test` |
| Plugins | 60 min | Toolchain plus `wasm32-wasip2`; find `clang` (on `PATH` or `C:\Program Files\LLVM\bin`, else fail); pnpm and Node 22; rust-cache; `pnpm install --frozen-lockfile`; `pnpm build:plugins` with `PAPOTE_CARGO_LOCKED=1`; `pnpm check:plugins` |

Why the steps that are not plain checks are there:

- **Demo plugin and rtk before `cargo test`.** `papote-server`'s and `papote-plugin-host`'s tests start the demo as it ships (`plugins/demo/dist/backend/demo.wasm` and its views); without rtk beside the test binaries, `command_process`'s rtk cases skip.
- **`cargo test`** includes the `papote-guards` architecture checks (no IO crates in `papote-core`, no raw `Command` outside `papote-process`, no file over 500 lines) and regenerates the ts-rs types in `bindings/`: they are committed with the Rust change that alters them, and `git status` also catches a new file.
- **`@papote/plugin` before the shell's typecheck.** The shell reads the package's root from its source but its `/page` and `/view` subpaths through its exports, which point at `dist/`.
- **clang.** `ring`, a dependency of the Monitor plugin's backend, compiles C for `wasm32-wasip2` with clang and llvm-ar. The Windows image ships LLVM; the step fails early and plainly if it stops. Another OS in the matrix needs its own clang.
- **`PAPOTE_CARGO_LOCKED=1`.** Each backend's `Cargo.lock` must already hold its dependencies, as for a release (`tools/release-plugins/build.mjs`).
- **`pnpm check:plugins`** runs typecheck, lint and test over `@papote/plugin` and every plugin; a plugin's lint includes `cargo clippy -- -D warnings` on its backend and its test `cargo fmt --check` and `cargo test`.

**Caching.** `Swatinem/rust-cache` in Rust (workspace `. -> ../papote-target`) and Plugins (`plugins/demo/backend -> ../../../../papote-target/plugins`, keyed on every backend's and shared crate's `Cargo.lock`). The cache is saved only on `main` (`save-if`): pull requests read `main`'s and write none, to stay within the repository's cache quota. `actions/setup-node` caches the pnpm store.

### Reproducing it locally

The same commands as `CONTRIBUTING.md`'s "Tests and checks", from the repository's root:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
pnpm install --frozen-lockfile
pnpm build:plugins            # PAPOTE_CARGO_LOCKED=1 to match CI
node tools/rtk/fetch.mjs debug
cargo test --locked
git status --porcelain -- bindings   # must print nothing
pnpm check:plugins
cd shell && pnpm typecheck && pnpm lint && pnpm test
```

## CLA (`cla.yml`)

CLA Assistant Lite (`contributor-assistant/github-action`) marks a pull request failing until its author has signed `CLA.md` by commenting, exactly, `I have read the CLA Document and I hereby sign the CLA`; a comment `recheck` runs it again. Signatures are written to `signatures/cla.json` on the `cla-signatures` branch, which the action creates: **leave that branch unprotected**, or it cannot write. The allowlist is `dependabot[bot],renovate[bot]`; the Licensor's own accounts are to be added there. It needs Actions allowed to write (`contents`, `pull-requests`, `statuses`, `actions`).

## Scans (public repository only)

CodeQL, SonarQube Cloud and Security are free for public repositories only: every job has `if: ${{ !github.event.repository.private }}`, so they are skipped while the repository is private and run by themselves once it is public. None of them fails the run on a finding: results go to the Security tab (code scanning) or to SonarQube Cloud.

| Workflow | Job | What it runs |
| --- | --- | --- |
| CodeQL | Analyze (`actions`, `javascript-typescript`, `rust`) | `github/codeql-action` with `build-mode: none` (reads the sources, no install or build); ignores `.papote/design` and `bindings`. Rust is extracted for Linux, so `#[cfg(windows)]` items are not analysed |
| SonarQube Cloud | SonarQube Cloud token | Says whether the `SONAR_TOKEN` secret is set (not on a fork's pull request, nor before the project exists); the analysis is skipped when it is not |
| SonarQube Cloud | Analyze (Windows) | Full history; `pnpm install`; build `@papote/plugin`; `node scripts/coverage.mjs ts` (continue on error: failing tests are CI's to report); `SonarSource/sonarqube-scan-action` with `-Dsonar.organization=papotelabs -Dsonar.projectKey=papotelabs_papote`. TypeScript coverage only: Rust coverage and the clippy report are not generated (a full instrumented build; CI already fails on any clippy warning), so the scanner logs that `coverage/rust.lcov` and `coverage/clippy.json` are missing |
| Security | Semgrep | The `semgrep/semgrep` image (by digest), `semgrep scan --config p/default --sarif`, read-only mount, honouring `.semgrepignore` |
| Security | Trivy | `trivy fs --scanners vuln,misconfig`: vulnerable dependencies in `Cargo.lock` and `pnpm-lock.yaml`, misconfigurations in Dockerfiles, compose files and workflows |
| Security | Gitleaks | `gitleaks git --redact --exit-code 0` over the whole history, with `.gitleaks.toml`; `--redact` keeps secrets out of a public Security tab |

Each Security job uploads its SARIF with `github/codeql-action/upload-sarif` under its own category (`semgrep`, `trivy`, `gitleaks`).

**Relation to the local tools.** `sonar-project.properties` describes the project for the local SonarQube (`docker/compose.sonar.yml`, port 9001, key `papote`, coverage from `pnpm coverage`); `sonar.yml` reuses it and passes only the cloud organisation and key as arguments. The [[Security plugin]] runs the same scanners in Docker; with no `.semgrep.yml` or `.semgrep` in the repository, its Semgrep uses the same `p/default` rules as the workflow.

### Setting them up once public

1. Enable code scanning in the repository's settings, **without** CodeQL's default setup (it would conflict with `codeql.yml`'s advanced setup).
2. Import the repository into the SonarQube Cloud organisation `papotelabs`, and turn off its Automatic Analysis (it conflicts with a CI-based analysis).
3. Check that the project key SonarQube Cloud gives is `papotelabs_papote`; if not, change `-Dsonar.projectKey` in `sonar.yml`.
4. Add the `SONAR_TOKEN` repository secret.
5. Optionally, require the scan checks in branch protection as well.

## Dependabot (`dependabot.yml`)

| Ecosystem | Directories | Interval | Group |
| --- | --- | --- | --- |
| cargo | `/`, `/plugins/*/backend`, `/plugins/shared/*` | weekly | `cargo` |
| npm | `/` | weekly | `npm` |
| github-actions | `/` | monthly | `actions` |

Every ecosystem has a 7-day cooldown: a release is proposed a week after it is out, so a hijacked version is usually caught and yanked first (`pnpm-workspace.yaml`'s `minimumReleaseAge`, one day, does the same for installs). Each group matches `*`, so one pull request per ecosystem and run, not one per dependency.

Why grouped: on 2026-12-11 and 12, about twenty single-dependency pull requests each ran the full Windows CI and used up the organisation's free private-repository minutes for December (about 1,180 Windows minutes, which count double, plus about 100 Linux). Runs then fail in about 3 seconds with "recent account payments have failed or your spending limit needs to be increased". Public repositories have unlimited free minutes. (The figures are the person's, from GitHub's billing; not in the repository.)

## Status

**As of 2026-12-12:** the workflows are in the repository and the repository is private, so only CI and CLA run. The first CI runs on GitHub failed on three bugs, fixed in commit `921ef46a`:

- Rust: `crates/papote-core/src/permissions.md` was checked out with CRLF on the runner and broke a test; `.gitattributes` now sets `crates/papote-core/src/*.md text eol=lf`.
- Shell: the typecheck needed `@papote/plugin`'s `dist/` for its `/page` and `/view` subpaths; the job now builds it first.
- Plugins: the Docker plugin's backend was not `cargo fmt`-ed.

Those fixes have not run on GitHub yet: Actions are blocked by the spent minutes until they reset on 2027-01-01, or until the repository is public.
