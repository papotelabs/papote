# Approval levels

An approval level answers, for each act an agent attempts (a tool call, a program, adding a permission to a plugin), whether to **allow** it, **ask** the person on a card, or **deny** it. The person picks a level per conversation and edits the levels per workspace. Part of [[Features]].

## How an act is decided

Papote checks these in order and stops at the first that applies:

```mermaid
flowchart TD
  A["An agent wants to act"] --> L{"A locked row, and the level has an Ask row?"}
  L -- yes --> ASK
  L -- no --> D{"On the Always deny list?"}
  D -- yes --> NO
  D -- no --> R{"A rule of the level matches the act and its size?"}
  R -- "yes: Allow" --> YES
  R -- "yes: Ask" --> ASK
  R -- "yes: Deny" --> NO
  R -- no --> E{"Everything else says"}
  E -- Allow --> YES
  E -- Ask --> ASK
  E -- Deny --> NO
  ASK["A card asks the person; the turn waits"] --> C{"The person confirms?"}
  C -- yes --> YES
  C -- no --> NO
  YES["The act runs"]
  NO["Refused; the agent is told why"]
```

## The levels

| Level | Behaviour as shipped |
|---|---|
| Ask every | Asks before every act |
| Ask for shells | Allows, but asks for large programs, medium or large tool calls, calling an agent, changing settings, adding a plugin or a tool, a grant and any network host |
| Only most important | The default; Everything else Allow, `network:*` → Ask (a host of `papote.run_trimmed`); the locked rows and the cards every level shows still ask |
| Never ask | No Ask row at all: Allow, and no card; only a Deny refuses |

Migrations 34 and 35 of the store replaced the stored copies of the two last presets that still held their 0.1.17 rows, with or without **Always allow**'s rows on top; a copy the person edited is kept ([presets_migration.rs](file:crates/papote-store-sqlite/src/presets_migration.rs)).

Up to 0.1.17 the locked rows asked on every level. Migration 40 therefore gives every stored level with no Ask row, except today's Never ask, the three locked rows as rows of its own, first in its list, so it keeps asking before those acts and shows Papote's own cards ([locked_rows_migration.rs](file:crates/papote-store-sqlite/src/locked_rows_migration.rs)). It covers every workspace and the template. A level made on a beta to ask nothing cannot be told apart and gets them too; removing the three rows makes it ask nothing again.

## Never ask never asks

A level with no Ask row ([`never_asks`](file:crates/papote-core/src/permission_items/level.rs): Everything else is not Ask and no rule asks, so a copy or edit of Never ask keeps this until an Ask row is added) shows no card:

- The locked rows (`plugin.grant:*` · large, `workspace.delete:*`, `tool.add:*` · large) do not apply.
- A host of `papote.run_trimmed`, a security settings change, `add_plugin_source`, `propose_plugin` (added as if Add were pressed; its tools are offered from the agent's next step, on an outside agent too), `send_message` and a move to a looser level all go ahead. Each tool result says it was not asked ([unasked.rs](file:crates/papote-core/src/engine/unasked.rs)).
- Only a Deny refuses: a row of the level, the Always deny list, or a plugin's Blocked list. `papote.ask` still shows.
- Still a card: `link_mcp` (the person fills it in), proposing a plugin that is not installed (the shell's Marketplace installs it), and a plugin's own `confirm.ask`.

## Autonomy

Each agent's Permissions section says what its conversation's level does, written from the level's rows ([[Agents › Instructions#The Permissions section]]). On a level that lets every everyday act through (Only most important, Never ask, or a level of the person's that lets as much through), it adds the Autonomy paragraph ([permissions.md](file:crates/papote-core/src/permissions.md)), which the "plugins first" rule in [instructions.rs](file:crates/papote-core/src/instructions.rs) defers to: an agent reaches the result with what is at hand (`curl` through `papote__run_trimmed` rather than proposing a browser plugin) before it proposes a plugin or requests a permission. It still asks clarifying questions, and never works around a refusal.

## Changing the level mid-turn

A level change (the chip, or `papote.set_conversation_level`) applies to a running turn from its next gate decision (tool call, program, host, grant), on every provider ([choice_switch.rs](file:crates/papote-core/src/choice_switch.rs), [live_choice.rs](file:crates/papote-core/src/engine/live_choice.rs)). A card already shown is not judged again; a running command keeps its level for its hosts. Model and effort: [[Providers and models]].

## What the person can do

- A level is an ordered list of rules (what, how big, then Allow, Ask or Deny; the first match wins) ending with **Everything else**. The person edits a level, adds their own, and keeps an **Always deny** list whose items are refused with no card, above every level.
- Settings › Agents › Approval levels edits them. Each permission has a size (small, medium, large); Settings › Agents › Risk sizes changes the table for every workspace.
- The conversation's level shows on its chip. A conversation outside a workspace uses the template that new workspaces copy.

## What to expect

- Some rows are locked and ask on every level that asks at all: a large grant to a plugin, deleting a workspace, and adding a large tool. A level with no Ask row (Never ask) has none.
- When the level says Ask, the turn waits on a card; when it says Deny, the agent gets an error and is told which row refused.
- Each workspace has its own copy of the levels, taken from the template when it was made; changing the template later changes no workspace. A conversation whose level was removed falls back to Only most important.
- An agent cannot raise its own level: a called agent keeps the caller's ([[Agent calls]]).
