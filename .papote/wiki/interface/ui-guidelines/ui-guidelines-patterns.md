# UI guidelines › Patterns

**Rule: a situation has one drawing.** Loading, empty, not loaded, a list, a detail, a form and a confirmation look the same in every plugin tab and dashboard panel, because they are made of the same components in the same order. This page is the catalogue; the frame they sit in is [[UI guidelines › Plugin tab anatomy]]. Part of [[UI component guidelines]]. Where the code differs today: [[UI consistency audit]]. *Written 2026-12-26; decisions of the person the same day.*

## Whole-tab states

```mockup-ui
{"width":960,"root":{"tag":"ui-grid","props":{"columns":3,"gap":3},"children":[
{"tag":"ui-panel","props":{"label":"Loading"},"children":[{"tag":"ui-stack","props":{"gap":2,"pad":4,"align":"center"},"children":[
{"tag":"ui-badge","children":["Loading"]},
{"tag":"ui-empty","props":{"title":"Reading the scripts…"},"children":[{"tag":"ui-spinner","props":{"label":"Reading the scripts…"}}]}]}]},
{"tag":"ui-panel","props":{"label":"Empty"},"children":[{"tag":"ui-stack","props":{"gap":2,"pad":4,"align":"center"},"children":[
{"tag":"ui-badge","children":["Empty"]},
{"tag":"ui-empty","props":{"title":"No scripts yet","text":"Scripts you save are kept in .papote/runner/scripts.json.","icon":"play"},"children":[{"tag":"ui-button","props":{"tone":"primary","icon":"plus"},"children":["New script"]}]}]}]},
{"tag":"ui-panel","props":{"label":"Not loaded"},"children":[{"tag":"ui-stack","props":{"gap":2,"pad":4,"align":"center"},"children":[
{"tag":"ui-badge","props":{"tone":"danger"},"children":["Not loaded"]},
{"tag":"ui-empty","props":{"title":"Scripts not loaded","text":"The read failed. The reason is in the notification.","icon":"triangle-alert"},"children":[{"tag":"ui-button","props":{"icon":"refresh-cw"},"children":["Retry"]}]}]}]}
]}}
```

[Whole-tab states](mockup:design-language/Whole-tab%20states) (mockup `ui`; the badges name the state and are not part of the design). The tab, or a dashboard panel, holds one of these in place of its header and body until it has something to show; the header stays when the tab has a subject.

| State | Component | Rules |
|---|---|---|
| **Loading** | `ui-empty` with `title` "Reading the X…" and a `ui-spinner` (same `label`) as its child | Never a bare `ui-spinner` in the layout, never the title "Loading" alone. Shown only when there is nothing to show yet: a refresh keeps the old content and the tray tells of the work. Work over a second or two with no screen goes to the background tray. |
| **Empty** | `ui-empty` with `icon` (the plugin's subject), `title` (what is empty), `text` (where it comes from or what fills it) and **one** `tone: primary` button as the child | A list that is empty in a pane that has other content, or a state inside a card or a panel, uses `ui-empty` with `compact: true` (the icon beside the words, as tall as they are), with the same words. No empty `ui-table`. |
| **Not set up** (no folder, tool not installed, signed out) | `ui-empty` with `icon` and a `ui-link` to the setting that fixes it (`papote:settings/...`) | It is a state, not a failure: no toast, no danger tone. |
| **Not loaded** (a read failed) | The helper `notLoadedPage(what, retry, { hint?, more? })` of the plugin's `failures.ts`: a muted `ui-empty` "X not loaded" with **Retry** | The failure itself is a danger toast with the backend's words and Retry ([[UX guidelines › Interaction#Failures in plugin views]]). |
| **A write failed** | A danger toast through `tell` / `tellWrite`; a form stays open with its `error` | Never a dismissible `ui-callout` for a failure. |

**`ui-error-state` is retired** (decided by the person, 2026-12-26). It is not used in a new view, and the views that draw it move to the toast plus "not loaded" state above, **dashboard panels included**: a panel fails the way a tab does. The component is removed from the contract once no view uses it ([[UI consistency audit#1. A failed read or write is drawn four ways (breaks the most)]] lists them).

## Lists

| Need | Component | Rules |
|---|---|---|
| Rows the person selects, opens or reorders (scripts, scenarios, branches, pages) | `ui-list`; with a few columns of facts `ui-item-list` | Keyboard and multi-select come with it ([[UI guidelines › Component library#SelectList (shell-only)]]). Click selects, Enter or double-click opens, right-click and the Menu key open the row's `contextMenu` ([[UI guidelines › Context menus]]). |
| Navigation rows, each leading to a place (the conversation list, the Files tree) | `SelectList` with `activateOn: "click"`; `ui-tree` | The exception to the rule above (decided by the person, 2026-12-28): a plain click opens the row and makes it the selected one, as Enter does. Ctrl (Cmd on macOS)+click and Shift+click only select, to act on several rows from the context menu; Space toggles the selection; the arrow keys move focus without opening; right-click and the Menu key open the row's menu without opening the row. In the Files tree a plain click opens a file; on a folder it only selects, and Enter, a double-click or the chevron opens or closes it. A list whose rows are chosen to act on or to show in a detail pane keeps the rule above. |
| Nested rows (files, folders, changes by folder) | `ui-tree` | Same row anatomy as `ui-list`. |
| Records with several columns to compare (processes, containers, results) | `ui-table` with `columns`; `align: end` for numbers | Not virtual: long lists use `ui-list` or a paged read. |
| A choice in a form | `ui-select`, `ui-listbox`, `ui-combobox` | Not a list of the tab. |

**A row** is: the name as primary text (`truncate`), one `ui-status` for its state, one line of secondary text (`size: small, emphasis: low`), and at most **two** `ui-icon-button` actions; the rest are in its context menu. Above the list: a `ui-text-field` with `search` when there are more than about ten rows, and filters as `ui-chip`. Counts go in the header's badge or the list's heading, not in a footer. Sorting and grouping are the list's own props, not hand-built headings.

## Detail panes

The selection's own `ui-page-header` (title, `ui-page-meta` facts, a `ui-page-toolbar` labelled "Actions for {name}"), then sections of `ui-heading level: 3` with their content. Facts are a `ui-kv` (`layout` as the pane's width asks). Notices about the subject are `ui-callout`s at the top of the pane. A pane with nothing selected shows a `ui-empty` ("Select a script"), not a blank. At compact width the detail replaces the list and the header offers a way back ([[UI guidelines › Plugin tab anatomy]]).

## Forms

- **One object, short form (up to about four fields): `ui-form-dialog`.** `title` names the act ("New page", "Settings of Release checklist"), `submitLabel` the same act ("Create page", "Save"), `cancelLabel` "Cancel", `busy` while the write runs, `submitDisabled` until the form can be sent, `error` for a refusal, which keeps the form open with what was typed.
- **One object, long form, or one that needs the list in view: inline in the detail pane**, under its own `ui-page-header` whose title is the act ("New script"). The form is a column: the header, the fields in a `ui-scroll`, then a footer row that does not scroll, with the refusal and Cancel then the primary submit, same labels as above, so Save stays in sight in a short window (Runner's [form.ts](file:plugins/runner/views/form.ts), QA's [scenarioForm.ts](file:plugins/qa/views/scenarioForm.ts)). A required field says "Required." in its hint, and Save with it empty sends nothing and puts the message under that field. Only one form is open at a time; choosing another row closes it after asking when it holds changes.
- **Fields:** each has a `label` (`labelHidden` only for a search field), a `hint` for what it takes, an `error` for what is wrong with it, written as what to do ("Enter a name"). Use the typed fields (`ui-number-field`, `ui-date-field`, `ui-path-field`, `ui-select`, `ui-switch`) before `ui-text-field`; a few exclusive choices are `ui-segmented` or `ui-radio-group`. Never a raw text field for a date, a number or a path.
- **A refusal about one field is the person's input:** said under that field, which is marked invalid and takes the focus, with no **Investigate**; only a refusal that names no field is said at the bottom of the form, with **Investigate**. The shell's New workspace dialog does this with the field `workspace.create` names in its error's `data.field` ([NewWorkspaceDialog.tsx](file:shell/src/ui/workspace/NewWorkspaceDialog.tsx)).
- **A form opened from a card in a conversation** is not a modal: it opens under the card ([[UI design]]).
- **Plugin settings** that apply to the whole plugin are not a form in the tab: they are the plugin's settings in Settings ([[Plugin system › SDK]]). A tab keeps only what is per object or per session.

## Confirmations and dialogs

```mockup-ui
{"width":960,"root":{"tag":"ui-grid","props":{"columns":2,"gap":3},"children":[
{"tag":"ui-panel","props":{"label":"Confirm (ui-confirm)"},"children":[{"tag":"ui-stack","props":{"gap":3,"pad":4},"children":[
{"tag":"ui-heading","props":{"level":2},"children":["Delete Sign in?"]},
{"tag":"ui-text","props":{"emphasis":"low"},"children":["The scenario file .papote/qa/scenarios/sign-in.md is deleted. Its past results stay."]},
{"tag":"ui-row","props":{"gap":2,"justify":"end"},"children":[{"tag":"ui-button","children":["Cancel"]},{"tag":"ui-button","props":{"tone":"danger","icon":"trash-2"},"children":["Delete scenario"]}]}]}]},
{"tag":"ui-panel","props":{"label":"Form (ui-form-dialog)"},"children":[{"tag":"ui-stack","props":{"gap":3,"pad":4},"children":[
{"tag":"ui-heading","props":{"level":2},"children":["New page"]},
{"tag":"ui-text-field","props":{"label":"Name","value":"Release checklist","hint":"Shown in the Wiki tab and used in [[links]]."}},
{"tag":"ui-select","props":{"label":"Folder","value":"design","options":[{"value":"","label":"Top level"},{"value":"design","label":"design"},{"value":"interface","label":"interface"}]}},
{"tag":"ui-text-area","props":{"label":"Description","rows":3,"value":"What the page covers, in one or two sentences."}},
{"tag":"ui-text","props":{"tone":"danger","size":"small"},"children":["A page named Release checklist already exists."]},
{"tag":"ui-row","props":{"gap":2,"justify":"end"},"children":[{"tag":"ui-button","children":["Cancel"]},{"tag":"ui-button","props":{"tone":"primary"},"children":["Create page"]}]}]}]}
]}}
```

[Confirm and form dialogs](mockup:design-language/Confirm%20and%20form%20dialogs) (mockup `ui`; the real dialogs open over the tab, and the form's refusal is the dialog's `error`, drawn here as red text).

| Situation | Use | Rules |
|---|---|---|
| The act can be undone (remove from a list, close a tab) | No confirmation; an Undo toast | As in the shell ([[UX guidelines › Interaction#Actions]]). |
| The act cannot be undone (delete a file, a script, a log) | `ui-confirm` with `tone: danger` | `title` "Delete {name}?" (or "Delete 3 scenarios?"), `text` says what goes and what stays, `confirmLabel` names the act ("Delete scenario"; "Stop and delete" when a run is stopped first), `cancelLabel` "Cancel", `busy` while it runs. Never type "Are you sure?". |
| A question that needs input | `ui-form-dialog` | See Forms. |
| An act that needs a reason (Mark safe, Ignore) | `ui-form-dialog` with the reason field and `submitDisabled` until it is filled | Not a `ui-dialog` with a hand-made primary button. |
| Three ways out (Save, Don't save, Cancel) | `ui-dialog` with its own buttons | The only use of a bare `ui-dialog` for a decision. It is also for read-only content (references, an export). |
| Consent, trust or a permission | A card in the conversation or the shell's own consent surface | Never a plugin dialog: no consent surface is a slot ([[UI component guidelines]]). |

Dialogs are built once and opened with `open`; Escape closes and focus returns ([[UX guidelines › Interaction#Keyboard]]). The first focus is the first field, else the safe button (Cancel), never ✕ nor a danger button ([dialogFocus.ts](file:shell/src/ui/lib/dialogFocus.ts)). Buttons sit right-aligned, Cancel then the main action: the shell's dialogs use `DialogFooter` ([Dialog.tsx](file:shell/src/ui/lib/Dialog.tsx)), and a trailing `ui-row` of buttons in a `ui-dialog` is right-aligned the same way. `error` from a failed call carries `cause`, which offers **Investigate**; a validation message carries none.

## Checklist

- The tab's or panel's loading, empty, not set up and not loaded states are the `ui-empty` forms above.
- No `ui-error-state`, no red text and no dismissible failure callout in the layout.
- Lists are `ui-list`, `ui-tree` or `ui-table`; a row has one status and at most two icon actions.
- A form is a `ui-form-dialog` or inline in the detail pane, never a `ui-dialog` with hand-made buttons.
- Deletes use `ui-confirm` with `tone: danger` and a button that names the act.
- Wording follows [[UI guidelines › Plugin tab anatomy#Wording]].
