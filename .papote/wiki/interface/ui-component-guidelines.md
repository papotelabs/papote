# UI component guidelines

Rules for every component of the SolidJS shell (`shell/src/`) and every plugin view or card, for the agents and people who build them. Words you do not know are in the [[Glossary]]. *Checked against the code on 2026-12-18.*

- [[UI guidelines › Text and i18n]]: internationalisation. No literal user-visible string; per-area catalogues, plurals, `Intl`, logical CSS, right-to-left.
- [[UI guidelines › Responsive design]]: adapt to the container's width (container queries, compact / regular / wide), never hide functionality.
- [[UI guidelines › Slots]]: offer a slot where a plugin could add content; an empty slot draws nothing.
- [[UI guidelines › Component library]]: draw only with `shell/src/ui/lib/`; a missing control joins the contract.
- [[UI guidelines › Styling]]: Tailwind utilities only, class tables in `look.ts`.
- [[UI guidelines › Context menus]]: no native menu; declare a shell menu with `contextMenu`.
- [[UX guidelines]]: what the experience must be (principles, interaction, wording, accessibility); the yardstick for reviews.
- [[Design principles]]: provenance colours, tokens, motion.
- [[Frontend performance principles]]: batching, workers, Markdown pool, `content-visibility`.
- [[Desktop app (Tauri)]]: the native window around the shell, how it starts the server, flavours, the dev loop.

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
