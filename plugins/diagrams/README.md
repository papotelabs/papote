# Diagrams plugin

Draws the fenced **`mermaid`** and **`salt`** blocks of every Markdown document Papote shows (a file in the Files tab, a Wiki page, a Dashboard note, an agent's reply), with zoom, pan and maximise. Without it, the blocks show as code.

It has no backend and asks for no permission. It fills the slot `shell.fence` twice (`mermaid`, `salt`) with one **render frame**, `dist/frame/draw.js`: a module the shell imports in a hidden, sandboxed frame that reaches nothing. The shell sends it a block's language, text and the app's colours; it answers SVG text, which the shell cleans before showing it. The specification is the wiki page *Diagrams plugin* (`.papote/wiki/plugins/diagrams-plugin.md`).

- **Mermaid** is bundled whole into the frame, run with `securityLevel: 'strict'` (no click handlers, no HTML in labels), in the app's colours, one render at a time.
- **Salt** ([PlantUML Salt](https://plantuml.com/salt)) has no JavaScript renderer: `frame/salt.ts` reads the subset the Wiki's prompts ask for (groups `{`, `{+`, `{#`, other group marks read as plain; buttons, fields, dropdowns, checkboxes, radio buttons, separators) and `frame/saltSvg.ts` draws it. Both are pure and bounded: a hostile block cannot nest or grow past their limits.

A block that cannot be drawn shows its text and the reason (Mermaid's, or the parser's).

## Folder layout

```
plugins/diagrams/
  plugin.json         the manifest: the two `shell.fence` entries, each naming the frame
  package.json        `build` bundles the frame with esbuild; `typecheck`; `test`
  GUIDE.md            the guide `papote.guide` reads to agents
  frame/draw.ts       the frame's entry: `draw({ lang, source, theme })`, Mermaid or Salt
  frame/salt.ts       the Salt parser
  frame/saltSvg.ts    the Salt wireframe as SVG
  frame/theme.ts      the app's colours, checked
  test/               the parser, the drawing, and hostile input
```

## Build and test

From the repository's root, `pnpm install`, then in this folder:

```
pnpm build       # dist/frame/draw.js
pnpm typecheck
pnpm test        # vitest
```

The tests run in Node, without a DOM: `frame/draw.ts` is tested on its Salt path (`hostile.test.ts`); its Mermaid path and render queue are checked in the app.
