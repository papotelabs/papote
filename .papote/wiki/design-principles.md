# Design principles

Rules for how the Papote shell looks and moves, for anyone drawing a screen or a component. Component rules (text, slots, width) are in [[UI component guidelines]]; speed rules in [[Frontend performance principles]]; what the experience must be (interaction, wording) in [[UX guidelines]].

**Checked against the code on 2026-12-18.**

## One product

The shell and every plugin tab share one design language: the same tokens (below), the same frame for a tab ([[UI guidelines › Plugin tab anatomy]]) and the same patterns for states, lists, forms and confirmations ([[UI guidelines › Patterns]]). A new screen starts from those pages, not from another plugin's file. Where the code does not follow yet: [[UI consistency audit]].

| Principle | What the code does |
|---|---|
| Provenance is visible | Three tokens say where a thing comes from: `--core` `#5b4fd6` (Papote), `--plug` `#0b5e66` (a plugin), `--glue` `#8a2552` (what you and the AI wrote), in [base.css](file:shell/src/styles/base.css). |
| Papote plum | `#2a2238` is the accent and the logo ink (`--accent`, `--logo-ink`), not the provenance colour of the core. |
| Design tokens | Spacing, radius, type and palette are CSS variables in [base.css](file:shell/src/styles/base.css); [theme.css](file:shell/src/styles/theme.css) gives the dark values; [tailwind.css](file:shell/src/styles/tailwind.css) maps them to utilities. |
| One way to style | Tailwind CSS v4 (`tailwindcss` 4.x in [shell/package.json](file:shell/package.json)); looks live in `look.ts` tables such as [ui/lib/look.ts](file:shell/src/ui/lib/look.ts). See [[UI guidelines › Styling]]. |
| Motion is short | Durations are tokens: `--dur-fast` 100 ms, `--dur-pop` 140 ms, `--dur-med` 180 ms, `--dur-slow` 240 ms, plus `--dur-flash` 900 ms for the "just changed" highlight. |
| Reduced motion | Under `prefers-reduced-motion` the panel motion is switched off (`--panel-dur: 0s`) and animations carry `motion-reduce:` variants. |
| Layout follows the container | Components size to their container, not the window: [[UI guidelines › Responsive design]]. |
| Components | The shell draws only with the library in `shell/src/ui/lib/`: [[UI guidelines › Component library]]. |
| Plugins speak design props | A plugin view sends `tone`, `size`, `emphasis` and spacing steps 0 to 6, never CSS; spacing steps and tones are the same ones the shell uses ([[UI guidelines › Plugin tab anatomy#Spacing and type]]). |
| One situation, one drawing | Loading, empty, not loaded, list, detail, form and confirmation look the same in every tab: [[UI guidelines › Patterns]]. |
