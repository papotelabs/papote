# Wiki plugin

A workspace's documentation as Markdown pages, filed in folders, linked by name and written from sources you can list. It lends:

- a **tab**, *Wiki*: the folder listing, a page open with its sources, unlisted pages, a page's settings and right-click menus;
- a **pane**, *Pages*, beside the tab: the folder tree and a search field;
- **`wiki:` links** (`shell.link`), resolved to the page by id or name, and a **Ctrl K** provider (`shell.search`);
- four **agent tools**, `wiki.list`, `wiki.create`, `wiki.update`, `wiki.delete` (the last held on a confirmation card);
- a **writer agent**, `wiki.writer`, that writes pages from the code, and a guide (`GUIDE.md`) and a note that tell every agent what "doc" means.

The specification is the wiki page *Wiki plugin* (`.papote/wiki/plugins/wiki-plugin.md`); this file is the map of the code.

## Storage

With the **Folder** setting at its default `.papote/wiki`: the index `.papote/wiki.json`, one Markdown file per page under `.papote/wiki/`, and `.papote/wiki.lock` while a write is in progress. The Folder must be inside `.papote`, the plugin's one grant: a folder outside is refused with a message saying so, since the sandbox refuses such a path inside the component and no permission card could offer it.

A write takes the lock (other copies of the plugin wait for it), reads the index and the pages, and writes the pages that changed, then the index, then removes the pages no entry lists. Every file it replaces or removes is first checked to be as it was read (a fingerprint of its bytes, or still absent), so a page an agent wrote with `files.write` meanwhile, or an index edited by hand, stops the write rather than being lost. A page that is not UTF-8 text is shown as far as it reads and never written over or moved.

## Folder layout

```
plugins/wiki/
  plugin.json                 the manifest: backend, settings, the tab, pane, links, search, menus, tools, agent
  package.json                `build` bundles the views and builds the component; `typecheck`; `test`; `lint`; `smoke`
  GUIDE.md                    the guide `papote.guide` reads to agents
  agents/writer.md            the writer agent
  scripts/build-backend.mjs   cargo build --target wasm32-wasip2, copied to dist/backend/wiki.wasm
  scripts/runner-smoke.mjs    runs the built component in Papote's runner (not part of `test`)
  backend/src/lib.rs          the component's entry
  backend/src/plugin.rs       the handlers, the tools' entry and the settings, on papote-plugin-sdk
  backend/src/tools.rs        the tools' schemas (equal to fixtures/tools.json) and calls
  backend/src/doc.rs          a doc and its rules, sources, the relinking of a rename (no IO)
  backend/src/store.rs        create, update, delete, under the lock
  backend/src/listing.rs      reading the index and the pages
  backend/src/write.rs        writing them back, each file checked to be as read
  backend/src/lock.rs         the lock file, its token and the stale takeover
  backend/src/orphans.rs      unlisted pages, the listing's overview, adopt and delete
  backend/src/links.rs        `resolveLink`, Ctrl K, heading anchors
  backend/src/search.rs       the search, ranked by field
  backend/src/layout.rs       where the files are, page file names
  backend/src/fsio.rs         file reads, writes through a temporary file, the walk of the pages
  backend/src/tests/          the backend's tests, on temp folders
  shared/types.ts             the handlers' answers, checked before anything is drawn
  views/tab.ts, wikiTab.ts    the Wiki tab
  views/pages.ts              the Pages pane
  views/*.ts                  the listing, a page, forms, the model, the words (English; numbers and dates by locale)
  test/                       the views against a stand-in shell and backend
```

## Build and test

From the repository's root, `pnpm install`, then in this folder:

```
pnpm build        # views to dist/views, the component to dist/backend/wiki.wasm (needs wasm32-wasip2)
pnpm typecheck
pnpm test         # vitest, then cargo fmt --check and cargo test in backend/
pnpm lint         # cargo clippy -D warnings
```

In Papote, add the plugin to a workspace (Settings › Marketplace), then use the tab or ask an agent for a doc.
