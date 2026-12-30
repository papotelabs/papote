# A software project

You work on an app in Papote, but the issues and the CI results live on GitHub, so you keep switching windows. This page shows how to bring them into a tab next to your code, and what else a software workspace can hold.

## What to ask

If the repository is already on your computer, create a workspace from its folder. If not, give its URL to the Assistant on Home, for example "Make a workspace from https://github.com/you/your-app.git", and it clones it.

Then write in the workspace's chat:

> I keep switching to GitHub for issues and CI. Put them in a tab here.

![In the Pizza shop project, asking for GitHub issues and CI in a tab: an agent builds the tab, asks for permission, then fixes issue 42 from the same window](../images/issues-tab.gif)

Or, more broadly:

> Set this workspace up to work on my app.

## What the Assistant will ask

- The stack, and how the app is run and tested.
- Where it is deployed.
- The issue tracker (GitHub Issues, or another one with an API).
- What you want done first.

Have ready: the repository, cloned or opened, and access to the tracker. For GitHub that is a personal access token, which you type into the plugin's settings when asked, never into the chat.

## What the workspace gets

Plugins that come with Papote: Git, Files, Runner, the language's plugin (Rust or TypeScript), Terminal, Browser, Security and Dashboard, plus Docker when the project is containerised. Browser and Docker are experimental: the Assistant can add them only once Settings › Experimental › Experimental plugins is on.

The workspace's own plugin (a power plugin) holds what the project lacks in Papote. For the request above:

- An Issues tab, placed after the Git tab. It shows the CI status of each branch and the open issues, read from GitHub's API by the plugin's backend with the token kept as a `secret` setting.
- A tool that reads the tracker, so an agent can fetch an issue's text and comments.
- A Dashboard panel of open issues, and a deploy status if you asked for one.

From the tab you pick an issue and ask in the chat, for example "Fix #42". The agent reads the issue with the plugin's tool and works on it. When the conversation has its own working folder, the agent works in a Git worktree that the Git plugin makes for it, so your checkout is not touched. You review the change in the usual tabs, then the agent can open a pull request (Git's `git.create_pull_request`), after asking you if your approval level says so.

The plugin's ids, tool names and the tab's layout are examples. The Assistant builds what you described, and nothing you did not ask for.

## What runs on its own

- The dev server and the tests, saved as Runner scripts. Each script needs your Allow in the Runner tab before it first starts.
- A timer in the plugin's backend that polls CI status and refreshes the Issues tab. The timer runs only while Papote is open and, after you restart Papote, only once you use this workspace again.

## Agents and outside services

- The language plugin brings its agents: writer, reviewer, tester and debugger for Rust or TypeScript. The Runner brings `runner.engineer`, Docker brings `docker.engineer`.
- The Assistant adds a project agent only when the work calls for one, for example `release` or `support`, with the model tier it needs.
- Outside services: the tracker's API and the CI's API, reached from the plugin's backend.
- MCP servers you name, by their URL. MCP servers are experimental: they work once Settings › Experimental › MCP servers is on.

## Dashboard

- Diagnostics, from the Rust or TypeScript plugin.
- Runs, from the Runner.
- Open issues, from the workspace's own plugin.
- Needs you: the conversations waiting for you.

## Start small

Ask for the Issues tab first. It is useful from day one and shows the token works. Then add the Runner scripts for the dev server and tests, then the Dashboard. Add a project agent or an MCP server only when a task keeps coming back that they would handle.
