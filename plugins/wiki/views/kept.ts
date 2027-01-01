// What the Wiki tab keeps across the end of its worker (wiki: Wiki plugin › The tab), in the view's
// kept state (`keptState()`): the shell stops the worker as soon as the tab is left, so what lives only
// in its memory is lost then. The dialog open with what is typed in it (New page, a page's Settings,
// Add source; drafts.ts), cleared once it is saved or cancelled; each page's Sources fold. What is
// shown (the page, the folder) is the address's. A delete confirmation is never kept. The Pages pane
// keeps its own search (pages.ts) and folders (@papote/plugin-common/foldertree).

import { keptState } from "@papote/plugin/view";
import { readFormDraft, type FormDraft } from "./drafts.ts";

const kept = keptState();

/** The dialog open and its text: typed text, written after a pause; cleared at once when saved or cancelled. */
export const formDraft = kept.field<FormDraft | null>("wiki.form", null, (v) => readFormDraft(v), { typed: true });

/** The pages whose Sources fold is open, by page id. */
export const sourcesOpen = kept.map<true>("wiki.sources", (v) => (v === true ? true : undefined), { max: 100 });
