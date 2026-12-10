# Agent–user interaction

How an agent reaches the person and which channel fits what. For people building the conversation panel, plugin tools and agent instructions. The tools behind each channel: [[Agent protocol#The core's tools]]; the cards they raise: [[Core tools and cards]].

## Principles
The person decides. Show, don't describe. One piece of news, one channel, once; no progress pings. Be faithful: the last message says what was done, what was not and why, and what is left.

## Channels
| Situation | Channel |
|---|---|
| Answer, result, status | Reply; a plugin card for results |
| Point at a button, setting, line | Highlight (`show:` link from `papote.find_place`, [[Show links]]) |
| Refer to a page, message, conversation | Link |
| A decision the agent cannot make | Question: the turn stops, ⏸ Needs you |
| Add a plugin, start a run, anything with reach | Confirmation card |
| Asked-for news, long task finished | Notification, once |
| A specialist part of the task | Call an agent |
| A token or password to show | Secret card |
| Nothing left | Close the conversation |

- **Replies**: short, answer first; steps as one-line rows, results as cards.
- **Links**: a `show:` link opens a page and rings one element; it relies on stable `data-anchor` marks, never generated classes ([[URL format]]). Built 2026-12-10 (Papote 0.1.10): when the person asks where something is, the agent calls `papote.find_place` and answers with the link the tool gives, never one it wrote itself ([[Show links]]).
- **Questions**: one to four, each with a few options, recommended first; an answered card collapses to "You answered: …". The core checks the answer before it reaches the agent (`papote.ask`): a multi-select answer that names the same label twice is refused, and the typed "Other" and the notes are each capped at 4,000 characters.
- **Notifications**: a toast, a desktop notice when Papote is not in front, a bell entry; rate-limited; an actionable one carries a button.
- **Cards that ask** (add a plugin, question, confirmation, budget reached, turn failed, permission refused) are replaced by their outcome once answered.

## Calling another agent
The called agent works inside this conversation as a sub-task (`nested`), takes it over (`handoff`), or gets a new conversation holding the task unsent for the person to read and send (`new`). Its task must hold everything: a nested agent sees nothing else. A called agent must not close the conversation, and its cost counts there; calls nest at most 3 deep ([[Agent protocol#Calling another agent]]).

## Housekeeping and secrets
- **Tags** label a conversation; **rename** on request; **close** only when nothing is left for the person.
- **Secrets** are never read or repeated by the agent: a private card names the secret, and the person presses Show or Copy ([[Secrets]]).

## Approval
Confirm before anything hard to undo (delete, overwrite, migrate), outside the workspace (publish, send, spend) or granting reach (plugin, token, permission). Customisations are not confirmed beforehand: they apply directly, and the person asks to revert ([[Customisation]]).

The core also shows a confirmation card before any plugin tool marked as needing one, so a prompt-injected agent cannot skip it ([[Core tools and cards#The confirmation gate]]). The Assistant can delete another workspace, and with it, if the person asked, move its folder to the Recycle Bin, with `papote.delete_workspace`: only when the person asked, and always behind a careful confirmation card (decided 2026-12-04, **being built**; [[Core tools and cards#`papote.delete_workspace`]]).

**How a confirmation looks** (decided 2026-12-04, option D "Tone ladder", **being built**): one plain card for every ask, with no lock, badge or gate colour. Its tone comes from why it asks: *careful* for something hard to undo (amber edge, a plain-sentence risk note, details shown), *notable* for outside the workspace, granting reach or a new host (stronger border, a note with an icon), *quiet* for the routine rest (no note). Emphasis is earned: a routine ask stays quiet so a warning still means something. The explanation of why Papote asks, and that only the person can answer, is folded at the foot. The rules per `why` are in the `confirmation` card in [[Core tools and cards]]. What the card says is what runs, so its text cannot be made to read otherwise: the core sends bidirectional controls and zero-width or format characters already escaped as `\u{…}`, and fences an agent's text with backticks it cannot close (`crates/papote-core/src/card_text.rs`); the shell draws the title with `unicode-bidi: isolate` and `overflow-wrap: anywhere` (a long path wraps rather than widening the dock), and the details with `unicode-bidi: isolate`, each code span isolated from its neighbours (`CONFIRM_TITLE`, `CONFIRM_DETAILS` in `shell/src/ui/cards/look.ts`).
