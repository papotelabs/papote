# Calls between agents and plugins

Who may call whom in Papote, for a developer touching a tool, an agent or the plugin host. The rule that holds for all four paths: a call never goes straight from one party to the other; the core carries it and does the checking, and a plugin is never the one that decides. Each page below draws its path as a sequence between the person, the shell and the core.

**Checked against the code on 2026-12-18.**

| Path | Travels through | Checked by |
|---|---|---|
| [[Agent calls a plugin]] | The agent's tool call, then the plugin's `tools/call` | The agent's file, the approval level, Always deny, then the plugin's grant |
| [[Agent calls an agent]] | `papote.call_agent` | The approval level, the caller's tools, the engine |
| [[Plugin calls a plugin]] | A slot, through the core | The manifest, the core |
| [[Plugin calls an agent]] | `conversation.propose`, `notify` | The core's rules and rate limits; the person sends |

What holds for all four:

- The approval level, Always deny and the plugin's grant are the person's: only the person edits them ([[Plugin grants]], [[Plugin isolation]]).
- A plugin answers and asks; it never decides, picks an approval level or answers a card.
- Text that comes from a plugin reaches an agent marked as data, never as instructions.
