# PAME selectors redesign

PAME is the four choices that say how a conversation runs: **P**rovider, **A**gent, **M**odel and **E**ffort. This page is the design spec, decided on 2026-12-21 and revised on 2026-12-31, for redesigning the controls that pick them, and says what of it is built. It is for whoever builds the rest: the agent chip's panel (group 1) is **Built 2026-12-31**; the forms (group 2) and the model-only pickers (group 3) are not, and still work as [[PAME selectors redesign#Today]] describes.

Mockups (in `.papote/mockups/pame/`):

- [Proposal 6: wide panel, provider then model](mockup:pame/Proposal%206%20-%20Wide%20panel%2C%20provider%20then%20model): **approved** on 2026-12-31 for the chip's panel, its narrow fallback included.
- [Proposal 5: wide panel, two columns](mockup:pame/Proposal%205%20-%20Wide%20panel%2C%20two%20columns): not chosen for the panel; its drawing 3 shows the **Tools…** item of the conversation's ⋯ menu.
- [Proposal 1: chip and panel (conversation)](mockup:pame/Proposal%201%20-%20Chip%20and%20panel%20%28conversation%29) and [Proposal 2: key states](mockup:pame/Proposal%202%20-%20Key%20states): redrawn on 2026-12-31 from this spec's earlier version; they still show the merged model list, so they are superseded for the panel.

The first mockups (an overview of the old selectors, Proposals 3 and 4 for forms and model-only pickers, and Alternative B, forms use the chip) are lost. Where a mockup and a decision below differ, the decision wins; where the code and a decision differ, the section says what the code does.

## Today

The same four choices are offered by three families of controls. Names below were checked in the code on 2026-12-31.

| Group | What it is | Where it is used |
|---|---|---|
| 1. Agent chip and panel | One chip (`AgentChip`) opening one panel (`AgentPanel`): Agent, Provider and Model lists, Effort and Approval in a foot (below). | Conversation header: [AgentChip.tsx](file:shell/src/ui/dock/AgentChip.tsx), [AgentPanel.tsx](file:shell/src/ui/dock/AgentPanel.tsx). New-conversation form: [StartForm.tsx](file:shell/src/ui/dock/StartForm.tsx). Home prompt: [HomePrompt.tsx](file:shell/src/ui/HomePrompt.tsx). Plugin views, as the component `ui-agent-chip`: [RemoteAgentChip.tsx](file:shell/src/ui/plugins/RemoteAgentChip.tsx) (used by [automationForm.ts](file:plugins/dashboard/views/automationForm.ts)). |
| 2. One plain Select per field | Four separate `Select` fields, "not set" worded per screen. | Review of a prepared conversation: [ReviewSetup.tsx](file:shell/src/ui/dock/ReviewSetup.tsx). Settings › Agent defaults: [AgentDefaults.tsx](file:shell/src/ui/settings/AgentDefaults.tsx) (with [AgentRow.tsx](file:shell/src/ui/settings/AgentRow.tsx)). Settings › Prepared conversations editor: [PreparedEditor.tsx](file:shell/src/ui/settings/PreparedEditor.tsx). |
| 3. Model-only pickers | A plain Select of flat "provider · model" strings: no search, no groups. | Settings › Model tiers: [Tiers.tsx](file:shell/src/ui/settings/Tiers.tsx). Settings › General › Auto title: [AutoTitle.tsx](file:shell/src/ui/settings/AutoTitle.tsx). Turn-failed retry ("Switch model"): [TurnFailedCard.tsx](file:shell/src/ui/cards/TurnFailedCard.tsx), [turnFailedStrings.ts](file:shell/src/state/turnFailedStrings.ts). Compact with a model: `CompactPopover` in [ConversationPickers.tsx](file:shell/src/ui/dock/ConversationPickers.tsx). Learn dialog: [LearnDialog.tsx](file:shell/src/ui/dock/LearnDialog.tsx). |

The shared state and wording are in [pame.ts](file:shell/src/state/pame.ts) (`Pame`, `providerDot`, `shownModel`, `takesEffort`) and [pameStrings.ts](file:shell/src/state/pameStrings.ts); the panel's pure part (layout, agent rows, effort choices, model rows) is [agentPanel.ts](file:shell/src/state/agentPanel.ts).

What is still wrong outside the panel: groups 2 and 3 use other widgets; "not set" reads "Default", "Inherited" or "Not set (high)" depending on the screen; provider dots, "no effort" notes and the model-no-longer-offered state exist only in the chip.

## Decisions

Made by the person on 2026-12-21, unless dated 2026-12-31. The 2026-12-31 decisions cover the chip's panel (group 1); groups 2 and 3 are not being built now.

### One design for the three groups

The three groups are redesigned together on one shared design: the same lists, the same wording and the same states everywhere. Only group 1 follows it so far.

### Provider first, then model (2026-12-31)

**Built 2026-12-31** ([AgentPanelColumns.tsx](file:shell/src/ui/dock/AgentPanelColumns.tsx)). This replaces, for the chip's panel, the decision of 2026-12-21 "One model list" (Provider and Model merged into one list grouped by provider). The person's reason: "its better if we select provider first, then model".

- The person picks a **provider**, then one of **that provider's models**; the model list has no provider groups. It starts with a count ("12 models") and has a search past eight models.
- Choosing a provider applies at once, with no Apply button. The model stays if the new provider offers it; otherwise it becomes that provider's default. The stored effort does not change.
- The providers set up are listed under **Set up**; the others are one quiet line, "5 not set up", whose tooltip and accessible description say why each is, with the link **Set up ›** to Settings › Agents & models › Providers.
- On an outside agent with a plan, the plan's usage is a line under the model list ("Plan: 5-hour window 53%, resets 18:30 · 7-day 15%", `PlanLine` in [ProviderNotes.tsx](file:shell/src/ui/dock/ProviderNotes.tsx)).

### Wide panel (2026-12-31)

**Built 2026-12-31** ([AgentPanel.tsx](file:shell/src/ui/dock/AgentPanel.tsx), [PanelColumn.tsx](file:shell/src/ui/dock/PanelColumn.tsx)). Three columns, **Agent**, **Provider**, **Model**, 760 px wide and at most 480 px tall. Each list scrolls on its own under its head; the foot stays in view (Effort, Approval, the notes; see [[PAME selectors redesign#This conversation]]).

The panel is wide whenever the **window** has room: at least 776 px wide (760 plus 8 px at each side) and 360 px tall (`panelLayout` in [agentPanel.ts](file:shell/src/state/agentPanel.ts)). The region the chip sits in does not count: from the side dock the panel is drawn in a layer over the page beside it. Decided by the person on 2026-12-31; it replaces "a narrow dock" as a reason for the steps. The layout is read each time the panel opens and while the window is resized.

### Narrow fallback (2026-12-31)

**Built 2026-12-31** ([panelSteps.ts](file:shell/src/ui/dock/panelSteps.ts), [AgentPanelSummary.tsx](file:shell/src/ui/dock/AgentPanelSummary.tsx)). Only in a small window, the panel is a selection in steps, 360 px wide at most (never under 288 px) and 400 px tall at every step:

| Step | Shows | A pick |
|---|---|---|
| Summary (opens here) | Rows Agent, Provider, Model, each with what is chosen; under them the foot, with Effort and Approval | A row opens its step |
| Agent | The agent picker | Returns to the summary |
| Provider | The providers | Goes on to that provider's models |
| Model | The models of the provider named at the step's head | Returns to the summary |

Each choice applies at once: there is no Next or Save, and closing at any step keeps what was chosen. A step opens with focus on its back arrow; back on the summary, focus returns to the row that opened it. Esc goes back one step, then closes the panel.

### Agent picker

**Built 2026-12-31 in the chip's panel only** ([AgentList.tsx](file:shell/src/ui/dock/AgentList.tsx), [recentAgents.ts](file:shell/src/state/recentAgents.ts)); the Agent field of forms is not built.

- A search box, then **Recently used** with the 3 agents chosen last in this workspace and still offered, newest first, then **All agents · A to Z**. An agent in Recently used is listed under All agents too; the check is on its Recently used row. It is recency, not frequency: the person chose it over a count of the last 30 days.
- Recently used shows only when the workspace offers **more than 3 agents**; with 3 or fewer, the list is A to Z alone, with no headings.
- **With a search typed** there is one A to Z list of the matches, no groups. The search matches the label and the name, whatever the case and accents; the chosen agent stays listed whatever the search; "No agent matches" when none does. Esc in a filled search empties it.
- Recently used is kept per workspace on this machine (browser storage, 8 names, newest first); an agent no longer offered is dropped once the workspace's agents are listed. Chosen on 2026-12-31 by the agent building the panel, not by the person.
- Outside a workspace: the Assistant alone, greyed, no search, and "Outside a workspace, the Assistant is the only agent."
- For forms (not built): the "Not set" row stays pinned above the search.

### Effort

**Built 2026-12-31 in the chip's panel** ([AgentPanelFoot.tsx](file:shell/src/ui/dock/AgentPanelFoot.tsx)). A segmented control whose first segment is **Auto (level in force)**, for example "Auto (High)", which clears the effort so the model runs at its own level; then Low, Medium, High, Max. For a model that takes no effort the whole control is disabled, nothing pressed, with the reason "This model has no effort setting."; the stored value is kept for when the model changes. The level in force is named, never the word "default".

### One "not set" wording

Not built: it belongs to the forms (group 2).

- Every picker's first option is **Not set (value in force)**.
- A value that comes from a parent reads **Inherited from X (value)**, for example "Inherited from Workspace defaults (Ask for shells)".
- **Reset** is offered only on the agent's own values, in the form "Reset to inherited (Sonnet 4.5)".

### Chip

**Built.** Order: **agent · provider dot · model · effort**, plus the approval level only when it is not the default. Its tooltip names agent, provider, model and effort.

### This conversation

**Built 2026-12-31.** The panel's foot holds Effort, then, in the open conversation's panel only, Approval beside the notes: which fields a running turn keeps until the next, that a change makes the next model call reread the conversation at full price, and the link "Defaults: Settings › Agent defaults" ("Outside a workspace, Papote's defaults apply." outside one). A choice that failed is said at the foot's top, with Investigate. Approval is not PAME and stays out of the New-conversation panel.

**Tools** left the panel (decided and built 2026-12-31) for a **Tools…** item, because agents can now request tools themselves; it stays reachable there, since only the person removes tools. Tools… is in the conversation's ⋯ menu, its header's right-click menu and its list row's right-click menu, wherever its agent chip shows (not on an automated run) ([ConversationMenu.tsx](file:shell/src/ui/dock/ConversationMenu.tsx), [dockMenus.ts](file:shell/src/ui/dock/dockMenus.ts)). The item's detail says only how many tools were changed in this conversation ("2 changed"), and nothing when none was. It opens the dialog "Tools of this conversation" ([ToolsDialog.tsx](file:shell/src/ui/dock/ToolsDialog.tsx)) with the list of [ToolsSection.tsx](file:shell/src/ui/dock/ToolsSection.tsx), read again at each opening.

### Forms keep four fields

Not built. Group 2 forms keep four separate fields (Agent, Model, Effort, plus Approval where the form has it), each opening the same list as the chip's panel. Alternative B, one chip in forms, was considered and not chosen: four fields can be scanned and tabbed one by one, and an inherited value is easier to read on its own line.

### Model-only pickers

Not built. Group 3 pickers use the same model list with a **head group** above the providers:

| Picker | Head group |
|---|---|
| Settings › General › Auto title | Tiers (for example "Tier · fast", with "follows Model tiers"). |
| Compact with a model, Learn dialog | "Same as the conversation (model)". |

Model tiers use the same field, model-only, per provider and per tier, with "Not set (model in force)" first.

### Turn-failed retry

Not built. The model list of "Switch model" shows the failed model and the models of unreachable providers greyed and not selectable, each with a short reason on its row: "This model failed", "Provider unreachable: <reason>". The failed model is never preselected. An unreachable provider's group header says so ("Ollama · not running").

## Key states to keep

What the chip's panel shows, checked in the code on 2026-12-31:

| State | What the panel shows |
|---|---|
| Model with no effort | The effort control is disabled with the reason; nothing pressed; the stored value is kept. |
| Plan model (Claude Code) | The model is stored as `default` (`PLAN_MODEL` in [pame.ts](file:shell/src/state/pame.ts)). The chip and the summary show the model that last ran it, or "Claude Code's plan model" before any run. |
| Model its provider no longer offers | The current model is kept, greyed, first in the provider's model list and marked "not offered", with "The provider no longer offers this model: it keeps it until you choose another."; Effort is disabled ("Not known for a model the provider no longer offers."). If the provider itself is gone, the Model column says "This provider is no longer configured: choose another." |
| Outside a workspace | The Agent list is the Assistant alone, greyed, with the reason inline. The foot says "Outside a workspace, Papote's defaults apply."; with Approval shown, "Commands run only in a workspace: this applies once the conversation is moved into one." |

## Open points

- Groups 2 and 3 (Settings forms and model-only pickers): their 2026-12-21 decisions rely on the merged model list ("the same list as the chip's panel", "head group above the providers", group headers in "Switch model"). Whether they keep the merged list or follow provider first, then model, is not decided.
- The Model field's search state in forms is not drawn in the mockups.
