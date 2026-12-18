# Cards and questions

A card is a block in the conversation that asks the person something or tells them something. The turn waits on a card that needs an answer, and the answer goes back to the agent. Part of [[Features]].

## What the person sees

- **Question:** one to four questions, each with two to four options (the recommended one first, sometimes with a preview) and sometimes several choices. The person can always type another answer and notes (up to 4,000 characters each).
- **Confirmation:** a go-ahead before an action outside the workspace, hard to undo or granting reach. The person presses **Confirm** or **Decline**, with an optional reason (up to 1,000 characters). A decline is a normal answer the agent must respect. The approval level raises the same card for a tool it says to ask about ([[Approval levels]]).
- Other cards: notices ([[Notifications and the bell]]), secret references ([[Secrets]]), add plugin, link an MCP server ([[External MCP servers]]), agent call ([[Agent calls]]), lessons ([[Learning from conversations]]), turn limit reached ([[Usage and caps]]), turn failed, working-folder failed and permission refused ([[Plugin permissions]]). A plugin may add cards of its own.

## What to expect

- A card is pending until answered, then answered, declined or expired (the turn was stopped or abandoned). The conversation shows "needs you" while one waits ([[Conversations]]).
- An unattended run never gets a question or confirmation ([[Automations]]).
- A card the window cannot draw shows its plain text instead.
