<div align="center">
  <img src="crates/papote-app/icons/icon.png" alt="Papote logo" width="120" height="120">

  <h1>Papote</h1>

  <p>
    <strong>An AI workspace you build by chatting</strong>
  </p>

  <p>
    <a href="https://papotelabs.com/download/">Download</a>
    ·
    <a href="#install">Install</a>
    ·
    <a href="CHANGELOG.md">Changelog</a>
    ·
    <a href="CONTRIBUTING.md">Contributing</a>
  </p>

  <p>
    <a href="https://sonarcloud.io/summary/new_code?id=papotelabs_papote"><img src="https://sonarcloud.io/api/project_badges/measure?project=papotelabs_papote&metric=alert_status" alt="Quality Gate Status"></a>
    <a href="https://sonarcloud.io/summary/new_code?id=papotelabs_papote"><img src="https://sonarcloud.io/api/project_badges/measure?project=papotelabs_papote&metric=coverage" alt="Coverage"></a>
    <a href="https://sonarcloud.io/summary/new_code?id=papotelabs_papote"><img src="https://sonarcloud.io/api/project_badges/measure?project=papotelabs_papote&metric=sqale_rating" alt="Maintainability Rating"></a>
  </p>
</div>

https://github.com/user-attachments/assets/9ccf868a-def1-4735-a90a-b53baab9933f

> Instead of adding AI to your tools, add tools to your AI.

Papote is a desktop app for working on code with AI agents. When you need a tool it doesn't have, ask for it. The Assistant adds a plugin that does it, or has an agent write one, and you use it in the same window.

You decide what that tool can reach. Papote lists the files, programs, addresses and secrets a plugin asks for, and you can refuse any of them. Plugins run in a sandbox, except power plugins with a native backend, which Papote marks with a warning. A plugin written for your workspace can be one of those, so read the card before you accept it.

![The Papote window on a pizza shop project: tabs for files, Git, scripts, terminal and wiki, the diff of a new test, and the conversation where an agent added a pizza and ran the tests](docs/images/papote-window.png)

It is still early, before 1.0, and made for Windows. On Linux it has only had a first trial from source, with no installer yet; on macOS it has not been tested.

## Table of contents

- [Install](#install)
- [Features](#features)
- [Use cases](#use-cases)
- [Privacy and security](#privacy-and-security)
- [To be done](#to-be-done)
- [Contributing](#contributing)
- [License](#license)

## Install

1. Download the Windows installer from the [download page](https://papotelabs.com/download/) or from the [releases](https://github.com/papotelabs/papote/releases), and run it.
2. Set up [Claude Code](https://docs.claude.com/en/docs/claude-code/setup) and sign in with `claude auth login`. Papote can use other AI providers, but Claude is the only one really tested so far.
3. Start Papote and create a workspace from a new folder or an existing one. To start from a Git repository, give its URL to the Assistant on Home, which clones it.

**Windows may warn you.** The installer isn't code-signed yet, so SmartScreen can show "Windows protected your PC". To check your copy first, run `Get-FileHash <installer>` in PowerShell and compare the result with `SHA256SUMS` on the same [release](https://github.com/papotelabs/papote/releases). If they match, choose **More info**, then **Run anyway**. If you'd rather not, [CONTRIBUTING.md](CONTRIBUTING.md) explains how to run Papote from source.

If Papote doesn't find Claude Code, press **Detect** in Settings › Agents & models › Providers. Without a provider it runs a demo that only echoes what you type.

Papote checks for updates of itself and its plugins. You can turn that off in Settings › Experimental.

### If something goes wrong

[Open a bug report](https://github.com/papotelabs/papote/issues/new?template=bug_report.yml) with your Papote version (Settings › Papote › Updates) and what you did.

The log helps most. Paste `%LOCALAPPDATA%\app.papote\logs` in the File Explorer address bar and take `papote.log`, or `papote.old.log` for older entries. If Papote doesn't start, **Open logs** on its start screen opens it. Issues are public and the log can hold folder names from your computer, so read it before you attach it.

Report a security problem privately instead: see [SECURITY.md](SECURITY.md).

## Features

### Make it your own

Papote is meant to be changed, and you change it by asking, in the same window you work in.

- **Build your own tool.** Describe what you need, and the Assistant adds it or has an agent write it.
- **Custom agents.** Each agent is a Markdown file you can edit, or ask an agent to write, and share through Git.
- **Self-improving.** A teacher agent reads the conversations you pick and suggests better instructions for your agents. You apply or skip each one.
- **The tools you already use.** Connect them through external MCP servers (experimental).
- **Safe to experiment.** You can go back to a plugin's previous version, and safe mode starts Papote without the plugins' interface changes.
- **Everything is connected.** No need to dig through the settings: an agent can change them for you or point you to the right place.

Papote comes with plugins for files, Git, terminals, a wiki, dashboards and more, and you can remove any of them. An online marketplace, to find and share other plugins, is [underway](#to-be-done).

### Use fewer tokens

Tokens cost money and fill the model's context, and much of what an agent reads is noise. Papote cuts it in several places:

- **Shorter command output.** [RTK](https://github.com/rtk-ai/rtk), which comes with Papote, trims the output of tests, type checks, searches and Git before the model reads it. RTK claims up to 90% less output, though the total cost drops by much less. The full output is saved in case the agent needs it.
- **Tools made for the job.** In a Rust project, for example, running the tests returns the counts and the failures instead of the whole log.
- **Mixed swarm.** An agent can pass parts of its work to specialised agents. Each sees only its task and can have its own model and effort, so simple work can go to a cheaper model.
- **Files read in parts.** Agents can search first, get an outline, then read only the lines they need, and an edit doesn't send the whole file back.
- **Long conversations made shorter.** They can be compacted into a summary for the model, while you keep every message.

### Conversations and agents

- **Chat and result side by side.** Ask for a change and see it in the tab next to the chat, without switching windows.
- **Design tools.** Agents can draw a mockup of a screen, so you can correct it before any code is written.
- **One Assistant to ask.** You don't have to know which agent to use, because the Assistant passes the task to the one that fits.
- **Several agents, one repository.** Each can work in its own copy (a Git worktree), so they don't overwrite each other's files.
- **Long tasks in the background.** Agents work in their own conversations and report back, while you keep talking.
- **Many conversations, no lost thread.** The list shows which ones are working and which ones are waiting for you.
- **Questions instead of wrong guesses.** When something is unclear, agents ask on a card and wait for your answer.
- **Help with errors.** Investigate starts a conversation that already has the error and where it happened.
- **Model flexibility.** Change the model, effort or provider in the middle of a conversation and keep its history.

### Security and visibility

- **Plugin isolation.** Plugins run in a WebAssembly sandbox, except the programs they run and power plugins with a native backend.
- **Interrupted as often as you want.** Choose anything from a question before every action to none at all, or write your own levels.
- **Notifications when you're needed.** Leave Papote in the background: Windows notifications and sounds tell you when an agent needs you, and do not disturb stops them.
- **Rules for one conversation.** Loosen them there, even while it is running, and keep them strict everywhere else.
- **An "Always deny" list.** Put what must never happen on it, and no approval level can override it.
- **Approvals you understand.** Explain puts a card or a tool call in plain words, with the risk of each choice.
- **Control over what plugins reach.** You see the files, programs, addresses and secrets a plugin asks for, and can block any of them.
- **A record of what plugins do.** The Activity log shows what each one used and what it was refused.
- **Leaked secrets found early.** Search your files and Git history for them before someone else does.
- **Keys that agents never see.** Your API keys and tokens are encrypted, and only the plugin they were saved for can read them.
- **The story behind a line of code.** Open the conversation that wrote it and ask why it is there.
- **Costs you can see.** Papote shows what a conversation costs while it runs.
- **No surprise bill.** Set a limit on steps or cost, and a turn that reaches it stops and asks you.

## Use cases

What you could ask Papote to build, with the questions it will ask you and what you get:

- [A software project](docs/use-cases/software-project.md): issues and CI in a tab next to your code.
- [Personal budget](docs/use-cases/personal-budget.md): bank statements sorted by category, and a warning before you pass a limit.
- [Trip planning](docs/use-cases/trip-planning.md): bookings, places and days in one itinerary.

## Privacy and security

Papote has no account and no telemetry. Conversations and settings are stored on your computer, and what an agent needs to answer is sent to the provider you chose. [PRIVACY.md](PRIVACY.md) has the details.

Plugins run in a WebAssembly sandbox, with two exceptions: the programs a plugin runs, and power plugins with a native backend.

API keys and tokens saved in Papote are encrypted with a key kept in Windows Credential Manager, or protected by a master password if you set one.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## To be done

- Online marketplace: find plugins made by other people and share your own. For now, the Marketplace in the app lists Papote's own plugins.
- Remote backend: leave agents working on another machine when your computer is off, and reach them from the desktop app or a browser. A first version is there but experimental and off by default: [how to set it up](deploy/remote/README.md). There is no phone app yet.

## Contributing

Report bugs and ask for features in the [issues](https://github.com/papotelabs/papote/issues). To send a change, read [CONTRIBUTING.md](CONTRIBUTING.md) first. A bot will ask you to sign the [Contributor License Agreement](CLA.md) on your first pull request.

## License

Papote is under the [Business Source License 1.1](LICENSE). You can use it for free, personally or at work, and read, modify and fork the code. Four years after its release, each version becomes Apache-2.0.

You need a commercial license to offer Papote to others as a hosted service, or to sell a product that includes it once your revenue is above USD 1M a year. The contact is in [LICENSE](LICENSE).

If you distribute software with Papote in it, keep the [NOTICE](NOTICE) and show "Built with Papote".

The plugin SDK and the message types in `bindings/` are [Apache-2.0](crates/papote-plugin-sdk/LICENSE), so a plugin that only uses them can have any license and be sold. The licenses of bundled dependencies are in `THIRD-PARTY-NOTICES.txt`, next to the installed app.
