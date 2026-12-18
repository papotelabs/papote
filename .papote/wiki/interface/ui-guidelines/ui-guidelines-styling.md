# UI guidelines › Styling

**Rule: the shell is styled with Tailwind utilities, and nothing else**, with tokens and breakpoints shared with plugin views. Part of [[UI component guidelines]].

- **Tokens stay CSS variables:** [base.css](file:shell/src/styles/base.css) (light) and [theme.css](file:shell/src/styles/theme.css) (dark). `@theme inline reference` in [tailwind.css](file:shell/src/styles/tailwind.css) maps them to utilities, so palettes still switch at run time. `gap-3` is `--space-3`; any other length is arbitrary (`px-[0.45rem]`).
- **Class lists live in `look.ts` files**, one table per design prop, every class written whole. Never build one (`` `text-${tone}` ``): Tailwind reads the source. Shared tables are in [look.ts](file:shell/src/ui/lib/look.ts) (`TONE_TEXT`, `TONE_FILL`, `GAP`, `TOUCH`, `DISABLED`, `FOCUS_INSET`, `MIRROR_RTL`, `PANEL`); each area has its own ([ui/look.ts](file:shell/src/ui/look.ts), [ui/dock/look.ts](file:shell/src/ui/dock/look.ts), [editor/look.ts](file:shell/src/editor/look.ts)…).
- **Breakpoints:** `regular:`, `wide:`, `max-regular:`, `max-wide:` and the `@` forms, from `BREAKPOINTS` via `bp()`. No `min-[…]`, `max-[…]` or `@[…]` width in `ui/lib/` ([breakpoints.test.ts](file:shell/test/breakpoints.test.ts) holds it). See [[UI guidelines › Responsive design]].
- **Logical utilities only:** `inline-*`, `block-*`, `min-inline-0`, `ps-*`, `mbs-*`, `border-be`; never `w-*`, `h-*`, `size-*`, `pl-*`, `left-*`.
- **Layers:** `theme, preflight, base, components, utilities`; all of `src/` is scanned for classes.
- **Plain CSS that stays:** [boot.css](file:shell/src/styles/boot.css) (paints before the bundle), [keys.css](file:shell/src/styles/keys.css) and [keys-kept.css](file:shell/src/styles/keys-kept.css) (the shortcuts pass, unlayered; do not add to them), and the few rules in `tailwind.css` a utility cannot write.
- **Plugins:** a view sends design props, never CSS or a class.
