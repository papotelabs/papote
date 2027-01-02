// What the Files tab keeps across a tab switch, a reload and a restart (wiki: Files plugin › The
// tab), in the view's kept state (`keptState()`, @papote/plugin/view): its worker is stopped as soon
// as the tab is left, so what lives only in its memory is lost then. Declared here, imported by the
// tab alone (tab.ts), and handed to the parts that use them, which keep working without (in a test).
// Read once by `keptState().load()` in the tab's `onInit`, before the first draw.
//
// Each value for files or trees is kept per root (root.ts's key), so one root's never shows on
// another. Not kept: search results (the query runs again), what is transient (menus, busy flags),
// and the keys kept by hand before this (`files.tabs`, `editor.wrap`, `files.tree.options`).

import { keptState } from "@papote/plugin/view";
import { readPathDraft, type PathDraft, type PathDraftStore } from "./dialogs.ts";
import { readTreeKept, type TreeStore } from "./explorerParts.ts";
import { readMode } from "./markdown.ts";
import { readTrail, type Trail } from "./placeHistory.ts";
import { readRecents, readSearchOptions, type SearchMemory } from "./searchState.ts";
import type { Side } from "./sideTabs.ts";
import { readViewState } from "./viewState.ts";

const kept = keptState();

/** Each open file's place: the editor's first line, selection, the rendered document's place. Written after a pause (scrolls come fast). */
export const places = kept.map("files.places", readViewState, { max: 60, typed: true });

/** Text or Rendered of each Markdown file, Code or Preview of each SVG. */
export const modes = kept.map("files.modes", readMode, { max: 200 });

/** The side shown: the Explorer or Search. */
export const side = kept.field<Side>("files.side", "explorer", (v) => (v === "explorer" || v === "search" ? v : undefined));

/** Each root's open folders and selected row. */
export const trees: TreeStore = kept.map("files.tree.open", readTreeKept, { max: 6 });

/** The Search side's query (typed text), its options, and each root's recent searches. */
export const search: SearchMemory = {
  query: kept.field("files.search.query", "", (v) => (typeof v === "string" && v.length <= 2000 ? v : undefined), { typed: true }),
  options: kept.field("files.search.options", { caseSensitive: false, regex: false }, readSearchOptions),
  recents: kept.map("files.search.recents", readRecents, { max: 6 }),
};

/** The New file, New folder or Rename or move dialog left open, with its path half typed. */
export const pathDraft = kept.field<PathDraft | null>("files.pathDialog", null, (v) => readPathDraft(v), { typed: true });
export const pathDrafts: PathDraftStore = { set: (d) => { pathDraft.set(d); }, clear: () => { pathDraft.clear(); } };

/** The places Back and Forward go to, with the root they were walked in. Written after a pause (the cursor moves often). */
export const trail = kept.field<Trail | null>("files.trail", null, (v) => readTrail(v), { typed: true });
