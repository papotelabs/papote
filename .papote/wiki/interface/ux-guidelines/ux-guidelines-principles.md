*Draft, 2026-12-20: to be reviewed by the person.*

# UX guidelines › Principles

Papote is for one person who works alongside AI agents and plugins on their own machine: a developer or a knowledgeable user who hands work over but stays responsible for it. These principles say what every screen must achieve for that person; [[UX guidelines › Interaction]], [[UX guidelines › Wording]] and [[UX guidelines › Accessibility]] turn them into rules. Part of [[UX guidelines]].

## The principles

| Principle | What it means | Where Papote does it |
|---|---|---|
| **The person stays in control** | An agent acts only within what the person allowed. Every consent or trust surface (a card, a confirmation, a grant) is visible, says who asks and what happens, and never looks like something else. | The confirmation card names who asked, the action and why it asks ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)). Consent cards are drawn outside any view a plugin can replace ([ConsentLayer.tsx](file:shell/src/ui/consent/ConsentLayer.tsx)). No consent surface is a slot ([[UI component guidelines]]). |
| **Provenance is visible** | The person can tell what Papote drew, what a plugin drew and what they or an agent wrote. | The three provenance tokens in [[Design principles]]; a plugin's name is written beside what it lends ([ui/look.ts](file:shell/src/ui/look.ts) `FROM`). |
| **State is always readable** | Running, waiting on the person, failed, done: each conversation, run and connection shows which, in words. | Conversation states with a mark and a word ([format.ts](file:shell/src/state/format.ts) `STATE_LABEL`); the connection banner ([ConnectionBanner.tsx](file:shell/src/ui/frame/ConnectionBanner.tsx)). |
| **Nothing is lost** | A draft, an answer or a deleted item survives a slip: undo, keep, or ask first. | A deleted conversation comes back with Undo, its draft kept meanwhile ([conversationDelete.ts](file:shell/src/state/conversationDelete.ts)). |
| **Calm by default** | Quiet until something needs the person. Emphasis is earned by risk or by a wait on the person, not spent on routine. | The confirmation card's tone ladder: quiet, notable, careful ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)); notifications only for what the person waits on ([[Notifications and the bell]]). |

## Why these

An agent can write files, run programs and reach the network as the person. A screen that hides who asks, blurs what will happen or loses an answer costs the person trust they cannot easily get back, so control and clarity come before density or speed of use. Calm matters because the person runs several conversations at once: if every row shouts, the one that needs them does not stand out.

## When principles conflict

- Control wins over calm: a card the person must answer is never folded away to keep a screen quiet.
- Readable state wins over compactness: a narrow pane may shorten a word to its mark only if the word stays as the accessible name and tooltip.
- A plugin's view follows the same principles; the shell enforces the consent ones itself.

Targets that are not met yet are listed on each rules page.

## Checklist

- Can the person tell, on this screen, who is asking and what will happen if they agree?
- Is every consent surface in the shell's own layer, never in a plugin slot?
- Does each running, waiting or failed thing say so in words?
- Is anything the person typed or chose kept if they slip, close or reload?
- Is emphasis (colour, motion, sound) used only for risk or a wait on the person?
