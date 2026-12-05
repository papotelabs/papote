# Design principles

Papote is not an app generator: it stitches plugins into a usable workspace that is customised in small steps, with the AI chat always on screen, whatever the provider. Vocabulary: [[Overview]]. Mockups: [papote/generic](../../.papote/design/papote/generic/mockup.json).

- **Provenance is visible:** Papote plum (`#2a2238`), plugin teal, customisation pink ✦.
- **Change is a step:** a customisation is one small change, asked for in a conversation ([[Customisation]]).
- **Conversations are central:** a panel on every page, showing the list or one conversation, that collapses to a bar showing what needs you.
- **Cost and provider shown everywhere;** a local model is *free*.
- **Status readable without colour** ([[Conversations and agents#Conversation states]]).
- **Layout follows the page,** not the window; tablet and phone widths are goals.
- **Motion 100–250 ms;** a fade under reduced motion.
- **Design tokens** for spacing, radius, type and palette.
- **One way to style: Tailwind CSS v4.** The tokens are CSS variables mapped to utilities, so themes switch at run time and the shell and plugin views share one set of tokens and breakpoints ([[UI component guidelines#5. Styling: Tailwind CSS v4]]).
- **Popovers are solid and above everything.**

Speed rules: [[Frontend performance principles]]. Rules for building components (i18n, slots, responsive width): [[UI component guidelines]].

## Limits are settings

Every limit (a size, a cap, a timeout, a count) is a setting the person can change, with a default; none is hard-coded. A number in these pages is the default. This covers Files' editor and read sizes, the core's tool-result cap and 400-line read ([[Token savings]]), view and runner limits and timeouts ([[Remote rendering#Watchdog]], [[Plugin sandbox]]), the per-turn cap ([[Providers#Per-turn cap]]) and the like.

## Drawing a new screen

```mermaid
flowchart LR
  A["Start from an existing app shell"] --> B[Tag panels with provenance]
  B --> C["Each change: step in workspace list + conversation link"]
  C --> D["Check in a browser, desktop and phone width"]
```
