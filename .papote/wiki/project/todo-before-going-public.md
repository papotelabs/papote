# TODO before going public

What must be done before the repository (`github.com/papotelabs/papote`) and the first release are public. Checked against the repository on 2026-12-11 (Papote 0.1.11). See also [[MVP scope]], [[Roadmap]] and [[TODO before beta testing]]. Remove an item when done.

## Licence

- Have a lawyer review the Additional Use Grant in `LICENSE` and `CLA.md`, including whether "Papote Labs" (also in `NOTICE`) can be the Licensor, or the person's own name must be.
- Once on GitHub: check the CLA workflow (`.github/workflows/cla.yml`) runs on the first outside pull request, with Actions allowed to write and the `cla-signatures` branch left unprotected.
- Third-party notices: list the licences of every bundled dependency (choose and set up `cargo deny` or `cargo about`, and the same for npm) and ship them with the app, including axe-core (MPL-2.0, `crates/papote-browser/vendor/axe-core`), `rtk`, CodeMirror, Mermaid and Lucide icons.
- Check the name "Papote" is free to use, and consider registering it as a trademark.

## Secrets

- Review what the Rust and JavaScript audits and Semgrep find (started 2026-12-11 in Docker).
- Run Trivy (images): it needs Docker Compose v2 (`docker compose`) to read `docker/compose.sonar.yml`.

## What the repository holds

- Decide what of `.papote/` (wiki, design mockups, agents, instructions, runner scripts) goes public; move internal notes out.
- If the wiki or design do not go public, change the links to `.papote/wiki/` in `SECURITY.md` and `CONTRIBUTING.md`, and to `.papote/design/` and `.papote/wiki/` in `README.md`.
- Private paths and hosts left: `C:\projects\papote-target-agent` in `.papote/runner/runner.json`; the release tools' defaults, the ssh host `ovh` (`tools/release/paths.mjs`, its test) and `C:\projects\keys\release` and the OVH VPS in `tools/release/README.md`.
- Un-ignore `docs/images/` in `.gitignore`, or put the README screenshots elsewhere.
- Decide on the example plugins Demo and dice-faces (keep, clearly marked, or remove) and on `tools/release-test` and `tools/triangle-morph`.

## Community files

- `README.md`: add a screenshot, install, build from source and the state of the project.
- `CONTRIBUTING.md`: settle and write the commit convention; state the supported OSes.
- Plugins' changelogs: align Dashboard's, Demo's and Files' on Keep a Changelog and add the missing ones, or drop them for the root `CHANGELOG.md`.
- GitHub settings: labels (the issue templates use `bug` and `enhancement`), branch protection on `main` with the CI checks "Rust (windows-latest)", "Shell (windows-latest)" and "Plugins (windows-latest)" required, Dependabot alerts on (`.github/dependabot.yml` exists), private vulnerability reporting on (`SECURITY.md` and the issue template link rely on it). If the organisation requires actions pinned by commit SHA, pin those in `.github/workflows/ci.yml`.

## CI

- Run `.github/workflows/ci.yml` on GitHub once pushed and fix what fails: it was only checked locally, where tests needing `cmd`, `powershell` or a loopback server could not run, nor the Monitor plugin's wasm build (needs `clang`, which the Windows runner has).
- Decide the OSes the release supports and add them to the workflow's `os` list.

## Release builds

- A Windows code-signing certificate for the installers; Apple notarisation if macOS ships.
- Keep the updater key and the TUF root keys offline, backed up in two places, with who holds them written down ([[Updates and distribution#Keys: rotation and loss]]).
- Try the installer on a clean machine with no dev tools, including the first run with no provider ([[Providers#No AI provider found dialog]]), a real update end to end, and a `release.mjs build` after a `rotate-root` that changes a key.
- Build the release from CI rather than the person's PC.

## Privacy and safety

- Review `PRIVACY.md` and check its folders (`%APPDATA%\app.papote`, `%LOCALAPPDATA%\app.papote\logs`) against an installed app. It says the update check is on by default and lists the Monitor plugin's public-IP lookup (`api.ipify.org`).
- Review `docs/what-a-plugin-can-do.md`.
- Close or accept in writing the [[MVP scope]] items.

## Docs

- User docs: getting started, providers and keys, workspaces, the shipped plugins.
- Plugin author docs: the manifest, the SDK, a walkthrough from the Demo plugin ([[Plugin SDK]], [[Plugin manifest]]).
- Decide whether this wiki is published as the design docs, and mark pages that are proposals.
