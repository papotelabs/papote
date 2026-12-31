// The prepared conversations' methods (wiki: Prepared conversations › Storage and scope), merged
// into `Methods`. The menus and the wand read `prepared.list`; Settings › Prepared conversations
// also writes with `set`, `reset` and `delete`, each answering the whole merged list. `render`
// previews (and gives an unsent preset its text), `start` sends a Start dialog's message, `check`
// checks an editor's draft with sample values.
//
// Every type is the binding's; the run and check ones are re-exported for the shell's callers.

import type { PreparedCheckParams } from "@bindings/PreparedCheckParams";
import type { PreparedCheckResult } from "@bindings/PreparedCheckResult";
import type { PreparedIdsParams } from "@bindings/PreparedIdsParams";
import type { PreparedListParams } from "@bindings/PreparedListParams";
import type { PreparedListResult } from "@bindings/PreparedListResult";
import type { PreparedRenderResult } from "@bindings/PreparedRenderResult";
import type { PreparedRunParams } from "@bindings/PreparedRunParams";
import type { PreparedSetParams } from "@bindings/PreparedSetParams";
import type { PreparedStartResult } from "@bindings/PreparedStartResult";

export type { PreparedCheckParams, PreparedCheckResult, PreparedRenderResult, PreparedRunParams, PreparedStartResult };

export interface PreparedMethods {
  /** The workspace's presets, plugins' then the person's own, with the person's changes; hidden ones included. */
  "prepared.list": { params: PreparedListParams; result: PreparedListResult };
  /** Adds, replaces or changes presets (and a place's wand switch), all or none. */
  "prepared.set": { params: PreparedSetParams; result: PreparedListResult };
  /** Plugin presets' title, icon, prompt and setup back to the plugin's; hidden and order kept. */
  "prepared.reset": { params: PreparedIdsParams; result: PreparedListResult };
  /** An own preset removed; a plugin preset's every change dropped. */
  "prepared.delete": { params: PreparedIdsParams; result: PreparedListResult };
  /** The text a start would send, in parts by source; sends nothing. With `draft`: Test start's. */
  "prepared.render": { params: PreparedRunParams; result: PreparedRenderResult };
  /** Creates the conversation and sends the rendered text; `changed` when it is no longer `expect`. Refuses a draft. */
  "prepared.start": { params: PreparedRunParams; result: PreparedStartResult };
  /** An editor's draft checked with sample values: what it uses, whether it needs the dialog, where it is greyed. */
  "prepared.check": { params: PreparedCheckParams; result: PreparedCheckResult };
}
