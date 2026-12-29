# PAME selectors redesign

PAME is the four choices that say how a conversation runs: **P**rovider, **A**gent, **M**odel and **E**ffort. This page is the design spec, decided on 2026-12-21, for redesigning the controls that pick them. It is for whoever builds it; nothing here is built yet. The current chip is described in [[Providers and models]] and [[Agents]].

Mockups (in `.papote/mockups/pame/`):

- [Overview: current selectors](mockup:pame/Overview%20-%20current%20selectors)
- [Proposal 1: chip and panel (conversation)](mockup:pame/Proposal%201%20-%20Chip%20and%20panel%20%28conversation%29)
- [Proposal 2: key states](mockup:pame/Proposal%202%20-%20Key%20states)
- [Proposal 3: form fields (inherited states)](mockup:pame/Proposal%203%20-%20Form%20fields%20%28inherited%20states%29)
- [Proposal 4: model-only picker and tiers](mockup:pame/Proposal%204%20-%20Model-only%20picker%20and%20tiers)
- [Alternative: forms use the chip (B)](mockup:pame/Alternative%20-%20Forms%20use%20the%20chip%20%28B%29), considered, not chosen

Where a mockup and a decision below differ, the decision wins (the mockups say "Most used · last 30 days" and "Inherited: X"; the decisions are "Recently used" and "Inherited from X (value)").

## Today

The same four choices are offered by three families of controls, with three widgets and three ways of saying "not set". Names below were checked in the code on 2026-12-21.

| Group | What it is | Where it is used |
|---|---|---|
| 1. Agent chip and panel | One chip (`AgentChip`) opening one panel (`AgentPanel`): a list for the agent, a segmented control for the provider, a list for the model, a segmented control for the effort, then Approval and Tools. | Conversation header: [[file:shell/src/ui/dock/AgentChip.tsx]], [[file:shell/src/ui/dock/AgentPanel.tsx]], [[file:shell/src/ui/dock/ToolsSection.tsx]]. New-conversation form: [[file:shell/src/ui/dock/StartForm.tsx]]. Home prompt: [[file:shell/src/ui/HomePrompt.tsx]]. Plugin views, as the component `ui-agent-chip`: [[file:shell/src/ui/plugins/RemoteAgentChip.tsx]] (used by [[file:plugins/dashboard/views/automationForm.ts]]). |
| 2. One plain Select per field | Four separate `Select` fields, "not set" worded per screen. | Review of a prepared conversation: [[file:shell/src/ui/dock/ReviewSetup.tsx]]. Settings › Agent defaults: [[file:shell/src/ui/settings/AgentDefaults.tsx]] (with [[file:shell/src/ui/settings/AgentRow.tsx]]). Settings › Prepared conversations editor: [[file:shell/src/ui/settings/PreparedEditor.tsx]]. |
| 3. Model-only pickers | A plain Select of flat "provider · model" strings: no search, no groups. | Settings › Model tiers: [[file:shell/src/ui/settings/Tiers.tsx]]. Settings › General › Auto title: [[file:shell/src/ui/settings/AutoTitle.tsx]]. Turn-failed retry ("Switch model"): [[file:shell/src/ui/cards/TurnFailedCard.tsx]], [[file:shell/src/state/turnFailedStrings.ts]]. Compact with a model: `CompactPopover` in [[file:shell/src/ui/dock/ConversationMenu.tsx]]. Learn dialog: [[file:shell/src/ui/dock/LearnDialog.tsx]]. |

The shared state and wording are in [[file:shell/src/state/pame.ts]] (`Pame`, `providerDot`, `shownModel`, `takesEffort`, `effortNotSetLabel`) and [[file:shell/src/state/pameStrings.ts]] (today `effort.notSet` is "Not set ({effort})").

What is wrong with it: the same four choices use three widgets; "not set" reads "Default", "Inherited" or "Not set (high)" depending on the screen; provider dots, "no effort" notes and the model-no-longer-offered state exist only in the chip; the agent list does not scale past a dozen agents.

## Decisions

All made by the person on 2026-12-21.

### One design for the three groups

The three groups are redesigned together on one shared design: the same lists, the same wording and the same states everywhere.

### One model list

- **Provider and Model merge** into a single searchable list grouped by provider. Picking a model sets its provider. There is no Provider control any more.
- A model that several providers offer (for example a Llama model from both Ollama and Mammouth) is listed once per provider group, each row with its provider dot.
- When a search is typed, the groups give way to a flat list and each row names its provider inline after the model, so identical names can be told apart.
- The chip shows the provider dot before the model; its tooltip names "Provider · model".

### Agent picker

A search box, then a **Recently used** group with the 3 agents picked most recently, then **All agents** A to Z. An agent in the recent group is also listed under All agents; the picked one is highlighted in both. It is recency, not frequency: the person chose it over a count of the last 30 days. It applies to the chip panel and to the Agent field in forms. While a search is typed, the groups keep their order and show only matching rows (name and description); Enter picks the first row, Esc clears the search. The "Not set" row of a form field stays pinned above the search.

### Effort

A segmented control whose first segment is **Auto (level in force)**, for example "Auto (high)". For a model that takes no effort the whole control is disabled, with the reason ("This model takes no effort"); the stored value is kept for when the model changes. The level in force is always named, never the word "default".

### One "not set" wording

- Every picker's first option is **Not set (value in force)**.
- A value that comes from a parent reads **Inherited from X (value)**, for example "Inherited from Workspace defaults (Ask for shells)".
- **Reset** is offered only on the agent's own values, in the form "Reset to inherited (Sonnet 4.5)".

### Chip

Order everywhere: **agent · provider dot · model · effort**, plus the approval level only when it is not the default.

### This conversation

Approval and Tools sit under a **This conversation** divider, in the open conversation's panel only. They are not PAME and stay out of forms and out of the New-conversation panel. The panel says that a running turn keeps its model: a change applies from the next turn.

### Forms keep four fields

Group 2 forms keep four separate fields (Agent, Model, Effort, plus Approval where the form has it), each opening the same list as the chip's panel. Alternative B, one chip in forms, was considered and not chosen: four fields can be scanned and tabbed one by one, and an inherited value is easier to read on its own line.

### Model-only pickers

Group 3 pickers use the same model list with a **head group** above the providers:

| Picker | Head group |
|---|---|
| Settings › General › Auto title | Tiers (for example "Tier · fast", with "follows Model tiers"). |
| Compact with a model, Learn dialog | "Same as the conversation (model)". |

Model tiers use the same field, model-only, per provider and per tier, with "Not set (model in force)" first.

### Turn-failed retry

The model list of "Switch model" shows the failed model and the models of unreachable providers greyed and not selectable, each with a short reason on its row: "This model failed", "Provider unreachable: <reason>". The failed model is never preselected. An unreachable provider's group header says so ("Ollama · not running").

## Key states to keep

| State | What the control shows |
|---|---|
| Model with no effort | The effort control is disabled with the reason; nothing pressed; the stored value is kept. |
| Plan model (Claude Code, nothing run yet) | The model is stored as `default` (`PLAN_MODEL` in `pame.ts`). The row sits first in its provider group and says "the plan picks · last ran: Opus 4.1"; once a turn has run, the chip shows the model that ran. |
| Model its provider no longer offers | The current model is kept, greyed, pinned at the top of its group and marked "not offered"; it keeps running until another is chosen. If the provider itself is gone: group header "OpenAI (not configured)" and "Choose another." |
| Outside a workspace | The Agent row is a single locked entry, the Assistant, with the reason inline. The footer says "No workspace defaults here: Papote's default applies." The Approval note says "applies once moved into a workspace". |

## Open points

- Where "recently used" is stored: per workspace or per person. Not decided.
- The Model field's search state in forms is not drawn in the mockups.
- Provider-specific notes (for example "plan 62% used" on Claude Code) move to the provider group header; the exact wording is not drawn.
