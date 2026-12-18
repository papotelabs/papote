# Agents

An agent is a model with Papote's tools and its own instructions, defined by a Markdown file the person can read and change. Every conversation runs one agent; the **Assistant** is the first and the default, and hands each task to the agent whose description fits. Part of [[Features]].

## What the person can do

- Papote ships its own agents: the Assistant, the **agent writer** (writes agent files), the **Settings agent** (changes settings for the person) and the **teacher** ([[Learning from conversations]]). On Home, outside any workspace, the Assistant tells the person to make a workspace first.
- A workspace adds its own agents as files in its `.papote/agents` folder, and each plugin added to it can lend agents, named after the plugin.
- The person picks the agent, provider, model and effort of a conversation from the chip in its head ([[Providers and models]]), and sets each agent's defaults for the workspace in Settings › Agents › Agent defaults.
- An agent can be overridden for one workspace with a file of the same name in the workspace's overrides folder. The Assistant's override starts as a copy of the shipped file.
- Agents call each other ([[Agent calls]]).

## What to expect

- An agent file that breaks a rule is listed with its problem and not loaded. A setting Papote does not know is kept and ignored. Files over 256 KiB are refused.
- An agent can ask for a model tier (fast, balanced or best) instead of a model name.
- What an agent is told comes in a fixed order: Papote's rules, then the workspace and its plugins, then the workspace's own instructions, and last the agent's own text.
