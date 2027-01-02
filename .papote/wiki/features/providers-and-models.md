# Providers and models

Papote does not tie a conversation to one vendor: each conversation runs on a provider, a model and an effort, and the person can change them between turns. This page is about picking them; what they cost is in [[Usage and caps]]. Part of [[Features]].

The chip's panel and how the other pickers of these choices are to change are specified in [[PAME selectors redesign]]; the panel is built (2026-12-31), the forms and model-only pickers are not.

## What the person can do

- **Providers that run today:** Anthropic's API (needs an `ANTHROPIC_API_KEY` in the environment) and Claude Code (the `claude` program, signed in on a Claude subscription). Without either, Papote starts on a **demo** provider that only echoes, and says so. Ollama runs turns too once it answers at `127.0.0.1:11434` with a pulled model ([[#Ollama]]). Detect also looks for Codex and an OpenAI key, but neither runs turns yet.
- Settings › Agents & models › Providers has the **Detect** button and the person's default provider.
- A conversation's head has a chip for agent, provider, model and effort (agent · provider dot · model · effort). It opens a panel ([AgentPanel.tsx](file:shell/src/ui/dock/AgentPanel.tsx)) where the person picks the **provider first, then one of its models**: three columns (Agent, Provider, Model) wherever the window has room, from the side dock too, or one step at a time in a small window. A provider change applies at once and keeps the model if the new provider offers it, else takes its default. Providers not set up are one line, "N not set up", with a link to Settings › Agents & models › Providers. Effort (Auto, then low, medium, high or max; disabled for a model that takes none) sits in the panel's foot, with Approval in an open conversation. On an outside agent with a plan, its usage is a line under the model list.
- A change of provider or agent applies from the next turn; the conversation keeps its history, so it may move to another provider midway. A change of model or effort made while a turn runs applies from the next model call on an API provider, and from the next turn on an outside agent (Claude Code, Codex, Gemini CLI). The panel says which fields wait for the next turn, from the `nextTurn` list `conversation.choose` answers ([[Approval levels#Changing the level mid-turn]]).
- The tools a conversation has are not in the chip's panel: they are **Tools…** in the conversation's ⋯ menu ([[PAME selectors redesign#This conversation]]).
- **Tiers.** An agent file can ask for a tier (fast, balanced or best). Settings › Agents & models › Model tiers maps each tier to a model per provider; by default the newest Haiku, Sonnet and Opus. An unmapped tier uses the nearest mapped one.

## What to expect

- A new conversation starts on a forced provider if one was set at launch, else the person's saved default if it is available, else Anthropic's API when a key is present, else Claude Code when usable, else the demo.
- Its model and effort come from the most specific choice: the conversation's own, then the agent's default in the workspace (Settings › Agents & models › Agent defaults), then the agent file, then the workspace's general default. A choice that names something not available is skipped.
- Its approval level follows the same order, ending at Only most important ([[Approval levels]]).

## Ollama

**Built 2027-01-01.** Turns go through Ollama's native `POST /api/chat`, not its OpenAI-compatible `/v1`, which takes no context size and silently cut the start of a long prompt ([lib.rs](file:crates/papote-provider-ollama/src/lib.rs)).

- **Context size.** Each call names `options.num_ctx`: room for the prompt plus the output cap, in powers of two from 8,192, up to the model's maximum read once from `/api/show` ([window.rs](file:crates/papote-provider-ollama/src/window.rs)). The size never shrinks for a model while the provider lives, so Ollama does not reload the model between turns or for a side call (a title, a compaction).
- **Nothing is cut silently.** Each call sends `truncate: false`. When Ollama refuses a prompt as too large for the size, it is resent once at a size from Ollama's own count; past the model's maximum the turn fails as context full ([network.rs](file:crates/papote-provider-ollama/src/network.rs)). An answer that outgrows the context fails as context full too ([errors.rs](file:crates/papote-provider-ollama/src/errors.rs)).
- **Memory.** A large context takes more memory, so a model may run partly on the CPU, and slower.
