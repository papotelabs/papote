# Mockups plugin

A plugin that gives agents, and people, a place to **propose screens**. A mockup is one file under `.papote/mockups/`. It opens in the Mockups tab as a view, not as text, and a fenced block of it is drawn as a picture in every Markdown document Papote shows, so Wiki pages, agents' replies and Dashboard notes can show proposed screens. It reuses the [[Diagrams plugin]]'s `shell.fence` and render frame; the core needed nothing new.

## What the person sees

```mockup-wireframe
{
  {+ Mockups | [+ New mockup] }
  ..
  {
    All mockups › settings
    {+ [Papote UI] Plugin details | Edit | [✎] | [🗑] }
    {+ [Wireframe] Plugin details (B) | Edit | [✎] | [🗑] }
  }
}
```

- **The tab** (`Mockups`, icon `palette`): a folder's subfolders and mockups as cards. Each card has its kind, its file, **Edit** (the file in Files), **Rename or move**, **Delete** (asked in the card), and the wand for prepared conversations. **New mockup** asks for a name, a folder and a kind, and the backend writes a small starter.
- **A mockup open** has a segmented control:
  - **Live** (Papote UI only): drawn with the shell's real components. Fields take typing; buttons do nothing.
  - **Picture**: as every other document shows it (a `ui-markdown` holding its fence).
  - **Source**: its text, the block that embeds it, and its `mockup:` link.
- **The Mockups pane** in the tab's rail: the folder tree, the open mockup marked, a filter, and New mockup.
- **Ctrl K** finds mockups by name. **`mockup:folder/Name`** links open one from anywhere; each segment is percent-encoded (a space is `%20`, and `(`, `)` and `'` too), so the link stands as a Markdown link's target whatever the name holds. The Source view, the menu's prepared prompts (`{link}`), the palette and the answers of `read` and `write` (`link`) all give it in that form. **New mockup** is a palette command.
- **In a conversation**, `mockups.write` and `mockups.show` leave a card (kind `mockup`) with the picture and **Open in Mockups**.

## Three kinds, one file each

| Kind | File | Fence | Drawn |
|---|---|---|---|
| `ui` | `.ui.json` | `mockup-ui` | Live in the tab; elsewhere the frame answers the checked tree and **the shell draws it** with the real components, apart and inert |
| `wireframe` | `.salt` | `mockup-wireframe` | The Diagrams plugin's Salt parser and SVG drawing, imported from `plugins/diagrams/frame` at build time and **bundled into the Mockups frame**: it draws with no Diagrams plugin in the workspace |
| `html` | `.html` | `mockup-html` | The page laid out in the frame and copied as a picture |

A fourth language, `mockup`, tells the kind from the text: JSON is `ui`, `<…` is `html`, anything else is a wireframe. **The file's text is exactly what a fenced block holds**, so a mockup is embedded by pasting it; a copy in a Wiki page does not follow later changes, the `mockup:` link does.

The `ui` format is `{ "width", "root" }` (or a node alone). A node is text or `{ "tag", "props", "children" }`. It uses 34 of the shell's components, each with a subset of its props (`UI_PROPS` in `shared/format.ts`); tests hold that list inside `@papote/plugin`'s `COMPONENTS` and equal to the backend's `UI_TAGS` (`check.rs`). Left out: what opens over the page (menus, popovers, dialogs, tooltips), what loads or reaches anything (editors, logs, slots, the browser, file pickers), virtual lists, and props that act (`keys`, `menu`, `href`). `parseUi` drops unknown props, keeps only plain values (`options` and `columns` cleaned), fills required props, and refuses an unknown component or one in the wrong place (`ui-tab` outside `ui-tabs`) with a sentence the agent can act on. A live mockup whose record the shell refuses shows an empty panel; it is inserted by a record of its own, so the rest of the tab stays. **A link in a live mockup does nothing:** a `ui-markdown` there has its `[`, `<` and bare `http(s)://` and `www.` addresses made inert, and a `ui-link` goes to `#`.

**Storage.** Files live in folders, with no index. A name is unique in its folder whatever its kind and case, and `write` and `move` refuse one that ends in `.html`, `.salt` or `.ui.json` (in any case): `Home.html` written as a `ui` mockup would be the file `Home.html.ui.json`, which reads back as the HTML mockup `Home`. `find` tries the text as a whole id before it reads an extension, so an older mockup with such a name is still found. A write goes through a staging file `.<name>.tmp` renamed over the mockup. The `id` is `folder/Name`; an id given in another case still finds the mockup (each folder matched exactly first, then in any case, then the name the same way), and the answer always carries the real id (`Store::real_dir`).

## The picture of an HTML page

The shell shows a frame's answer only as cleaned SVG (`svgClean.ts`), which removes form controls and images, removes a `style` attribute holding a foreign `url()`, and keeps `foreignObject`; and a `<style>` in the picture would style the whole app. So `frame/picture.ts`:

1. Parses the page in an inert document. Scripts, frames' sources, `on…` handlers and every attribute that loads (`src`, `href`, `srcset`, `poster`…) go. A link keeps `href="#"` so `:link` styles still apply. An image gets a blank `data:` SVG of 160×100, so CSS sizes apply to it.
2. Lays it out at the mockup's width (`<meta name="mockup-size" content="390x844">`, default 1024, at most 2,400 px, which clips what is wider) in a **shadow root**, under two wrappers standing for `<html>` and `<body>`. `frame/css.ts` points the sheets' `html`, `body` and `:root` at them, decides media queries for the mockup's width and the app's theme, and drops `@import`. The `<html>` wrapper is `flow-root`, so margins measure as in the copy.
3. Copies each element as a plain `div` or `span` (or `br`, or an inline `svg` with its paint written on each shape), with the computed values that differ from what it would get anyway: an inherited property when it differs from its parent's, any other when it differs from a plain `div`'s or `span`'s measured in a clean shadow root. `box-sizing` is always written; the root writes every inherited property.
4. Draws stand-ins for what cannot be copied: inputs, selects and text areas become look-alikes showing their value or placeholder; checkboxes, radio buttons, ranges and colours are drawn by hand; images, videos, canvases and frames become named boxes of their size; `::before` and `::after` with text become spans; `position: fixed` becomes `absolute`, `sticky` becomes `relative`.
5. Answers one `<svg>` with one `foreignObject`, at most 8,000 px tall and 6,000 elements.

Limits: `vw`/`vh` units use the frame's 1600×1200 window, and an `<ol start>` loses its start.

The `ui` kind does not go this way: `frame/draw.ts` reads and checks the tree (`parseUi`) and answers it as `{ papoteUi: 1, width, root }`, and the shell draws it with the real components (`shell/src/ui/lib/diagrams/frameAnswer.ts`), inert, with the components, depth and node count it allows. The plugin holds no HTML copy of the components (there is no `frame/uiHtml.ts`).

An inline `<svg>` of the page counts its shapes toward the 6,000-element cap before it is copied; past it, a "Picture" stand-in is drawn instead.

**Safety:** the frame is the Diagrams frame's sandbox (no request, no storage, an opaque origin), and the shell cleans its answer; the extract only removes things on top of that.

## The agent's side

- **Tools** (`backend/src/tools.rs`): `list`, `read`, `write { name, dir?, kind, source, replace? }`, `show`, `move`, `delete`. Sizes are in the manifest: `list`, `read` and `show` small, `write` and `move` **medium**, `delete` **large**; the approval level decides whether a call asks first. `write` and `move` check the name first (above), and `write` checks the text first (`check.rs`: the `ui` tree's components and places, size ≤ 200,000 bytes) and answers `notes` on what the picture leaves out (scripts, linked sheets, images). `read` and `write` answer the mockup's `link` (percent-encoded, to write as a Markdown link's target as it is). `read` (and the tab's `get`) refuses a file over 200,000 bytes from its size, before reading it, so a huge file dropped in the folder cannot exhaust the component's memory (`Store::read` in `store.rs`). `write` and `show` attach the card unless it would exceed 250 KiB.
- **Grant:** one, `files.write` on `${workspace}/.papote/mockups` (pre-opened as `/workspace/.papote/mockups`), which the runner creates at start when it is missing. A Mockups added before 2026-12-05 keeps its stored grant on `${workspace}/.papote` until it is added again.
- **Guide** (`GUIDE.md`): when to use which kind, every `ui` component and its props, the Salt subset the Diagrams parser reads, what HTML may rely on, and how to embed.
- **The designer agent** (`agents/designer.md`, `mockups.designer`): reads the guide and the code around the screen, asks only real choices, writes mockups with real content, reports in a few lines, and may write Wiki pages that embed mockups.
- **Prepared conversations** on a mockup (`offer.mockup`, place `mockups.mockup`): **Revise this mockup**, **Propose alternatives**, **Write a Wiki page about it**, all with the designer ([[Prepared conversations]]).

## Code

`plugins/mockups/`: `plugin.json`, `GUIDE.md`, `agents/designer.md`; `shared/` (format, answer checks); `frame/` (draw, picture, css, limits, theme; it imports `plugins/diagrams/frame/{salt,saltSvg}.ts` at build time and bundles its own copy); `views/` (tab, mockupsTab, forms, live, pane, card, model, data, strings); `backend/` (Rust: names, check, store, tools, plugin, tests); `test/` (vitest: format, `ui` reading and refusals, the HTML writer and escaping, selector rewriting, media queries, theme, routes, folder tree, answer checks); `harness/` (a manual browser check of the pictures).
