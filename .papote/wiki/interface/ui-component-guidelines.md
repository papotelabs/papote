# UI component guidelines

Rules for every component of the SolidJS shell (`shell/src/`) and every plugin view or card, for the agents and people who build them. Words you do not know are in the [[Glossary]]. *Checked against the code on 2026-12-18; the status bar on 2026-12-20; the design language section on 2026-12-26.*

## One design language

Papote's shell and its plugins are meant to look like one product. Three layers say how, from the widest to the most concrete:

1. **Look and feel** (tokens, provenance colours, motion): [[Design principles]]. What the experience must be (actions, states, wording): [[UX guidelines]].
2. **The frame of a plugin tab**: header, toolbar, sub-navigation, main area, detail pane and status, each with its component: [[UI guidelines › Plugin tab anatomy]].
3. **The patterns inside the frame**: loading, empty and not-loaded states, lists, detail panes, forms and confirmations: [[UI guidelines › Patterns]]. Where a form or confirmation opens from a conversation card: [[UI design]].

Where the code still differs, ranked, with the files: [[UI consistency audit]].

## Component rules

- [[UI guidelines › Text and i18n]]: internationalisation. No literal user-visible string; per-area catalogues, plurals, `Intl`, logical CSS, right-to-left.
- [[UI guidelines › Responsive design]]: adapt to the container's width (container queries, compact / regular / wide), never hide functionality.
- [[UI guidelines › Slots]]: offer a slot where a plugin could add content; an empty slot draws nothing.
- [[UI guidelines › Component library]]: draw only with `shell/src/ui/lib/`; a missing control joins the contract.
- [[UI guidelines › Styling]]: Tailwind utilities only, class tables in `look.ts`.
- [[UI guidelines › Context menus]]: no native menu; declare a shell menu with `contextMenu`.
- [[UX guidelines]]: what the experience must be (principles, interaction, wording); the yardstick for reviews.
- [[Design principles]]: provenance colours, tokens, motion.
- [[Frontend performance principles]]: batching, workers, Markdown pool, `content-visibility`.
- [[Desktop app (Tauri)]]: the native window around the shell, how it starts the server, flavours, the dev loop.

## Status bar

The status bar ([StatusBar.tsx](file:shell/src/ui/frame/StatusBar.tsx)) holds Papote's own items, the `shell.status` items plugins lend on each side of them, and a failed plugin's error with Reload; at its end come Do not disturb while it holds, then the **background tray** ([BackgroundTray.tsx](file:shell/src/ui/frame/BackgroundTray.tsx)). Power plugins' `statusBar.left` and `statusBar.right` views are at its two ends.

The tray is the one place that tells of work no screen shows. It has no slot: a plugin adds to it by declaring an activity, and the tray only shows ([[Background activities]]). So:
- Work of more than a second or two that the screen does not show is declared with `trackBackground` (the shell's [backgroundTrack.ts](file:shell/src/state/backgroundTrack.ts), a view's `@papote/plugin/view`), not drawn as a spinner of its own.
- The shell declares only what the server does not declare itself (a plugin compiled or started, a clone, a source check, a plugin download, the browser starting, a compaction, an automation's run), or the tray lists it twice.
- An agent's turn is never an activity: the conversation list shows it.

## Checklist before reporting a component done

**i18n**
- No literal user-visible string; values and plurals go through the area's catalogue.
- Dates, numbers and sorting use `Intl` and the locale.
- Logical CSS properties only; checked with a long string and `dir="rtl"`; directional icons use `MIRROR_RTL`.

**Responsive**
- Container queries for the component; window variants only in the app shell's layout.
- Looked at in `compact`, `regular` and `wide`, and as a narrow panel in a wide window; nothing hidden at small widths.

**The rest**
- Each place a plugin could extend is a slot, or a comment says why not; no consent or trust surface is a slot.
- An empty or failed slot leaves the component working, with no layout jump.
- Only `shell/src/ui/lib/` components: no raw `<button>`, `<input>`, `<select>`, `<textarea>` or `<dialog>`; a missing control is added to the contract.
- Tailwind utilities only: no new `.css` rule, no inline `style` for a look, no built class names.
- Colours, spacing and type from theme tokens (light and dark).
- Every surface with something to offer has a `contextMenu`.
- Reduced motion honoured; long lists virtualized or `content-visibility`.
- Long work no screen shows is declared in the background tray, not given a spinner of its own.

**A plugin tab** (see [[UI guidelines › Plugin tab anatomy]] and [[UI guidelines › Patterns]])
- Opens with one `ui-page-header` whose toolbar holds one primary action, or is one of the three tabs that are their own chrome.
- Loading, empty and not-loaded states are the `ui-empty` forms; a failure is a toast, not text in the layout.
- Forms are `ui-form-dialog` or inline in the detail pane; deletes are `ui-confirm` with `tone: danger`.
- States use `ui-status`; wording is sentence case, "Reading the X…", and a button names its act.
