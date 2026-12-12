// Installing from a folder or a zip: its look (mockup marketplace-install-file.html's own <style>),
// as Tailwind class lists. The install view is laid out as a store page (storeLook.ts); these are
// its own parts: the "From a file" badge, the picked path, the folder question, the refusal and
// the notes.

import { cx } from "../lib/native";

/** The origin badge of a plugin installed from a file: unsigned, no source behind it (dashed). */
export const BADGE_FILE = "inline-flex items-center gap-[0.3rem] rounded-pill border border-dashed border-border-strong bg-surface px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap text-text [&_svg]:inline-[0.85rem] [&_svg]:block-[0.85rem]";
/** Where the package came from, under the hero's short line. */
export const IF_FROM = "col-[2/-1] flex flex-wrap items-baseline gap-x-2 gap-y-[0.3rem] text-xs text-muted @max-regular/page:col-[1/-1] [&_svg]:inline-[0.85rem] [&_svg]:block-[0.85rem] [&_svg]:self-center";
export const IF_PATH = "font-mono text-[0.72rem] text-text [overflow-wrap:anywhere]";
/** A quiet note (the shadowing local copy, conflicts, "Also available from"). */
export const IF_NOTE = "m-0 flex items-start gap-2 rounded-sm border border-border bg-surface-2 px-3 py-2 text-xs [&_svg]:mbs-[0.15rem] [&_svg]:flex-none [&_svg]:text-muted";
/** What blocks the install, before the sections. */
export const IF_PROBLEMS = "m-0 flex flex-col gap-1 rounded-md border border-bad-text/40 bg-bad-bg px-3 py-2 text-sm text-bad-text [&_ul]:m-0 [&_ul]:ps-5";
/** The refusal: in the place of the view, centred. */
export const IF_ERR = cx(
  "flex flex-col items-center gap-2 rounded-md border border-bad-text/40 bg-bad-bg px-4 py-6 text-center",
  "[&_h2]:text-md [&_h2]:text-bad-text [&_p]:m-0 [&_p]:max-inline-[36rem]",
);
export const IF_ERR_ICON = "inline-[1.8rem]! block-[1.8rem]! text-bad-text";
export const IF_ACTS = "flex flex-wrap items-center justify-center gap-2";
/** A permission new in this version, marked beside its value. */
export const IF_NEW = "inline-block rounded-pill bg-accent-soft px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap text-accent-text";
/** The confirmation's line saying no publisher vouches for the plugin. */
export const IF_UNSIGNED = "m-0 flex items-center gap-2 rounded-sm border border-review bg-pending-bg px-3 py-2 text-sm font-semibold text-pending-text";
/** The confirmation's line naming the source's key that signed the package. */
export const IF_SIGNED = "m-0 flex flex-wrap items-center gap-[0.4rem] text-sm font-semibold text-ok-text";

// Installing from a source (mockup marketplace-install-source.html's own <style>).
/** A key's fingerprint, as the confirmation and the Signature row show it. */
export const IS_FP = "font-mono text-[0.72rem] text-text";
/** The download under way: in the place of the sections, until the package is read. */
export const IS_DL = "flex flex-col gap-2 rounded-md border border-border bg-surface-2 p-3 text-sm";
