*Draft, 2026-12-20: to be reviewed by the person.*

# UX guidelines › Accessibility

What makes Papote usable with a keyboard alone, a screen reader, low vision or a sensitivity to motion. For every shell component and plugin view; the component library carries most of it, so a view built only from `shell/src/ui/lib/` starts in good shape ([[UI guidelines › Component library]]). Part of [[UX guidelines]].

## Target

**Target: WCAG 2.2 level AA** for the shell and the plugins shipped with Papote (decided on 2026-12-20). Nothing in the code checks conformance as a whole yet.

## Rules

| Rule | Where Papote does it |
|---|---|
| **Everything works from the keyboard**, in a sensible Tab order; lists and tab rows move with arrows, Home and End, mirrored right-to-left. | [roving.ts](file:shell/src/ui/lib/roving.ts), used by Listbox and Rail. |
| **Focus is always visible**: a 2 px accent outline, never removed without a replacement. | `:focus-visible` in [base.css](file:shell/src/styles/base.css). |
| **Focus is never lost**: it returns to its opener when a dialog closes, and stays on a button that turns disabled. | [Dialog.tsx](file:shell/src/ui/lib/Dialog.tsx), [heldDisabled.ts](file:shell/src/ui/lib/heldDisabled.ts). |
| **Every control has an accessible name**; an icon button has a label; a tooltip is also the target's description. | `IconButton` `label` and `Tooltip` in [Dialog.tsx](file:shell/src/ui/lib/Dialog.tsx). |
| **Contrast**: text 4.5:1, large text and controls' boundaries 3:1, in light and in dark. | Checked by tests for the log and terminal tokens ([logTokens.test.ts](file:shell/test/logTokens.test.ts), [terminalTokens.test.ts](file:shell/test/terminalTokens.test.ts)) with [contrast.ts](file:shell/src/log/contrast.ts). |
| **Reduced motion is honoured**: under `prefers-reduced-motion` panels do not slide and animations stop. | [[Design principles]]; `motion-reduce:` variants. |
| **Status changes are announced**: an error is `role="alert"`, a change the person waits on `role="status"` or polite live region; a region filling in is `aria-busy`. | Connection banner ([connectionText.ts](file:shell/src/ui/frame/connectionText.ts)); each toast is its own live region ([Toasts.tsx](file:shell/src/ui/frame/Toasts.tsx)); the compacting veil ([CompactingVeil.tsx](file:shell/src/ui/dock/CompactingVeil.tsx)). |
| **Streaming is not read word by word**: a reply being written is `aria-busy` and is read once settled. | [MessageView.tsx](file:shell/src/ui/dock/MessageView.tsx). |
| **No meaning by colour alone**: a state, kind or provenance also has a word or a mark. | Conversation states pair a mark and a word ([format.ts](file:shell/src/state/format.ts)); a bell entry has its kind's sign beside its colour ([BellEntry.tsx](file:shell/src/ui/frame/BellEntry.tsx)); a lent view writes its plugin's name. |

## Provenance colours

The core, plugin and glue colours ([[Design principles]]) help the eye but never stand alone: whatever a plugin draws or lends carries the plugin's name in text, and a screen reader hears that name.

## Targets not met yet

- **Contrast of the main theme tokens** (text, muted, accent, state colours in light and dark) is not checked by any test; only the log and terminal tokens and provider dots are.
- **The end of a turn** is announced only through its toast when that kind of toast is on; the conversation view itself has no live region saying a turn finished or now needs the person.
- **No conformance audit** against the proposed target has been run.

## Checklist

- Every action reachable and usable by keyboard; Tab order follows the reading order.
- Focus outline visible on every focusable element; focus returns after a dialog or menu closes.
- `browser.audit` shows no violation; every button, field and icon has a name in the accessibility tree.
- Contrast checked in light and in dark.
- With reduced motion on, nothing slides or spins.
- Errors and status changes announced; streaming text not read piece by piece.
- No state, kind or provenance shown by colour alone.
