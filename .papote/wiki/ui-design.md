# UI design

## No modal from a conversation card

When a button on a card in a conversation needs more input or a confirmation (for example, Git's finish card: End and push, End and merge, End and discard), never open a modal dialog. Show the form **inside the conversation, right under the card**, with its own Cancel and confirm buttons.

- The person keeps the conversation in view: what the agent said, the card, and the form together.
- Nothing changes until the form's confirm button is pressed. Cancel closes the form and leaves the card.
- One form is open at a time. Choosing another option on the card replaces it.

Reference: the finish card's form is drawn by `InlineEnd` (`shell/src/ui/dock/EndDialog.tsx`) under the card (`shell/src/ui/cards/PluginCardView.tsx`). Mockups: `git-worktrees/12 Finish card, push chosen inline` and `13 Finish card, discard chosen inline`.

A modal dialog is still fine for actions started outside a conversation (a menu in the header, Settings).
