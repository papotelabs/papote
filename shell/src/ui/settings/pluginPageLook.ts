// Class lists of the plugin settings page's sections below its form (PluginLends, PluginGrants,
// PluginUsers): one row per contribution, grant or user, as the mockup's `.contrib` and `.rw`.

import { cx } from "../lib/native";

/** A list of rows, without bullets. */
export const PP_LIST = "m-0 flex list-none flex-col p-0";
/** One row: an icon, the words, and what sits at the end (a badge, a link). */
export const PP_ROW = cx(
  "grid grid-cols-[1.6rem_minmax(0,1fr)_auto] items-center gap-3 border-bs border-border py-2 text-sm first-of-type:border-bs-0",
  "[&_b]:font-semibold @max-[30rem]/page:grid-cols-[1.6rem_minmax(0,1fr)]",
);
/** The row's icon, centred in its column. */
export const PP_ICON = "mx-auto inline-[1.1rem]! block-[1.1rem]! text-muted";
/** What sits at the row's end; under the words on a narrow page. */
export const PP_END = "justify-self-end @max-[30rem]/page:col-start-2 @max-[30rem]/page:justify-self-start";
/** A small heading over a list inside a section. */
export const PP_SUB = "m-0 text-xs font-bold tracking-[0.04em] text-muted uppercase";
/** The chips of the kinds a grant gives nothing of. */
export const PP_NONE = "flex flex-wrap gap-2";
export const PP_NONE_CHIP = "rounded-pill border border-border bg-surface-2 px-[0.55rem] py-[0.1rem] text-xs text-muted";
/** A line of text under a list. */
export const PP_NOTE = "m-0 text-xs text-muted";
/** "this page", beside the current workspace. */
export const PP_HERE = "text-xs text-muted";
