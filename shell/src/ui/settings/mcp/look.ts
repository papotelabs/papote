// Settings › MCP servers' look (mockup mcp-links/styles.css, its `.mc-*` rules), as Tailwind class
// lists. Narrow layouts follow the page's own width (container `page`), at the mockup's 46rem.

import { cx } from "../../lib/native";

/* ---------- A server's mark: a coloured square with its initial (the server gives no logo) ---------- */

const MARK_BASE = "inline-grid flex-none place-items-center font-bold text-white";
export const MARK = cx(MARK_BASE, "inline-[2rem] block-[2rem] rounded-[0.5rem] text-sm");
export const MARK_LG = cx(MARK_BASE, "inline-[2.75rem] block-[2.75rem] rounded-[0.7rem] text-lg");
/** Eight hues, picked by the link's id (`hueOf`), each with white text readable on it. */
export const MARK_HUE = [
  "bg-[#5e6ad2]", "bg-[#362d59]", "bg-[#0b5e66]", "bg-[#635bff]", "bg-[#9a3412]", "bg-[#166534]", "bg-[#1e40af]", "bg-[#7e22ce]",
] as const;

/* ---------- The status: a dot and a word, readable without colour ---------- */

const ST_BASE = "inline-flex items-center gap-[0.35rem] text-xs font-semibold whitespace-nowrap before:inline-[0.5rem] before:block-[0.5rem] before:rounded-full before:content-['']";
export const STATUS = {
  ok: cx(ST_BASE, "text-ok-text before:bg-current"),
  wait: cx(ST_BASE, "text-pending-text before:border-2 before:border-current before:bg-transparent"),
  bad: cx(ST_BASE, "text-bad-text before:bg-current"),
  off: cx(ST_BASE, "text-muted before:bg-current"),
} as const;

/* ---------- The list ---------- */

export const LIST = "m-0 flex list-none flex-col p-0";
export const ROW = cx(
  "grid grid-cols-[2rem_minmax(0,1fr)_auto] items-start gap-x-3 gap-y-1 border-bs border-border py-3 text-sm",
  "first:border-bs-0 first:pbs-0 last:pbe-0",
  "@max-[46rem]/page:grid-cols-[2rem_minmax(0,1fr)]",
);
export const ROW_NAME = "flex flex-wrap items-center gap-2 [&_b]:font-semibold";
export const ROW_URL = "font-mono text-xs text-muted [overflow-wrap:anywhere]";
export const ROW_META = "flex flex-wrap items-center gap-x-2 gap-y-[0.2rem] text-xs text-muted";
export const ROW_SEP = "text-border-strong";
export const ROW_ACTS = "flex flex-wrap items-center justify-end gap-1 @max-[46rem]/page:col-start-2 @max-[46rem]/page:justify-start";
/** The status's reason under a row, across its text and actions. */
export const ROW_WIDE = "col-start-2 col-end-[-1]";
export const ON_LABEL = "inline-flex items-center gap-2 text-xs text-muted";

export const WARN = "flex items-start gap-2 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-xs text-pending-text [&_.ui-glyph]:mbs-[0.1rem] [&_.ui-glyph]:flex-none";
export const WARN_BAD = "flex items-start gap-2 rounded-sm border border-bad-border bg-bad-bg px-3 py-2 text-xs text-bad-text [&_.ui-glyph]:mbs-[0.1rem] [&_.ui-glyph]:flex-none";

/* ---------- The empty state ---------- */

export const EMPTY = "flex flex-col items-center gap-3 rounded-md border border-border bg-surface px-5 py-6 text-center [&_p]:max-inline-[30rem] [&_p]:text-sm [&_p]:text-muted";
export const EMPTY_RING = "grid inline-[3.5rem] block-[3.5rem] place-items-center rounded-full bg-accent-soft text-accent-text [&_.ui-glyph]:inline-[1.5rem] [&_.ui-glyph]:block-[1.5rem]";
export const EXAMPLES = "flex flex-wrap justify-center gap-2";
export const EXAMPLE = "rounded-pill border border-border bg-surface-2 px-2 py-[0.1rem] font-mono text-xs text-muted";

/* ---------- The form ---------- */

export const FORM = "grid grid-cols-[minmax(0,2fr)_minmax(0,1fr)] gap-3 @max-[46rem]/page:grid-cols-[minmax(0,1fr)] [&_.ui-text-field]:inline-full";
export const FULL = "col-span-full";
export const AUTH_SUB = cx(
  "grid grid-cols-[minmax(0,1fr)_minmax(0,2fr)] gap-3 rounded-sm bg-surface-2 p-3 ms-[1.6rem] [&_.ui-text-field]:inline-full",
  "@max-[46rem]/page:grid-cols-[minmax(0,1fr)] @max-[46rem]/page:ms-0",
);
export const LOCAL = "col-span-full rounded-sm border border-pending-border bg-pending-bg p-3 text-sm";
export const FOOT = "flex flex-wrap items-center justify-end gap-2";
export const HEAD_ROW = "flex flex-wrap items-center gap-2";
export const SECRET_ROW = "flex items-center gap-2 [&_.ui-text-field]:flex-1";

/* ---------- A test's outcome ---------- */

const TEST_BASE = "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-md border p-3 text-sm [&_b]:font-semibold";
export const TEST_OK = cx(TEST_BASE, "border-ok-border bg-ok-bg");
export const TEST_BAD = cx(TEST_BASE, "border-bad-border bg-bad-bg");
export const TEST_WAIT = cx(TEST_BASE, "border-pending-border bg-pending-bg");
const RING_BASE = "inline-grid inline-[2.2rem] block-[2.2rem] flex-none place-items-center rounded-full bg-surface";
export const RING_OK = cx(RING_BASE, "text-ok-text");
export const RING_BAD = cx(RING_BASE, "text-bad-text");
export const RING_WAIT = cx(RING_BASE, "text-pending-text");

/* ---------- A server's tools ---------- */

export const TOOLS = "m-0 flex list-none flex-col p-0";
export const TOOL = cx(
  "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 border-bs border-border py-2 text-sm first:border-bs-0",
  "@max-[46rem]/page:grid-cols-[minmax(0,1fr)]",
);
export const TOOL_NAME = "font-mono text-xs font-semibold [overflow-wrap:anywhere]";
export const TOOL_HEAD = "flex flex-wrap items-center gap-x-[0.4rem] gap-y-[0.2rem]";
export const TAG = "inline-block rounded-sm bg-surface-2 px-[0.4rem] text-[0.66rem] font-semibold text-muted";
export const TAG_NEW = "inline-block rounded-sm bg-pending-bg px-[0.4rem] text-[0.66rem] font-semibold text-pending-text";
export const FROM_SERVER = "inline-block rounded-sm border border-dashed border-border-strong px-[0.35rem] text-[0.62rem] text-muted";
export const TOOL_CTL = "flex items-center gap-3";
export const REVIEW = "col-span-full flex flex-col gap-2 rounded-sm border border-border bg-surface-2 p-3 text-xs";
export const SCHEMA = "m-0 max-block-[15rem] overflow-auto rounded-sm bg-code-bg p-2 font-mono text-[0.68rem] text-code-text whitespace-pre-wrap";
export const QUOTE = "m-0 border-s-[3px] border-border-strong bg-surface-2 px-3 py-2 text-xs text-muted whitespace-pre-wrap";

/* ---------- The detail's head and workspaces ---------- */

export const DETAIL_HEAD = "flex flex-wrap items-center gap-3 [&_h1]:text-xl [&_h1]:leading-[1.2]";
export const DETAIL_TITLE = "flex min-inline-0 flex-1 flex-col gap-[0.15rem]";
export const WS_LIST = "m-0 flex list-none flex-col p-0";
export const WS_ROW = "flex items-center gap-3 border-bs border-border py-2 text-sm first:border-bs-0";
export const WS_PICK = "m-0 min-inline-0 border-0 p-0 flex flex-wrap gap-x-4 gap-y-2 text-sm";

/* The browser sign-in, waiting (`.mc-signin`) */
export const SIGN_IN_WAIT = "flex flex-wrap items-center gap-2 rounded-sm border border-border bg-alt-bg px-3 py-2 text-xs text-alt-text [&_b]:text-text";
