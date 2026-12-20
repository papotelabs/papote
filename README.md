# Papote
[![Quality Gate Status](https://sonarcloud.io/api/project_badges/measure?project=papotelabs_papote&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=papotelabs_papote)
[![Coverage](https://sonarcloud.io/api/project_badges/measure?project=papotelabs_papote&metric=coverage)](https://sonarcloud.io/summary/new_code?id=papotelabs_papote)
[![Maintainability Rating](https://sonarcloud.io/api/project_badges/measure?project=papotelabs_papote&metric=sqale_rating)](https://sonarcloud.io/summary/new_code?id=papotelabs_papote)

Papote is an AI workspace you build by chatting: ask for the tool you need, and use it right there.

> Instead of adding AI to your tools, add tools to your AI.

Most software adds AI as a feature. Papote starts from the AI and gives it the tools.

![In the Pizza shop project, asking "Can you set this project up with Docker?": the Assistant adds the Docker plugin, calls docker.engineer to write the Dockerfile, and opens it](docs/images/docker-setup.gif)

## Install
Papote is for Windows. Download the NSIS installer from the [download page](https://papotelabs.com/download/) or the [releases of the Papote repository](https://github.com/papotelabs/papote/releases) and run it.

- The installer carries the built-in plugins (Files, Git, Wiki, Claude, Diagrams, Mockups, Screenshot, Dashboard, Security, Monitor, Runner, Rust, TypeScript, Terminal, and the experimental Browser, Docker and Ollama). They are ordinary plugins: you can remove them.
- Papote checks for updates of itself and of its plugins and offers them (the **Updates** switch in Settings › Experimental, on by default). Plugins from sources other than the built-in one are behind **Remote marketplace**, and external MCP servers behind **MCP servers**, both off by default.
- Papote needs an AI provider to work. Without one it starts on a demo that only echoes, and says so. Either sign in to [Claude Code](https://docs.claude.com/en/docs/claude-code/setup) (`claude auth login`, on your Claude subscription), or set `ANTHROPIC_API_KEY` in the environment for the Anthropic API and start Papote again. Settings › Providers & models has a **Detect** button.

## State of the project
Papote is early, before 1.0: the current version is 0.1.16 ([CHANGELOG.md](CHANGELOG.md)). It runs on Windows only; other platforms are untested.

- **Built:** a local desktop app for one use case, an AI IDE on a repository. It has the plugin host and sandbox, power plugins and safe mode, conversations and agents with approval levels per workspace, automations, updates of Papote and its plugins, remote plugin sources, external MCP servers, and 17 bundled plugins.
- **Providers:** Anthropic's API and Claude Code in the released app. The OpenAI Codex CLI, the Gemini CLI, OpenAI's API, Mistral and Mammouth are added for the next release. Any OpenAI-compatible URL and Ollama as a provider are planned.
- **Left and planned:** workflows, customisation as a step-by-step loop, Linux and macOS bundles, remote boxes and a phone app.

## What is it
Papote is a tool federation platform, aimed at LLM usage.

In Papote, you craft your own tool tailored to your needs, and use it directly, all with the help of your favorite LLM. No more complicated UI and workflows, with Papote you don't adapt to your tools, they adapt to you.

## How does it work
It puts the AI chat as a first class citizen, and gives AI all the tools it needs to work fast and cheap. Just ask the main agent to build what you need first, it will fetch the plugins you need and stitch them together, write scripts or a custom plugin if needed. What's left to do is simply use your own tool!

Papote is designed to be LLM-provider agnostic. It does not tie you to one vendor's model: each project, and each conversation, picks the provider, the model and the effort it runs on. Agents work the same whatever runs them, and one can call another running on a different provider. Today it runs on Anthropic's API and Claude Code, with the Codex CLI, the Gemini CLI, OpenAI's API, Mistral and Mammouth coming in the next release; local models are planned.

Provider agnostic does not mean neutral: Papote is opinionated about how to work with the AI, and gives you that way of working out of the box rather than leaving you to build it.

## Main concepts
- **Backbone and plugins.** Papote provides the app shell, conversations and agents, providers, notifications, usage, the command palette and links. Plugins (Files, Git, Terminal, Runner, Browser, Wiki, Dashboard, Docker, Diagrams, Mockups, TypeScript, Rust, Security…; Tables and others are planned) provide tabs, panes, cards, agent tools and sometimes agents. A plugin works the moment it is added, and the Assistant adds the ones a task needs.
- **Workspaces.** A workspace is the plugins it is made of, plus what you added on top. You start one from a few plugins, and use it from minute one. Every workspace shares the same app shell; only what fills its slots changes.
- **Conversations.** The conversation lives in a panel beside the work. You use the workspace and change it in the same place. Agents call other agents, propose changes, ask questions and show plugin results as cards.
- **Providers.** Anthropic and Claude Code today; the Codex CLI, the Gemini CLI, OpenAI's API, Mistral and Mammouth in the next release; Ollama (local) and any OpenAI-compatible URL are planned. The most specific choice wins: conversation, then agent, then workspace, then default.
- **Customisation (planned).** You will change a workspace while you use it, one small step at a time: a plugin, a link, a small script, a view, a schedule. Each step will be previewed, kept or undone on its own, and listed with the conversation it came from.

## More
The design is documented in the project's wiki, in [`.papote/wiki/`](.papote/wiki/overview.md): start at the Overview. Papote's Wiki tab shows it with its diagrams.

## Build from source
You need Rust, Node.js and pnpm. In short:

```sh
pnpm install
pnpm build:plugins
cd shell
pnpm dev        # shell in a browser + server, demo provider, no API key
pnpm dev:app    # the desktop app
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the prerequisites, the tests and checks, and how to send a change.

## License
Papote's source is public, under the [Business Source License 1.1](LICENSE). In short:
- **Free to use**, personally or commercially, including inside your company, and free to read, modify and fork.
- **Not allowed without a commercial license:** offering Papote to others as a hosted service, or selling a product that includes Papote once your revenue is above USD 1M a year.
- **Credit Papote:** software you distribute with Papote in it keeps the [NOTICE](NOTICE) and shows "Built with Papote".
- **Plugins are yours:** the plugin SDK and the message types it shares with Papote (`bindings/`) are [Apache-2.0](crates/papote-plugin-sdk/LICENSE), and a plugin that only uses it may be licensed and sold on any terms.
- **Third-party software:** the licences of the dependencies the desktop app bundles are in `THIRD-PARTY-NOTICES.txt` beside the installed app, made by `pnpm notices`.
- **Becomes open source:** four years after its release, each version of Papote turns Apache-2.0.

Contributions are welcome under the [Contributor License Agreement](CLA.md), which a bot asks you to sign on your first pull request. For a commercial license, see the contact in [LICENSE](LICENSE).
