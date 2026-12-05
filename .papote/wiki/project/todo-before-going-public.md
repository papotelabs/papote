# TODO before going public

What must be done before the repository (`github.com/papotelabs/papote`) and the first release are public. The release's own work is on [[MVP scope]]; what comes after it, on [[Roadmap]]; the work before a private beta with a few testers, on [[TODO before beta testing]]. Checked against the repository on 2026-12-03 (files only, no build): `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md` and `CHANGELOG.md` exist at the repository root. Remove an item when done.

## Licence

- Have a lawyer review the Additional Use Grant in `LICENSE` and `CLA.md` before the repository goes public, including whether "Papote Labs", not a registered company today (unverified), can be the Licensor, or the person's own name must be.
- Once on GitHub: check the CLA workflow (`.github/workflows/cla.yml`) runs on the first outside pull request. It needs Actions allowed to write to the repository, and the `cla-signatures` branch it creates left unprotected.
- Third-party notices: list the licences of every bundled dependency (a `cargo deny` or `cargo about` check, and the same for npm), and ship them with the app. Bundled pieces with their own terms: axe-core (MPL-2.0, `crates/papote-browser/vendor/axe-core`), `rtk`, CodeMirror, Mermaid, Lucide icons.
- Check the name "Papote" is free to use (trademarks, an existing product), and consider registering "Papote" as a trademark: it is what stops clones selling under the name.

## Secrets and history

- Rerun Gitleaks and TruffleHog of the [[Security plugin]] on the current commit; they need Docker Desktop running. Review `.aide/security-allow.json`.
- GitHub still serves the pre-squash commits by hash, and they carry the personal e-mail. Accepted (2026-12-03). If it ever matters, GitHub Support can garbage-collect them, or the repository can be deleted and recreated.

## What the repository holds

- Decide what of `.papote/` (wiki, design mockups, agents, instructions, settings) goes public; move internal notes out.
- `SECURITY.md` and `CONTRIBUTING.md` link pages of `.papote/wiki/`: if the wiki does not go public, change those links.
- Remove references to private paths and projects.
- No local data, logs, screenshots or `target/` output committed; check `.gitignore` covers each plugin.
- The Demo and dice-faces plugins: keep as examples, clearly marked, or remove; `tools/` (`release-test`, `triangle-morph`): keep or remove.

## Community files

- A public `README.md`: what Papote is, a screenshot, install, build from source, the state of the project.
- Settle the commit convention and write it in `CONTRIBUTING.md`: the history is one squashed commit, so it gives a generic one today.
- `CONTRIBUTING.md` does not say which OSes are supported; add it once CI decides.
- Plugins' changelogs (`plugins/*/CHANGELOG.md`) follow no shared format, and only some plugins have one: align them on Keep a Changelog, as the root `CHANGELOG.md` is. Move the root entry from `[Unreleased]` to `[0.1.0]` with its date on release.
- GitHub: issue and pull request templates, labels, branch protection on `main`, Dependabot or Renovate, private vulnerability reporting on (`SECURITY.md` relies on it).

## CI

- A public CI: Rust build, clippy with `-D warnings`, tests, `cargo fmt --check`; the shell's typecheck and vitest; every plugin's backend for `wasm32-wasip2` and its tests.
- The rules the design says CI enforces: no IO crates in `papote-core`, no raw process spawns outside `papote-process`, the 500-line cap ([[Backend design]]).
- Each OS the release supports, Windows at least; say which OSes are supported.

## Release builds

- Code signing: a Windows certificate; Apple notarisation if macOS ships.
- The updater's signing key and the TUF root keys kept offline, with who holds them and how to rotate ([[Updates and distribution]]).
- Root rotation in `papote-publish`: write `<N+1>.root.json` signed by the old and the new root keys, then re-sign the other roles. Today the root is signed only by `init`, and it expires after 3 years ([[Updates and distribution#Keys: rotation and loss]]).
- The installer tried on a clean machine with no dev tools, including the first run with no provider set up (the "No AI provider found" dialog, [[Providers#No AI provider found dialog]]).
- The release built from CI, not from a dev machine; `papote-publish` documented.

## Privacy and safety

- A privacy note: what Papote sends to providers, that there is no telemetry (or what there is), where conversations, secrets and logs are kept.
- A short "what a plugin can do" page for users, from [[Plugin sandbox]] and [[Threat model]], including the accepted risks (the DNS side channel of a `tcp://` grant).
- The [[MVP scope]] items closed or accepted in writing.

## Docs

- User docs: getting started, providers and keys, workspaces, the shipped plugins.
- Plugin author docs: the manifest, the SDK, a walkthrough from the Demo plugin ([[Plugin SDK]], [[Plugin manifest]]).
- Decide whether this wiki is published as the design docs, and mark pages that are proposals.
