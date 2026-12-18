# Approval levels

An approval level answers, for each act an agent attempts (a tool call, a program, adding a permission to a plugin), whether to **allow** it, **ask** the person on a card, or **deny** it. The person picks a level per conversation and edits the levels per workspace. Part of [[Features]].

## How an act is decided

Papote checks these in order and stops at the first that applies:

```mermaid
flowchart TD
  A["An agent wants to act"] --> L{"A locked row?"}
  L -- yes --> ASK
  L -- no --> D{"On the Always deny list?"}
  D -- yes --> NO
  D -- no --> R{"A rule of the level matches the act and its size?"}
  R -- "yes: Allow" --> YES
  R -- "yes: Ask" --> ASK
  R -- "yes: Deny" --> NO
  R -- no --> E{"Everything else says"}
  E -- Allow --> YES
  E -- Ask --> ASK
  E -- Deny --> NO
  ASK["A card asks the person; the turn waits"] --> C{"The person confirms?"}
  C -- yes --> YES
  C -- no --> NO
  YES["The act runs"]
  NO["Refused; the agent is told why"]
```

## The levels

| Level | Behaviour as shipped |
|---|---|
| Ask every | Asks before every act |
| Ask for shells | Allows, but asks for large programs, medium or large tool calls, calling an agent, changing settings, adding a plugin or a tool, a grant and any network host |
| Only most important | The default; as above but a program is allowed, and opening a page asks |
| Never ask | Allows everything except the locked rows and network hosts |

## What the person can do

- A level is an ordered list of rules (what, how big, then Allow, Ask or Deny; the first match wins) ending with **Everything else**. The person edits a level, adds their own, and keeps an **Always deny** list whose items are refused with no card, above every level.
- Settings › Agents › Approval levels edits them. Each permission has a size (small, medium, large); Settings › Agents › Risk sizes changes the table for every workspace.
- The conversation's level shows on its chip. A conversation outside a workspace uses the template that new workspaces copy.

## What to expect

- Some rows are locked and always ask, whatever the level: a large grant to a plugin, deleting a workspace, and adding a large tool.
- When the level says Ask, the turn waits on a card; when it says Deny, the agent gets an error and is told which row refused.
- Each workspace has its own copy of the levels, taken from the template when it was made; changing the template later changes no workspace. A conversation whose level was removed falls back to Only most important.
- An agent cannot raise its own level: a called agent keeps the caller's ([[Agent calls]]).
