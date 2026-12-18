# Export and rating

**Export** saves a conversation as a JSON file a reviewer can read, for instance next to a pull request. **Rating** lets a reply, or a whole conversation, get a thumbs up or down with a comment. Part of [[Features]] and of [[Conversations]].

## What the person can do

- **Export conversation** is in the conversation's menu, a list row's right-click menu and the header's. The file is saved as a download, under the conversation's title (at most 60 characters; "conversation" when it has none), ending `.papote-conversation.json`.
- The file holds the title, tags, agent, provider, model, effort, cost, times and compactions with their summaries, the agents that worked in it, and its turns with messages, tool calls and cards.
- A rating is one per target: a reply of the agent, or the conversation. Thumbs up or down, with an optional comment of at most 2,000 characters. It may be set, changed or removed in any state, a running turn included.

## What to expect

- The export leaves out the provider's session details, hidden reasoning and the predicted next message.
- Text and data go through redaction (secret-looking keys, environment values, token-shaped strings), and very long tool results are cut ([[Secrets]]).
- The agent is told of each rating at its next step, and the teacher reads ratings first when it proposes lessons ([[Learning from conversations]]).
- The window has no control for rating yet.
