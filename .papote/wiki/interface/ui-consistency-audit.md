# UI consistency audit

**Audit of 2026-12-26.** What was compared and where Papote's screens stop looking like one product. The target is in [[UI guidelines › Plugin tab anatomy]] and [[UI guidelines › Patterns]]; this page lists what to change to reach it. Remove an item once it is fixed.

**What was checked.** By reading the code, no screen was run. The contract ([componentSpecs.ts](file:packages/plugin/src/componentSpecs.ts)) and the shell's library; the tab, layout, form, dialog and string files of the views of Runner, Git, QA, Wiki, Mockups, Security, Monitor, Terminal, Browser, Dashboard, Calendar, Map and Docker, and the panel views of the provider plugins (Anthropic, Claude, Codex, Gemini, Ollama); counts by search across `plugins/*/views` of `ui-page-header`, `ui-page-toolbar`, `ui-empty`, `ui-spinner`, `ui-error-state`, `ui-callout`, `ui-confirm`, `ui-form-dialog`, `ui-dialog`, `ui-status`, `ui-segmented`, `ui-tabs`; the shell's `brand/EmptyState.tsx`, loaders and `lib/feedback/Feedback.tsx`; and the existing design pages. **Not checked:** the shell's Settings, dock and cards screen by screen (only their empty and loading states), the Files, Browser and Dashboard views beyond their headers and dialogs, colours and spacing in the rendered result.

**What already holds.** No plugin ships a `.css` file and the views send design props only. Every plugin view draws with the contract's components. Delete confirmations are `ui-confirm` in Runner, QA, Wiki, Mockups, Map, Calendar, Dashboard, Docker and Terminal. Most tabs open with a `ui-page-header`. State chips use `ui-status` in about twenty files. The shell bans raw `<button>`, `<input>` and the like by lint ([[UI guidelines › Component library]]). The differences are in how the same parts are composed.

## Decisions of the person, 2026-12-26

- A failure shows as a toast plus a "not loaded" state in tabs **and dashboard panels**; `ui-error-state` is retired.
- Terminal, Browser and Files keep their own chrome, with no standard page header: a named exception in [[UI guidelines › Plugin tab anatomy#Tabs without a page header]].

## Ranked findings

### 1. A failed read or write is drawn four ways (breaks the most)

The rule ([[UX guidelines › Interaction#Failures in plugin views]]) is a danger toast plus a muted "… not loaded" with Retry. Git, Wiki, QA, Mockups, Map and Calendar follow it through their `failures.ts`. The others do not, and all of the following move to it:

- **Runner:** its tab and its Dashboard panels ([runs.ts](file:plugins/runner/views/panel/runs.ts), [quickstart.ts](file:plugins/runner/views/panel/quickstart.ts)) tell a failed read in a toast with Retry plus the "not loaded" state, and the panels tell a refused action in a toast. What remains is the tab's dismissible `ui-callout` for a failed Start, Stop, Restart, Allow or Delete (`callout` in [detail.ts](file:plugins/runner/views/detail.ts), used in [tab.ts](file:plugins/runner/views/tab.ts)).
- **Security:** errors drawn in the pane as a `ui-callout` with Details ([status.ts](file:plugins/security/views/status.ts) line 21; `actionError` and `readError` in [tab.ts](file:plugins/security/views/tab.ts)), and `ui-error-state` in its panel ([panel/findings.ts](file:plugins/security/views/panel/findings.ts)).
- **Docker:** a stored `error` with a "Details" fold drawn in the layout, its title a literal ("Docker did not answer", [tab.ts](file:plugins/docker/views/tab.ts) line 55).
- **Dashboard panels:** `ui-error-state` in the dashboard frame ([frame.ts](file:plugins/dashboard/views/frame.ts)); the Dashboard tab already uses the toast helper elsewhere, so it is mixed. Panels contributed by other plugins (Runner, Security, Terminal: [sessions.ts](file:plugins/terminal/views/panel/sessions.ts)) are in the list above or below.
- **Anthropic, Codex, Ollama and Email** views: `ui-error-state` ([anthropic draw.ts](file:plugins/anthropic/views/draw.ts), [codex draw.ts](file:plugins/codex/views/draw.ts), [ollama draw.ts](file:plugins/ollama/views/draw.ts), [email.ts](file:plugins/email/views/email.ts)).

Fix: one helper (`wordedTellers`, shared by six plugins already) for all, then remove `ui-error-state` from the contract ([[UI guidelines › Patterns#Whole-tab states]]).

### 2. Docker is not translated and words its own tone

[plugins/docker/views](file:plugins/docker/views) has no `strings.ts`: titles, labels and messages are literals in [tab.ts](file:plugins/docker/views/tab.ts) ("Project", "Show as", "Connections as Mermaid"), [prompts.ts](file:plugins/docker/views/prompts.ts) ("Bring up …?", "Bring up") and [rows.ts](file:plugins/docker/views/rows.ts). It breaks [[UI guidelines › Text and i18n]] and is the only checked plugin that does. In the shell, `Topbar.tsx` line 257 ("Loading…") and `OutputViewer.tsx` line 73 ("Loading the output…") are literals too.

### 3. Loading has four shapes and several wordings

- A bare `ui-spinner` in the page: Wiki ([wikiView.ts](file:plugins/wiki/views/wikiView.ts) lines 135, 161, 261), Security's findings ("Reading the repository" with no ellipsis, [tab.ts](file:plugins/security/views/tab.ts) line 259).
- `ui-empty` with a title and a spinner child: Runner and QA `layout.ts`.
- `ui-empty` with only text, no spinner: Terminal ([empty.ts](file:plugins/terminal/views/empty.ts) line 11).
- The shell's own `<output>` with a `Loader`: dock, bell, agents list.

Words: "Reading…" (Email, Security, Monitor panel), "Reading the repository…" (Git), "Loading" with no ellipsis (Browser), "Loading…" (Files), "Loading {title}…" (Dashboard panels). The guideline is "Reading the X…" ([[UI guidelines › Patterns#Whole-tab states]]).

### 4. Dialogs: two families for the same job

Forms are `ui-form-dialog` in Wiki, QA, Calendar, Map, Dashboard, Mockups, Browser and Files, with `submitLabel`, `busy`, `error`. **Security** ([parts.ts](file:plugins/security/views/parts.ts) lines 161-182: Mark safe, consent) and **Terminal** ([profiles.ts](file:plugins/terminal/views/profiles.ts) lines 78, 148: custom profiles) build a `ui-dialog` with their own buttons, so busy, error and disabled-until-valid are drawn by hand. Confirm labels diverge: "Delete" (Runner), "Delete scenario" (QA), "Bring up" (Docker), "Stop and delete" (Runner, running script). Fix: `ui-form-dialog` and `ui-confirm` everywhere; one title form "Delete {name}?", which Wiki and Mockups use (checked 2026-12-28).

### 5. Header and toolbar: where the actions sit

Runner, Git and Security put the subject's actions in a `ui-page-toolbar` inside the `ui-page-header`, with an overflow menu ([git parts.ts](file:plugins/git/views/parts.ts) line 32, [runner detail.ts](file:plugins/runner/views/detail.ts) line 88, [security parts.ts](file:plugins/security/views/parts.ts) line 50). Docker places `ui-segmented` controls in its own row ([tab.ts](file:plugins/docker/views/tab.ts) lines 381 and 402), Calendar puts a mode `ui-segmented` in the page ([tab.ts](file:plugins/calendar/views/tab.ts) line 93), and Wiki's listing header takes Refresh and New page as arguments of its own header ([listing.ts](file:plugins/wiki/views/listing.ts)). Terminal, Browser and Files have no page header, which is a decided exception, not a gap. Whether every other tab has the primary action in a toolbar with an overflow menu was not read file by file.

### 6. Sub-navigation uses three components for one job

Pages of one subject: `ui-tabs` under the header (Monitor [frame.ts](file:plugins/monitor/views/frame.ts) line 153; Runner detail [detail.ts](file:plugins/runner/views/detail.ts) line 150). View modes: `ui-segmented` in Git, Calendar, Mockups, Docker and Monitor. The old pages did not draw the line between them; it now is ([[UI guidelines › Plugin tab anatomy]]). Docker's Files, Containers and Connections switch was not read to the end: check that it is not a `ui-segmented`.

### 7. Status vocabulary: shared component, private tables

`ui-status` is used widely, but each provider keeps its own mapping of states to look (`keyLook`, `serviceLook`, `looks[sign.state]` in Anthropic and Gemini), and Monitor draws `ui-status-dot` plus a word beside it ([processes.ts](file:plugins/monitor/views/pages/processes.ts) lines 179-180) where `ui-status` does it in one. Calendar's cell dot is a `tone: primary` dot, a use the other plugins do not have. State names (`succeeded`, `failed`, `running`, `stopped`, `idle`, `warning`) are shared in the files read; their labels are not ("Not found" and "Failed" for the same state).

### 8. Headings and spacing inside tabs

Runner and Security use `ui-heading level: 3` for pane sections ([allowCard.ts](file:plugins/runner/views/allowCard.ts), [detail.ts](file:plugins/runner/views/detail.ts), [security status.ts](file:plugins/security/views/status.ts)); no plugin view uses `level: 1`. The mockups guide and older mockups draw tab titles as a `level: 1` heading in a row, while the real tabs use `ui-page-header`; the Mockups plugin cannot draw a page header, so mockups of tabs always differ a little from the tab. Spacing was not measured in the rendered result.

### 9. Shell and plugin empty states differ on purpose

The shell's `EmptyState` ([brand/EmptyState.tsx](file:shell/src/ui/brand/EmptyState.tsx)) carries a tangram figure ("figures are the core's"); plugins get `ui-empty` with an icon. This is fine; the words, one primary action and sentence case must match. Recorded so nobody removes the difference by mistake.

### 10. Documentation gaps (fixed by this work)

No page described a tab's parts, and the failure rule lived only in the interaction page. They now link to the pages above. The old `ui-design.md` was outside the wiki index; its content is in [[UI design]].

## Order of work

1. Findings 1 and 4 (failures, dialogs): the most visible, mostly swapping a component and a helper; then remove `ui-error-state` from the contract.
2. Finding 2 (Docker strings): a self-contained plugin task.
3. Finding 3 (loading): one `ui-empty` form and one string pattern.
4. Findings 5 to 7: per plugin, when its tab is next touched.
