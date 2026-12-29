# Providers and models

Papote does not tie a conversation to one vendor: each conversation runs on a provider, a model and an effort, and the person can change them between turns. This page is about picking them; what they cost is in [[Usage and caps]]. Part of [[Features]].

Redesign: how the chip and every other picker of these choices are to change (one model list, recent agents, one "not set" wording) is specified, not built, in [[PAME selectors redesign]].

## What the person can do

- **Providers that run today:** Anthropic's API (needs an `ANTHROPIC_API_KEY` in the environment) and Claude Code (the `claude` program, signed in on a Claude subscription). Without either, Papote starts on a **demo** provider that only echoes, and says so. Detect also looks for Ollama, Codex and an OpenAI key, but none of those runs turns yet.
- Settings › Agents & models › Providers has the **Detect** button and the person's default provider.
- A conversation's head has a chip for agent, provider, model and effort (low, medium, high or max; a model that takes none ignores it). A change of provider or agent applies from the next turn; the conversation keeps its history, so it may move to another provider midway. A change of model or effort made while a turn runs applies from the next model call on an API provider, and from the next turn on an outside agent (Claude Code, Codex, Gemini CLI). The chip says which fields wait for the next turn, from the `nextTurn` list `conversation.choose` answers ([[Approval levels#Changing the level mid-turn]]).
- **Tiers.** An agent file can ask for a tier (fast, balanced or best). Settings › Agents & models › Model tiers maps each tier to a model per provider; by default the newest Haiku, Sonnet and Opus. An unmapped tier uses the nearest mapped one.

## What to expect

- A new conversation starts on a forced provider if one was set at launch, else the person's saved default if it is available, else Anthropic's API when a key is present, else Claude Code when usable, else the demo.
- Its model and effort come from the most specific choice: the conversation's own, then the agent's default in the workspace (Settings › Agents & models › Agent defaults), then the agent file, then the workspace's general default. A choice that names something not available is skipped.
- Its approval level follows the same order, ending at Only most important ([[Approval levels]]).
