# Security

Papote's Security plugin: what in the workspace's repository could leak a secret or be attacked. The built-in checks (credential files committed or unignored, token-shaped lines committed, staged or on disk, literal secrets in Dockerfiles, compose files and CI workflows, remotes with a password, `credential.helper store` in the repository's config), the history (tokens a past commit added), seven opt-in scanners run in the background (Gitleaks, TruffleHog, the cargo, pnpm and npm audits, OSV-Scanner, Trivy for configuration and for built images, Semgrep), the allowlists (`.papote/security-allow.json`), the Security tab, eight agent tools and two agents. The spec is the wiki page *Security plugin* (`.papote/wiki/plugins/security-plugin.md`).

## Layout

- `plugin.json`: identity, the slots it offers (`security.container`, which the Docker plugin fills; `security.findings`, the tab's menu), the permissions, the settings (which scanners run, each one's time limit, the history, Docker), the tab, the tools, the guide and the agents.
- `GUIDE.md`: what an agent reads with `guide`.
- `agents/investigator.md` and `agents/operator.md`: the investigator (looks into findings with Papote's tools, no shell) and the operator (sets the scanners up and runs them).
- `views/tab.ts`: the Security tab, bundled into `dist/views/tab.js` (`pnpm build:views`); its tests are `test/tab.test.ts` over `test/fakeShell.ts`.
- `scanners/Dockerfile`: the one image every scanner runs from when its program is missing here, built through the Docker plugin.
- `backend/`: the Rust crate built into `dist/backend/security.wasm` (`pnpm build`, needs Rust 1.89 and `rustup target add wasm32-wasip2`). `cargo test --manifest-path backend/Cargo.toml` runs its tests natively against temporary repositories.

## How it runs

- **The tools** (`scan`, `run_all`, `stop`, `allow`, `revoke`, `allowlist`, `setup`, `prepare`) have the tool call's 120 s: `scan` runs the built-in checks and reads up to a minute of the history itself, and answers at most 100 findings (`limit`) in a stable order, with `total` and `truncated`; `open`, `section`, `scanner` and `offset` let an agent read them all.
- **The tab's handlers** have 15 s, and the runner restarts the plugin past it, which would kill every running scanner. So `findings`, `runAll` and `scans` only answer what is kept and queue the work: the runner timer `jobs` (every 2 s while there is work) runs the built-in checks, then reads the history a few seconds a tick, and starts the scanners the tab asked for, probing each program once (4 s at most) per plugin life. While anything runs, the tab polls `scans`, which carries only the states, and reads the findings again when one changes.
- **Scanners** run as the runner's children, their output capped (16 MiB of standard output: a larger report fails the run, saying so), their findings deduplicated by id and kept to the worst 500. A result that cannot be written under `.git/papote-security/` is kept in memory with a note.
- **What the repository controls**: before git or any scanner runs, the repository's own config is read and refused when it names a program or changes git's connections (`hardening.rs`, the same file as the Git plugin's, plus a `core.fsmonitor` program, which a scanner's own git would run). Trivy is given an empty configuration of Security's own (`--config`), so a `trivy.yaml` in the repository is not read; `pnpm audit` gets `--config.manage-package-manager-versions=false`, so a `packageManager` field cannot make it fetch another pnpm. The Docker plugin's answers are read only when they come from the Docker plugin.

## Permissions

- `files.read` and `files.write` on `${workspace}`: the allowlist under `.papote/`, the store under `.git/papote-security/`.
- `program:git` (2.38 or newer), always.
- Detected when present: `gitleaks`, `trufflehog`, `osv-scanner`, `trivy`, `semgrep`, `cargo-audit`, `pnpm`, `npm`, and `node`. Security never runs `node` itself: on Windows `pnpm` and `npm` are `.cmd` shims that start `node`, and a program runs with only its granted programs' folders on its `PATH`, so a `pnpm` installed with `npm install -g` cannot start without `node` granted.
- No `docker`: Docker is reached only through the Docker plugin's slot, when that plugin is added to the workspace.
