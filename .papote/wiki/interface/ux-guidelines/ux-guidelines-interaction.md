*Draft, 2026-12-20: to be reviewed by the person.*

# UX guidelines › Interaction

How a screen of Papote behaves when the person uses it: what is pressed first, what each state says, how fast it answers, and how the keyboard reaches it. For the shell's components and plugin views alike. Part of [[UX guidelines]]. The components that draw these states in a plugin tab, and the frame around them, are in [[UI guidelines › Patterns]] and [[UI guidelines › Plugin tab anatomy]].

## Actions

- **One main action per place**, drawn `tone="primary"`; the others lower. The confirmation card has Confirm as primary and Decline… low ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).
- **A destructive action is undoable or guarded.** Undo when the thing can come back: deleting a conversation leaves at once with an Undo toast ([conversationDelete.ts](file:shell/src/state/conversationDelete.ts)). Otherwise a dialog whose confirm button is `tone="danger"` and names the act ([SignOutDialog.tsx](file:shell/src/ui/settings/accounts/SignOutDialog.tsx), [McpRemove.tsx](file:shell/src/ui/settings/mcp/McpRemove.tsx)); in a plugin tab that is `ui-confirm` ([[UI guidelines › Patterns#Confirmations and dialogs]]). For the gravest, type-to-confirm keeps Confirm off until the text matches (`typeToConfirm`, [ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).
- A right-click on a waiting card puts **Copy text first**, so a habitual Enter never answers it ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).

## States

Every place that loads, can be empty or can fail says so in words, and offers the next step. In a plugin tab each state has one drawing, in [[UI guidelines › Patterns#Whole-tab states]].

| State | Rule | Where it is done |
|---|---|---|
| Loading | A line or `Loader` with a label, `role="status"` or `aria-busy` on the region. In a plugin tab: a `ui-empty` titled "Reading the X…" with a `ui-spinner`. | "Opening the conversation…" in [App.tsx](file:shell/src/ui/App.tsx). |
| Empty | `EmptyState`: a title, one line, the one action that fills the place. In a plugin tab: `ui-empty` with an icon and one primary button. | [EmptyState.tsx](file:shell/src/ui/brand/EmptyState.tsx). |
| Not found | An address that names nothing (an unknown workspace, address, `/c/<id>`, tab or conversation) shows one neutral state in its place: an icon, a title, one line and one way back, `role="status"`. A read that failed is not this: it stays a danger notice with the reason. | [NotFound.tsx](file:shell/src/ui/brand/NotFound.tsx). |
| Error, in the shell | What failed and the server's words, `role="alert"`, with **Investigate**, which starts a conversation holding the error: one start per error at a time, whichever of its buttons was pressed ([investigate.ts](file:shell/src/state/investigate.ts)). A refusal about one form field is said under that field instead, without Investigate ([[UI guidelines › Patterns#Forms]]). | [InvestigateButton.tsx](file:shell/src/ui/InvestigateButton.tsx), used across cards, dock and settings. |
| Error, in a plugin view | Never drawn in the view's layout: a danger toast with what failed, the backend's words and **Retry**, and in its place a muted "… not loaded" with **Retry**. See [[UX guidelines › Interaction#Failures in plugin views]]. | The Git plugin's [failures.ts](file:plugins/git/views/failures.ts). |
| Disconnected | A strip under the top bar; never just quiet. Says what the person sees may be out of date. | [connectionText.ts](file:shell/src/ui/frame/connectionText.ts). |
| Long-running | Says what runs and for how long; can be stopped. | The compacting veil with its clock ([CompactingVeil.tsx](file:shell/src/ui/dock/CompactingVeil.tsx)); the Stop button ([StopButton.tsx](file:shell/src/ui/dock/StopButton.tsx)). |

## Feedback

- A press shows at once that it was taken: the button goes busy (`aria-busy`, disabled) until the answer comes. A focused button that turns disabled keeps the focus ([heldDisabled.ts](file:shell/src/ui/lib/heldDisabled.ts)).
- A result that changes nothing visible says so (a toast, a settled line).
- An answered card collapses to one line saying the outcome: confirmed, declined with its reason, or expired ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).

## Keyboard

- **Ctrl K** (Cmd K on a Mac) opens the palette from anywhere: arrows choose, Enter runs, Escape closes ([Palette.tsx](file:shell/src/ui/keys/Palette.tsx), [[Command palette and shortcuts]]).
- A command worth a key has one in the keymap, so the person can rebind it.
- **Escape closes** the topmost dialog, menu, popover or tooltip, and **focus returns** to what had it ([Dialog.tsx](file:shell/src/ui/lib/Dialog.tsx)).
- Lists and tab rows move with arrows, Home and End ([roving.ts](file:shell/src/ui/lib/roving.ts)).

## Cards and questions

- A decision the turn waits on is a card ([[Cards and questions]]), never a question in prose. The conversation shows **Needs you** while one waits.
- A question has 2–4 options with the recommended one first, and always room for another answer ([QuestionCard.tsx](file:shell/src/ui/cards/QuestionCard.tsx)).
- A card's emphasis matches its risk: quiet, notable or careful ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).

## Notifications

- Only for what the person waits on (a card that needs them, a finished turn, a result), never progress ([notify.rs](file:crates/papote-core/src/notify.rs), [[Notifications and the bell]]).
- Toasts stand in the corner the person picks in Settings › Notifications › Advanced, **Toast position**: top left, top right, bottom left (the default) or bottom right (`toastPosition` in [notificationPrefs.ts](file:shell/src/state/notificationPrefs.ts), added 2026-12-30; before, always top right). The newest is nearest that corner's edge. Left and right are the window's physical sides, in a right-to-left language too. On the right panes' side the stack keeps inside the shown pane's edge and clear of the pane bar, and at a top corner hangs under that pane's header; on the other side it keeps clear of the navigation on that edge (Settings' list, a tab's pane rail), and at a top corner hangs under the top bar, and under a pane rail laid as a row above the pane or the page, which take turns under 40rem ([[UI guidelines › Responsive design#Pane and page take turns under 40rem]]) ([toastAnchor.ts](file:shell/src/ui/frame/toastAnchor.ts), [toastPlace.ts](file:shell/src/ui/frame/toastPlace.ts)). The stack never covers a composer under it: a bottom corner's stands above it, a top corner's ends there; with none under it, a bottom corner's stands above the status bar. On a phone, whatever the corner, they stand at the bottom, full width, above the composer ([toastFloor.ts](file:shell/src/ui/frame/toastFloor.ts)).
- A toast stops its timer while the pointer or focus is on it, and one that just moved ignores a click for 400 ms, so a press never lands on the wrong one ([toastSettle.ts](file:shell/src/ui/frame/toastSettle.ts)). An error toast offers Investigate only when it carries its cause (`ToastMessage.cause`), which a plugin's `fail` always gives unless told `cause: null`, and a refusal notice never shows as a toast at all: it goes to the bell and Activity only ([[Notifications and the bell]]) ([Toasts.tsx](file:shell/src/ui/frame/Toasts.tsx)).
- Times come from one formatter over the SDK's `formats()` ([format.ts](file:shell/src/state/format.ts)): the short time of day, seconds only in Activity and the log widget's time column (`formatTimeSeconds`, in the locale's habit), and "33 min. ago" in the bell and the conversation list.

## Failures in plugin views

**Rule of the plugin authoring guide, built 2026-12-20.** The Git, Dashboard, Wiki, Mockups, Map and Calendar views follow it, each through its own `views/failures.ts`. The section is "Failures and starts go through toasts" in [plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md), and the helpers are in [[Plugin system › SDK#Failures and starts]]. The audit of 2026-12-26 found Security, Docker and several panels still drawing a failure in the layout (`ui-error-state`, a failure `ui-callout`); the Runner's tab and Dashboard panels now follow the rule: [[UI consistency audit#1. A failed read or write is drawn four ways (breaks the most)]].

- **A failure is a toast, never text in the layout**: no red line or banner for a call that failed, a load that timed out, or a save refused. It uses the danger tone and says what failed in the backend's words, with **Retry** when trying again can help. Each failure has its own id, so a refresh that keeps failing replaces the toast instead of stacking another. The same is true when two views of one plugin (a tab and its pane) report the same failure.
- **Its place shows a neutral empty state**, in the muted colour, naming what is missing ("Pull requests not loaded") with **Retry**.
- **A failure that lasts gets a bell entry** too (a background job, a load that keeps failing), once however often it repeats. An action refused at once by its call is told by the toast alone. A backend's `notice` shows a toast as well as its bell entry, so the view does not tell the same failure again ([notices.rs](file:plugins/docker/backend/src/notices.rs)).
- **The view's subject stays on screen**: a program not installed, signed out, a limit reached, or the danger colour of a delete confirmation are states, not failures.
- **An action that runs on says it started** in a neutral toast ("Fetch of origin started"); the toast of its end, with the same id, replaces it.

## Small widths

Nothing is hidden when narrow: it moves into a menu or wraps ([[UI guidelines › Responsive design]]).

## Targets not met yet

- No measured response-time budget for "feedback at once" exists; the rule is checked by eye.

## Checklist

- One primary action; the destructive one is undoable or behind a danger confirm.
- Loading, empty, error and disconnected each reached and each says something useful; errors offer Investigate.
- In a plugin view: no failure drawn in the layout; a danger toast with Retry, a "… not loaded" state in its place, and a started toast for a long action.
- Every press shows busy or a result.
- Palette, Escape and focus return work; every action is reachable by keyboard.
- Decisions are cards; notifications are only for waits and results.
- Nothing disappears at compact width.
