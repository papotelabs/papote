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

The full threat model and plugin sandbox docs will be published later.

### Known and accepted risks

The threat model lists these as accepted, so reports of them alone are not vulnerabilities (a way to make them worse, or to bypass the stated mitigations, is):

- A program a plugin runs is not sandboxed. It runs as the person, and `HTTPS_PROXY` is advisory.
- A native backend, which only a power plugin can have, is unsandboxed, and a power plugin is outside every wall.
- A component's own DNS lookups are not checked when the grant has a `tcp://` entry.
- Plugin permissions are granted all at once when the plugin is added.
- Malware running as the same OS user can read Papote's memory, database and workspace files.
- wasmtime and the plugin runner are trusted code: a flaw in either breaks the wall, so report it.

See the threat model's "Accepted risks" section for the full, current list.

## Opening a repository you don't trust

Papote does not ask whether you trust a folder, and it does not sandbox what an agent runs there. Treat opening an unknown repository as a workspace, and above all sending its first message, as you would running its code.

**What applies with no question asked**

- `.papote/instructions.md`, the agent files in `.papote/agents/` and the replacements in `.papote/agents/overrides/` are given to the agents as instructions from the first message on. An agent file can choose its tools, never its approval level.
- An agent also reads the repository's other files, which can hold text written to mislead it.
- At the default approval level, **Only most important**, an agent runs programs, shells included, without asking. They run as you.
- Plugin settings in `.papote/settings/` apply, except those a plugin marks as sensitive.

**What waits for an OK**

- Sensitive plugin settings (a program to run, a mail server, a safety guard) wait for you to press **Approve**.
- Runner scripts and automations run only once approved, and again after any change to them.
- A plugin in the repository's `.papote/plugin` runs only once it is added, which asks on a card at every level but **Never ask**. Once added, its later changes, a `git pull` included, run without a new question.

**What the repository cannot set**

- Approval levels, plugin permissions, the limits per turn and your secrets are kept outside the folder.
- Claude Code, Codex and the Gemini CLI, when Papote starts them, are kept from loading the repository's own hooks, settings and MCP servers.
- The Rust plugin does not start its language server on a project whose toolchain or Cargo files could name a program, and keeps build scripts and macros off until you allow them. The TypeScript plugin uses its own choice of TypeScript, not the project's, until you allow it. Asking an agent to build or test a project does run the project's code.
- The Git plugin turns hooks off and refuses a repository whose own configuration names a program to run. This is a filter, not a sandbox.

**Before the first message**, read what the repository has in `.papote/`, and set the conversation's approval level to **Ask every**, which asks before each action. For a repository you believe is hostile, use a virtual machine.
