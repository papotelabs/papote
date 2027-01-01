// What the Mockups tab keeps across the end of its worker (wiki: Mockups plugin › The tab), in the
// view's kept state (`keptState()`): the shell stops the worker as soon as the tab is left. The
// dialog open with what is typed in it (drafts.ts), cleared once it is saved or cancelled; the mode
// each mockup was shown in. What is shown (the mockup, the folder) is the address's; a delete
// confirmation is never kept. The pane keeps its own filter (pane.ts) and folders
// (@papote/plugin-common/foldertree).

import { keptState } from "@papote/plugin/view";
import { readFormDraft, readMode, type FormDraft } from "./drafts.ts";

const kept = keptState();

/** The dialog open and its text: typed text, written after a pause; cleared at once when saved or cancelled. */
export const formDraft = kept.field<FormDraft | null>("mockups.form", null, (v) => readFormDraft(v), { typed: true });

/** Live, Picture or Source of each mockup, by id. */
export const modes = kept.map("mockups.modes", readMode, { max: 100 });
