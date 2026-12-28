# Usage and caps

Every model call has a cost, and a runaway turn can spend a lot. Papote counts the cost and the steps of each turn and, when the workspace sets a cap, pauses the turn on a card instead of going on. Part of [[Features]].

## What the person can do

- Each conversation shows its running cost, which includes a compaction's summary ([[Compaction]]). It is computed from each call's tokens and the model's price, rounded up so a cap is never undercounted. On an outside agent such as Claude Code it is an estimate at list price: the plan covers it. When a run of Claude Code ends, its own figure replaces Papote's estimate; a run Papote ends itself (a card, a stop, a cap) keeps the estimate. A model Papote has no price for is estimated at the dearest rates it knows until then.
- **Per-turn cap** (Settings › Workspace › Limits): a most number of **steps** (model calls) and a most **cost** in dollars, each with 0 meaning no cap, which is also the default. The status bar shows the cap in force (for example "Per-turn cap: 40 steps · $5.00", or unlimited).
- When a cap is reached the turn pauses on a card titled "Turn limit reached", with what was spent and where the cap comes from. **Continue once** allows another allowance of the same size, then pauses again; **Stop** ends the turn. The conversation shows "needs you" meanwhile ([[Cards and questions]]).

## What to expect

- Agents a turn calls count toward the turn's cap ([[Agent calls]]).
- An automation's run has no one to continue: the cap ends it with an error that names the cap ([[Automations]]).
- A conversation outside a workspace has no cap ([[Conversations outside a workspace]]).
- What a plugin used (network, programs, secrets, files) is counted apart, in [[Activity]].
