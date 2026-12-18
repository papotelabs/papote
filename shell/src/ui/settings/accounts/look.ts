// Settings › Connected accounts' look (mockup accounts/Connected accounts), as Tailwind class lists.
// The page's cards, notices and badges are the shared ones (../look.ts, ../../look.ts); these are
// its own rows. Each list is written whole, for Tailwind to find it.

import type { BadgeTone } from "../../../state/accountRules";
import { cx } from "../../lib/native";
import { BADGE, BADGE_OK } from "../../look";

/** A provider's head: its name, then Connect at the end. */
export const AC_HEAD = "flex flex-wrap items-center gap-x-3 gap-y-2 [&_h2]:me-auto";
/** The accounts, one row each. */
export const AC_LIST = "m-0 flex list-none flex-col p-0";
/** An account: its mark, its words, then its badge and buttons, which drop under the words when narrow. */
export const AC_ROW = cx(
  "grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-3 gap-y-2 border-bs border-border py-3 first:border-bs-0",
  "@max-[35rem]/page:grid-cols-[auto_minmax(0,1fr)] @max-[35rem]/page:[&>.ac-acts]:col-start-2 @max-[35rem]/page:[&>.ac-acts]:justify-start",
);
/** The account's first letter, in a round mark (the mockup's avatar). */
export const AC_MARK = "inline-grid inline-[2rem] block-[2rem] flex-none place-items-center rounded-[50%] bg-accent-soft text-sm font-bold text-accent-text";
/** The badge and the buttons. */
export const AC_ACTS = "ac-acts flex flex-wrap items-center justify-end gap-2";
/** Used by: its lead, then the plugins and workspaces, as a small list under the scopes. */
export const AC_USED = "mbs-1 flex flex-wrap items-baseline gap-x-2 text-xs text-muted";
export const AC_USES = "m-0 flex list-none flex-wrap gap-x-3 gap-y-1 p-0 [&_b]:font-semibold [&_b]:text-text";
/** One Used by entry: its plugin and workspace, then Revoke. */
export const AC_USE = "inline-flex items-center gap-1";
/** The wait for the browser: a spinner, its words, then Open the page again and Cancel. */
export const AC_WAIT = "flex flex-wrap items-center gap-3 rounded-sm border border-border bg-surface-2 px-3 py-2 text-sm [&_b]:font-semibold";
/** The client form's fields, side by side when they fit. */
export const AC_FIELDS = "grid grid-cols-[repeat(auto-fit,minmax(14rem,1fr))] gap-3 [&_.ui-text-field]:inline-full";
/** The banner while the store is locked. */
export const AC_LOCKED = "flex flex-wrap items-center gap-3 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-sm text-pending-text [&>span]:flex-1";

const BADGE_WAIT = "inline-block rounded-pill bg-pending-bg px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap text-pending-text";

/** A status badge's look by its tone. */
export const AC_BADGE: Record<BadgeTone, string> = {
  ok: BADGE_OK,
  wait: BADGE_WAIT,
  busy: BADGE,
  lock: BADGE_WAIT,
};
