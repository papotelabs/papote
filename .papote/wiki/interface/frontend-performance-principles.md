# Frontend performance principles

Rules for a frontend that stays quick while an agent streams and plugins fill slots; for builders of the app shell, the component library and plugin views. The shell is SolidJS ([[Remote rendering#The app shell is SolidJS]]); transport: [[Backend design#Transport]].

A running turn updates the panel, the list, the bell and the status bar at once; plugins are other people's code; streaming must never slow typing, scrolling or Ctrl K.

## Principles
1. **Render progressively**: text as it arrives, cards on result, view frames before data.
2. **Never wait for a process**: a "running" state at once, no modal wait; leaving does not stop it.
3. **Skeletons; the shell never waits for a plugin.**
4. **One component library** with design tokens, for the shell, plugins and customisations.
5. **Fine-grained store**: data once per entity, plugin data namespaced by id.
6. **Batch live updates** once per frame: last value wins, text chunks joined.
7. **Debounce input work, never the echo**; cancel stale work; searches never call a provider.
8. **Lazy-load views per slot.**
9. **Keep views alive** across tab switches, paused; the address stays the truth.
10. **Prefetch likely views** when idle, reads only.
11. **Isolate a slow or crashing plugin**: its views run in a stoppable Web Worker ([[Plugin runtime]]), and a failed one shows "this plugin failed" with **Reload**.
12. **Virtualize long lists**, page the data.
13. **Keep the main thread free**: heavy work in workers or the plugin backend. Markdown over 8 KiB, or with many `[`, `*`, `_`, is parsed in a pool of two Web Workers, with a time budget and a plain-text fallback ([[Remote rendering#`ui-markdown`, a Markdown document]]).
14. **Render optimistically** only what is reversible ([[Agent–user interaction#Approval]]).
15. **Budgets**: the shell's first paint comes before plugin code; no input-blocking long task.

## What it needs from the rest
| Part | Must give |
|---|---|
| Transport ([[Backend design#Subscribe per view]]) | Per-view subscription, a snapshot then `set`/`append` patches, `seq` gaps, cancellation |
| [[Plugin runtime]] | One-by-one view loading, a shared library, a boundary at the slot |
| Contract versioning ([[Updates and distribution]]) | The library is part of the contract |

Server side: [[Backend design]]. Looks and animation: [[Design principles]].
