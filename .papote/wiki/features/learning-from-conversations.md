# Learning from conversations

The person picks one or more past conversations of a workspace and asks Papote to learn from them. Papote's own **teacher** agent reads what happened, finds where an agent went wrong or the person had to correct it, and proposes small edits to what agents are told. Part of [[Features]].

## At a glance

From the choice of conversations to the edit an agent reads afterwards.

```mermaid
flowchart TD
    A["The person picks past conversations"] --> B["The teacher reads them"]
    B --> C["It proposes lessons on a lessons card"]
    C --> D{"The person reviews each lesson"}
    D -->|Apply| E["The text is edited"]
    D -->|Skip| F["Nothing changes"]
    E --> G["Agents are told the new text from then on"]
```

## What the person can do

- Two entry points open the same dialog: **Learn from this conversation** in a conversation's menu, and **Learn from them** on a selection in the conversation list. The dialog shows the selected conversations, the model, an estimate of tokens and cost, and a start button.
- The run is a new conversation tagged "learning", with the teacher as its agent. It ends with a **lessons card**: each lesson says what went wrong, which file it would change, and the edit. The person applies or skips each one.

## What to expect

- Nothing changes until the person applies a lesson.
- The teacher edits only text, never code. A conversation with nothing to learn changes nothing.
- It reads only the conversations the person selected. If the person rated replies, it reads those ratings first ([[Export and rating]]).
- A lesson can change the workspace's instructions or an agent's file, never an agent file's header, and never a file of an installed plugin. A file is never allowed to grow past the workspace's size limit.
- At most 8 lessons come from one call.

Related: [[Agents]], [[Conversations]].
