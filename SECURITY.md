# Security policy

## Reporting a vulnerability

Report vulnerabilities privately. Do not open a public issue or pull request for one.

- **GitHub private vulnerability reporting:** on [github.com/papotelabs/papote](https://github.com/papotelabs/papote), open the **Security** tab and choose **Report a vulnerability**.
- **Email:** papotelabs@gmail.com

Please include:

- What is affected: the component (core, server, desktop app, a bundled plugin) and the version or commit.
- Steps to reproduce, or a proof of concept.
- The impact as you see it: what an attacker gains and what they need first (a malicious plugin, a cloned repository, local access).
- Your operating system, if it matters.

Papote is maintained by a small team. We aim to acknowledge a report within a week, and will tell you what we decide and when a fix ships. Please give us time to fix the problem before you disclose it publicly.

## Supported versions

Only the latest release receives security fixes. Papote is at version 0.1.0 and has not had a release yet; until the first one, fixes go to the `main` branch.

## Scope

In scope: Papote's own code (the core, the server, the desktop app and the updater) and the plugins bundled in this repository. A **plugin sandbox escape is in scope**: a plugin reaching files, hosts, programs or secrets its grant does not give it.

Out of scope: third-party plugins, and the risks listed below as accepted.

The design pages explain the model:

- [Threat model](.papote/wiki/security/threat-model.md): what Papote protects, who may be hostile, and the mitigation for each threat.
- [Plugin sandbox](.papote/wiki/security/plugin-sandbox.md): how a plugin's backend is isolated.
- [What a plugin can and cannot do](docs/what-a-plugin-can-do.md): the same, in plain words for a user, with the accepted risks.

### Known and accepted risks

The threat model lists these as accepted, so reports of them alone are not vulnerabilities (a way to make them worse, or to bypass the stated mitigations, is):

- A program a plugin runs is not sandboxed. It runs as the person, and `HTTPS_PROXY` is advisory.
- A native backend, which only a power plugin can have, is unsandboxed, and a power plugin is outside every wall.
- A component's own DNS lookups are not checked when the grant has a `tcp://` entry.
- Plugin permissions are granted all at once when the plugin is added.
- Malware running as the same OS user can read Papote's memory, database and workspace files.
- wasmtime and the plugin runner are trusted code: a flaw in either breaks the wall, so report it.

See the threat model's "Accepted risks" section for the full, current list.
