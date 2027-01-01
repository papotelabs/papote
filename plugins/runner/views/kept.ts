// What the Runner tab keeps of the person's work past a tab switch, a reload or a restart
// (`keptState()` of @papote/plugin/view, whose header is the manual): the New script or Edit form
// while it is open, with what is typed in it (the environment's names, never its values), several
// scripts selected in the list, and the logs' wrap and time column. What is
// shown (the script, Run or History, the past run) is the address's (model.ts `scriptAddress`).
//
// A kept form only refills the form: it never saves, starts or allows a script by itself. An Edit
// form's draft names the script it edits; the tab drops it when that script is gone or another one
// is shown. Nothing here is a confirmation (Delete, Allow): those are the person's press, each time.
// What is read back is checked in keptModel.ts.

import { keptState } from "@papote/plugin/view";
import { readForm, readLogOptions, readRows, type KeptForm, type LogOptions } from "./keptModel.ts";

const kept = keptState();

/** The New script or Edit form, open, with what is typed: a draft, cleared once saved or cancelled. */
export const keptForm = kept.field<KeptForm | null>("tab.form", null, readForm, { typed: true });

/** Several scripts selected in the list; one alone is the address's, and keeps nothing. */
export const keptRows = kept.field<string[]>("tab.selected", [], readRows);

/** Wrap and the time column, one choice for every run's log (the Runner's start: wrapped, time of day). */
export const keptLogOptions = kept.field<LogOptions>("log.options", { wrap: true, timestamps: "time" }, readLogOptions);
