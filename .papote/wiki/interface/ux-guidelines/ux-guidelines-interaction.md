*Draft, 2026-12-20: to be reviewed by the person.*

# UX guidelines › Interaction

How a screen of Papote behaves when the person uses it: what is pressed first, what each state says, how fast it answers, and how the keyboard reaches it. For the shell's components and plugin views alike. Part of [[UX guidelines]].

## Actions

- **One main action per place**, drawn `tone="primary"`; the others lower. The confirmation card has Confirm as primary and Decline… low ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).
- **A destructive action is undoable or guarded.** Undo when the thing can come back: deleting a conversation leaves at once with an Undo toast ([conversationDelete.ts](file:shell/src/state/conversationDelete.ts)). Otherwise a dialog whose confirm button is `tone="danger"` and names the act ([SignOutDialog.tsx](file:shell/src/ui/settings/accounts/SignOutDialog.tsx), [McpRemove.tsx](file:shell/src/ui/settings/mcp/McpRemove.tsx)). For the gravest, type-to-confirm keeps Confirm off until the text matches (`typeToConfirm`, [ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).
- A right-click on a waiting card puts **Copy text first**, so a habitual Enter never answers it ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).

## States

Every place that loads, can be empty or can fail says so in words, and offers the next step.

| State | Rule | Where it is done |
|---|---|---|
| Loading | A line or `Loader` with a label, `role="status"` or `aria-busy` on the region. | "Opening the conversation…" in [App.tsx](file:shell/src/ui/App.tsx). |
| Empty | `EmptyState`: a title, one line, the one action that fills the place. | [EmptyState.tsx](file:shell/src/ui/brand/EmptyState.tsx). |
| Error | What failed and the server's words, `role="alert"`, with **Investigate**, which starts a conversation holding the error. | [InvestigateButton.tsx](file:shell/src/ui/InvestigateButton.tsx), used across cards, dock and settings. |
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
- Lists and tab rows move with arrows, Home and End ([roving.ts](file:shell/src/ui/lib/roving.ts)); see [[UX guidelines › Accessibility]].

## Cards and questions

- A decision the turn waits on is a card ([[Cards and questions]]), never a question in prose. The conversation shows **Needs you** while one waits.
- A question has 2–4 options with the recommended one first, and always room for another answer ([QuestionCard.tsx](file:shell/src/ui/cards/QuestionCard.tsx)).
- A card's emphasis matches its risk: quiet, notable or careful ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)).

## Notifications

- Only for what the person waits on (a card that needs them, a finished turn, a result), never progress ([notify.rs](file:crates/papote-core/src/notify.rs), [[Notifications and the bell]]).
- A toast stops its timer while the pointer or focus is on it, and an error toast offers Investigate ([Toasts.tsx](file:shell/src/ui/frame/Toasts.tsx)).

## Small widths

Nothing is hidden when narrow: it moves into a menu or wraps ([[UI guidelines › Responsive design]]).

## Targets not met yet

- No measured response-time budget for "feedback at once" exists; the rule is checked by eye.

## Checklist

- One primary action; the destructive one is undoable or behind a danger confirm.
- Loading, empty, error and disconnected each reached and each says something useful; errors offer Investigate.
- Every press shows busy or a result.
- Palette, Escape and focus return work; every action is reachable by keyboard.
- Decisions are cards; notifications are only for waits and results.
- Nothing disappears at compact width.
