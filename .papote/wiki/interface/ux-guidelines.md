*Draft, 2026-12-20: to be reviewed by the person.*

# UX guidelines

What the experience of Papote must be, for anyone who designs, builds or reviews a screen: the shell, a plugin view or a card. It is the yardstick the `ux-designer` agent ([ux-designer.md](file:.papote/agents/ux-designer.md)) reviews screens against; how a component is built is in [[UI component guidelines]], how it looks in [[Design principles]].

- [[UX guidelines › Principles]]: who Papote is for; the person stays in control, provenance and state are readable, nothing is lost, calm by default.
- [[UX guidelines › Interaction]]: main and destructive actions, loading, empty, error, disconnected and long-running states, feedback, keyboard paths, cards, notifications, small widths.
- [[UX guidelines › Wording]]: plain words in the person's terms, buttons that name the act, useful errors, the third person in cards and questions, one term per thing.
- [[UX guidelines › Accessibility]]: the WCAG 2.2 AA target, keyboard, focus, names, contrast, motion, announcements, colour.

Each page gives rules, says for each where Papote already does it (a file link) or that it is a target not met yet, and ends with a checklist.

## How a review uses them

1. Look at the running screen, in each state it can reach and at a narrow width.
2. Tick each page's checklist; a box left empty is a finding, with the page it departs from.
3. Where a page and the screen disagree, say which looks wrong: the wiki can be the one to fix.

## Quick checklist

- The person can tell who asks, what happens and what state things are in.
- One obvious main action; the destructive one undoable or guarded.
- Loading, empty, error and disconnected each say something useful.
- Words are plain, consistent with the [[Glossary]], and buttons name their act.
- Keyboard reaches everything, focus is visible and comes back, controls are named.
- Nothing is shown by colour alone, and nothing is hidden when narrow.
