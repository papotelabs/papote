// What the Monitor tab keeps of the person's way of looking past a tab switch, a reload or a restart
// (`keptState()` of @papote/plugin/view, whose header is the manual). The address already holds the
// page, the range, the filters and the sort; kept here is what is no address's: the Memory page's
// kinds hidden through the legend and its scale (Fit or To the alert), and the Processes tree's
// parents collapsed. A collapsed process no longer running is simply not drawn.

import { keptState } from "@papote/plugin/view";
import { isKind, type Kind } from "./answers.ts";

/** The most collapsed parents kept: the last ones collapsed. */
export const MAX_COLLAPSED = 100;

/** Kinds, as kept: undefined for anything else. */
export function readKinds(v: unknown): Kind[] | undefined {
  return Array.isArray(v) && v.every(isKind) ? [...new Set(v)] : undefined;
}

/** Process ids, as kept: undefined for anything else. */
export function readPids(v: unknown): number[] | undefined {
  return Array.isArray(v) && v.length <= MAX_COLLAPSED && v.every((p) => Number.isInteger(p) && p >= 0) ? (v as number[]) : undefined;
}

const kept = keptState();

/** The kinds hidden in "Memory by kind". */
export const keptHidden = kept.field<Kind[]>("memory.hidden", [], readKinds);
/** "Memory by kind" scaled to the memory alert's bar rather than to the peak. */
export const keptToAlert = kept.field("memory.toAlert", false, (v) => (typeof v === "boolean" ? v : undefined));
/** The parents collapsed in the Processes tree, by process id. */
export const keptCollapsed = kept.field<number[]>("processes.collapsed", [], readPids);
