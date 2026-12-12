// The prepared conversations' methods (wiki: Prepared conversations › Storage and scope), merged
// into `Methods`. The menus and the wand read `prepared.list`; Settings › Prepared conversations
// also writes with `set`, `reset` and `delete`, each answering the whole merged list.

import type { PreparedIdsParams } from "@bindings/PreparedIdsParams";
import type { PreparedListParams } from "@bindings/PreparedListParams";
import type { PreparedListResult } from "@bindings/PreparedListResult";
import type { PreparedSetParams } from "@bindings/PreparedSetParams";

export interface PreparedMethods {
  /** The workspace's presets, plugins' then the person's own, with the person's changes; hidden ones included. */
  "prepared.list": { params: PreparedListParams; result: PreparedListResult };
  /** Adds, replaces or changes presets (and a place's wand switch), all or none. */
  "prepared.set": { params: PreparedSetParams; result: PreparedListResult };
  /** Plugin presets' title, icon, prompt and setup back to the plugin's; hidden and order kept. */
  "prepared.reset": { params: PreparedIdsParams; result: PreparedListResult };
  /** An own preset removed; a plugin preset's every change dropped. */
  "prepared.delete": { params: PreparedIdsParams; result: PreparedListResult };
}
