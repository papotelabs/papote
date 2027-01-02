# UI guidelines › Plugin tab anatomy

**Rule: every plugin tab is built from the same five parts, in the same order, with the same components.** A person who knows the Runner tab then finds their way in Git, QA, Wiki, Security, Monitor and the rest. Part of [[UI component guidelines]]; the states, lists, forms and confirmations that fill the parts are in [[UI guidelines › Patterns]]. The gaps between this rule and the code today are in [[UI consistency audit]]. *Written 2026-12-26 from the code of the shell and of the Runner, Git, QA, Wiki, Mockups, Security, Monitor, Terminal, Browser, Dashboard, Calendar, Map and Docker plugins.*

Plugins send design props, never CSS ([[UI guidelines › Styling]]); every component below is in the contract ([[UI guidelines › Component library]]).

## The five parts

```mockup-ui
{"width":960,"root":{"tag":"ui-stack","props":{"gap":0},"children":[
{"tag":"ui-stack","props":{"gap":2,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between","wrap":true},"children":[
{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-badge","props":{"tone":"primary"},"children":["1"]},{"tag":"ui-heading","props":{"level":1},"children":["dev-agent-test"]},{"tag":"ui-badge","props":{"tone":"success"},"children":["Running"]}]},
{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-badge","props":{"tone":"primary"},"children":["2"]},{"tag":"ui-button","props":{"icon":"square"},"children":["Stop"]},{"tag":"ui-button","props":{"icon":"refresh-cw","emphasis":"low"},"children":["Restart"]},{"tag":"ui-icon-button","props":{"icon":"ellipsis","label":"More actions"}},{"tag":"ui-button","props":{"tone":"primary","icon":"plus"},"children":["New script"]}]}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["pnpm dev:app · C:\\projects\\papote\\shell · started 14:02, 4 min ago"]}]},
{"tag":"ui-divider"},
{"tag":"ui-splitter","props":{"label":"Scripts and detail","value":30,"direction":"row"},"children":[
{"tag":"ui-stack","props":{"gap":2,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-badge","props":{"tone":"primary"},"children":["3"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["List pane"]}]},
{"tag":"ui-text-field","props":{"label":"Filter scripts","labelHidden":true,"placeholder":"Filter scripts","search":true}},
{"tag":"ui-table","props":{"label":"Scripts","columns":["Script","State"]},"children":[
{"tag":"ui-table-row","children":["dev-agent-test",{"tag":"ui-badge","props":{"tone":"success"},"children":["Running"]}]},
{"tag":"ui-table-row","children":["worktree-preview",{"tag":"ui-badge","children":["Stopped"]}]},
{"tag":"ui-table-row","children":["build-docs",{"tag":"ui-badge","props":{"tone":"danger"},"children":["Failed"]}]}]}]},
{"tag":"ui-stack","props":{"gap":3,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-badge","props":{"tone":"primary"},"children":["4"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Detail pane"]}]},
{"tag":"ui-heading","props":{"level":3},"children":["Output"]},
{"tag":"ui-panel","props":{"label":"Output"},"children":[{"tag":"ui-stack","props":{"gap":1,"pad":3},"children":[
{"tag":"ui-text","children":["VITE v6 ready in 412 ms"]},
{"tag":"ui-text","children":["Local: http://localhost:1433/"]}]}]},
{"tag":"ui-panel","props":{"tone":"warning"},"children":[{"tag":"ui-stack","props":{"gap":1,"pad":3},"children":[
{"tag":"ui-text","props":{"emphasis":"high"},"children":["Port 1433 was busy"]},
{"tag":"ui-text","props":{"size":"small"},"children":["The script moved to the next free port. Stop the other run to get 1433 back."]}]}]}]}]},
{"tag":"ui-divider"},
{"tag":"ui-row","props":{"gap":2,"padInline":3,"padBlock":1},"children":[{"tag":"ui-badge","props":{"tone":"primary"},"children":["5"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["3 scripts · 1 running · read from .papote/runner/scripts.json at 14:06"]}]}
]}}
```

[Canonical tab anatomy](mockup:design-language/Canonical%20tab%20anatomy) (mockup `ui`; the numbers are markers, not part of the design). The mockup tool has no `ui-page-header`, `ui-page-toolbar` or `ui-status`: the header is drawn as a row of heading, badge and buttons, which is what the real components give.

| # | Part | Component | Rules |
|---|---|---|---|
| 1 | **Header** | `ui-page-header` with `title`, `icon`, `badge`, `meta`, and `ui-page-meta` for facts | One per page, first in the tab. The title names the subject (the script, the repository, "Security"), not the plugin. The badge is the subject's state (`ui-status` vocabulary below). Facts are one quiet line. The header pads itself; never wrap it in a padded stack. Used today by Runner, Git, QA, Wiki, Mockups, Security, Monitor, Calendar, Map, Docker. |
| 2 | **Toolbar** | `ui-page-toolbar` inside the header, with `items`, `overflowLabel` and a `press` handler | The actions of the header's subject, at the end of the row. **One primary action** (`tone: primary`, icon + label), the others default or `emphasis: low`; a refresh is a low action before the primary. Everything that does not fit goes to the overflow menu, never hidden ([[UI guidelines › Responsive design]]). The toolbar's `label` names its subject ("Actions for dev-agent-test"). View options that change how the content is drawn (unified or split, range, graph or table) are a `ui-segmented` in the toolbar. |
| 3 | **Sub-navigation** (optional) | `ui-tabs` just under the header, `padInline: 3, padBlock: 1` | Only for several pages of one subject (Monitor's Overview, Memory, Disk, Processes; Runner's views of a script). Not for filters: a filter is a `ui-chip` or a `ui-segmented`. A tab is never closable here; the strip of closable, reorderable tabs is for documents (Terminal sessions, Files, Browser). |
| 4 | **Main area** | `ui-stack gap: 3, pad: 3` for one column; `ui-splitter` for list and detail | Master-detail: the list on the left (share 30, never less than about 240 px), the selection on the right. At the compact size the splitter's `direction` turns to `column` or the tab shows one pane at a time; its `narrow` prop makes the regions take turns under 40rem ([[UI guidelines › Responsive design]]; the Runner's and QA's `layout.ts` are the model). Each pane pads its own column. |
| 5 | **Detail pane** | A second `ui-page-header` (title, facts, a toolbar scoped to the selection), then sections | Sections start with `ui-heading level: 3`; facts are `ui-kv`, not hand-aligned rows; long output is `ui-log` or `ui-code-block`; findings and diffs use their own component. The detail never repeats what the list row already says. |
| 6 | **Status** | `ui-callout` for the subject's state, `ui-status` for a state in a row, the shell's status bar and background tray for the rest | A notice sits at the top of the pane it concerns, with a tone (`warning` for a state to act on, `danger` only for a result the person must see) and the next step as its action. Work that runs on without a screen is declared in the tray ([[UI component guidelines#Status bar]]), not given a spinner or a footer. A one-line summary under the main area ("3 scripts · 1 running") is optional and is a small, low `ui-text`. A failed read or write is **not** drawn here: see [[UX guidelines › Interaction#Failures in plugin views]]. |

## Tabs without a page header

**Named exception, decided by the person on 2026-12-26: Terminal, Browser and Files keep their own chrome and have no standard page header.** Terminal's strip of sessions is its header, Browser's is the window's address bar and tabs, and Files has an explorer and one header per open file. No other tab is excused. These three still follow the rest of the language: the same empty, loading and not-loaded states, the same dialogs, the same status vocabulary, and a `ui-empty` with the one action when nothing is open.

## Tabs led by their tabs

The title form above is the default. A tab whose subject is its own sub-pages, as Dashboard's dashboards are, may let them lead the header instead: `ui-page-header` with `lead: "tabs"` and the `ui-tabs` strip in its `ui-page-toolbar`, so the strip, its "+", the facts, the primary action and the ⋯ share one row ([[UI guidelines › Component library]]). The title is still given; it names the header for assistive software. Used today by Dashboard only ([bar.ts](file:plugins/dashboard/views/bar.ts)). A tab with one subject and a few views of it keeps the title and puts its `ui-tabs` under the header (part 3).

## Spacing and type

- Page body: `ui-stack gap: 3, pad: 3`. Inside a section `gap: 2`; inside a row of a list or a group of chips `gap: 1` or `2`. Never `pad: 4` or more in a tab (it is for dialogs and cards).
- A body that scrolls is a `ui-scroll` straight under the view's root, or under a `ui-stack` of the root (a header, the scroll box, a footer row): the tab then fills its pane, the box takes the room left and the footer stays in sight. The same column works in a `ui-splitter` region. A `ui-scroll` deeper is capped at 24rem ([viewLook.ts](file:shell/src/ui/plugins/viewLook.ts) `TAB_PAGE`, [display.ts](file:packages/plugin/src/display.ts) `ScrollProps`).
- Headings: the header carries the title; inside panes only `ui-heading level: 3`. No `level: 1` or `2` in a plugin tab.
- Secondary text is `ui-text size: small, emphasis: low`; an error text is a notice or a field's `error`, never red `ui-text` in the layout.
- Icons are Lucide names, in a button with a label for a main action, alone in a `ui-icon-button` with its `label` for a repeated action (at most two per list item). Any name of the whole Lucide library works, its older names too: the shell draws the common ones at once and loads the rest from the app on first need, never from the network ([library.ts](file:shell/src/ui/lib/lucide/library.ts)). To let the person choose one, `ui-icon-picker` with no `icons` offers the whole library (`ICON_CATALOGUE`, `COMMON_ICONS` first, in [forms.ts](file:packages/plugin/src/forms.ts)); a list over 48 icons gets a search field over names, labels and Lucide's tags ([IconPicker.tsx](file:shell/src/ui/lib/IconPicker.tsx)).

## Status vocabulary

| Need | Use | Not |
|---|---|---|
| The state of a thing that runs, finishes or can fail (running, succeeded, failed, stopped, idle, warning) | `ui-status` with `state`, its label a short word | A `ui-badge` with a hand-picked tone, or `ui-status-dot` with a word beside it |
| A label, a count or a kind (Spec gap, 4 open) | `ui-badge` (`tone` only when it means something: `warning`, `danger`) | `ui-chip` |
| A filter or a picker value | `ui-chip` (`selected` when on) | `ui-badge` |
| A dot in a dense table or a calendar cell | `ui-status-dot` with `label` | |

One state, one word everywhere: a provider plugin and the Runner call a run that ended in error "Failed", not "Error" or "Errored". The map from a plugin's states to `ui-status` states lives in one table in the view's `model.ts`, not inline.

## Wording

Sentence case. A button names the act ("New script", "Create page", "Delete scenario"), never "OK" or "Yes". "Cancel" closes. "Retry" runs a failed thing again (busy: "Retrying…"), never "Try again". A reading state is "Reading the scripts…" with the ellipsis and the thing read; "Loading" is for what comes from the network, and also takes an ellipsis. An empty state says what is empty and what fills it. Strings come from the view's `strings.ts` catalogue ([[UI guidelines › Text and i18n]]); more in [[UX guidelines › Wording]].

## Checklist

- The tab starts with one `ui-page-header`, or is Terminal, Browser or Files.
- One primary action, in the header's toolbar, overflowing into a menu.
- Master-detail uses `ui-splitter` and shows one pane at compact width.
- Sub-navigation is `ui-tabs`; view options are `ui-segmented`.
- States, forms and dialogs follow [[UI guidelines › Patterns]].
- States use `ui-status`; no hand-picked colours; no CSS.
- Every string is in `strings.ts`.
