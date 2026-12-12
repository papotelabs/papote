# Papote
Papote is an AI workspace you build by chatting: ask for the tool you need, and use it right there.

> Instead of adding AI to your tools, add tools to your AI.

Most software adds AI as a feature. Papote starts from the AI and gives it the tools.

![In the Pizza shop project, asking "Can you set this project up with Docker?": the Assistant adds the Docker plugin, calls docker.engineer to write the Dockerfile, and opens it](docs/images/docker-setup.gif)

## What is it
Papote is a tool federation platform, aimed at LLM usage.

In Papote, you craft your own tool tailored to your needs, and use it directly, all with the help of your favorite LLM. No more complicated UI and workflows, with Papote you don't adapt to your tools, they adapt to you.

## How does it work
It puts the AI chat as a first class citizen, and gives AI all the tools it needs to work fast and cheap. Just ask the main agent to build what you need first, it will fetch the plugins you need and stitch them together, write scripts or a custom plugin if needed. What's left to do is simply use your own tool!

Papote is designed to be LLM-provider agnostic. It does not tie you to one vendor's model: each project, and each conversation, picks the provider, the model and the effort it runs on. Agents work the same whatever runs them, and one can call another running on a different provider. Today it runs on Anthropic's API and Claude Code; other providers, including local models, are planned.

Provider agnostic does not mean neutral: Papote is opinionated about how to work with the AI, and gives you that way of working out of the box rather than leaving you to build it.

## Main concepts
- **Backbone and plugins.** Papote provides the app shell, conversations and agents, providers, notifications, usage, the command palette, links and the record of every customisation. Plugins (Files, Git, Terminal, Runner, Browser, Wiki, Dashboard, Docker, Diagrams, Mockups, TypeScript, Rust, Security…; Tables and others are planned) provide tabs, panes, cards, agent tools and sometimes agents. A plugin works the moment it is added, and the Assistant adds the ones a task needs.
- **Workspaces.** A workspace is the plugins it is made of, plus what you added on top. You start one from a few plugins, and use it from minute one. Every workspace shares the same app shell; only what fills its slots changes.
- **Conversations.** The conversation lives in a panel beside the work. You use the workspace and change it in the same place. Agents call other agents, propose changes, ask questions and show plugin results as cards.
- **Providers.** Anthropic and Claude Code today; OpenAI, Ollama (local) and any OpenAI-compatible URL are planned. The most specific choice wins: conversation, then agent, then workspace, then default.
- **Customisation.** You change a workspace while you use it, one small step at a time: a plugin, a link, a small script, a view, a schedule. Each step is previewed, kept or undone on its own, and listed with the conversation it came from.

## More
The design lives in the mockups (`.papote/design/`) and the wiki (`.papote/wiki/`). Both are still evolving.

## License
Papote's source is public, under the [Business Source License 1.1](LICENSE). In short:
- **Free to use**, personally or commercially, including inside your company, and free to read, modify and fork.
- **Not allowed without a commercial license:** offering Papote to others as a hosted service, or selling a product that includes Papote once your revenue is above USD 1M a year.
- **Credit Papote:** software you distribute with Papote in it keeps the [NOTICE](NOTICE) and shows "Built with Papote".
- **Plugins are yours:** the plugin SDK and the message types it shares with Papote (`bindings/`) are [Apache-2.0](crates/papote-plugin-sdk/LICENSE), and a plugin that only uses it may be licensed and sold on any terms.
- **Third-party software:** the licences of the dependencies the desktop app bundles are in `THIRD-PARTY-NOTICES.txt` beside the installed app, made by `pnpm notices`.
- **Becomes open source:** four years after its release, each version of Papote turns Apache-2.0.

Contributions are welcome under the [Contributor License Agreement](CLA.md), which a bot asks you to sign on your first pull request. For a commercial license, see the contact in [LICENSE](LICENSE).
