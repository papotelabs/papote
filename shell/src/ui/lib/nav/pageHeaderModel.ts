// What `ui-page-header` reads from a view's props, and the arithmetic of when it folds. Pure: the
// drawing is in PageHeader.tsx, the bridge in ui/plugins/RemoteNav.tsx.

import type { PageHeaderBadge } from "@papote/plugin";
import { textOf, toneOf } from "../../../plugins/components";
import { leadingRun, trailingRun } from "../../../state/charRuns";

/** A badge's text is a mark, not a sentence: longer is cut. */
export const BADGE_MAX = 12;

/** A header's `badge`: a non-blank `label` (cut to {@link BADGE_MAX} characters) and its tone; anything else is none. */
export function pageBadgeOf(value: unknown): PageHeaderBadge | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const r = value as Record<string, unknown>;
  const label = Array.from(textOf(r.label).trim()).slice(0, BADGE_MAX).join("");
  if (label === "") return undefined;
  return { label, tone: r.tone === undefined ? undefined : toneOf(r.tone) };
}

/** How the title is cut: `middle` when asked, else at its end. */
export function truncateOf(value: unknown): "end" | "middle" {
  return value === "middle" ? "middle" : "end";
}

/** What leads the header: its tabs when asked, else its title. */
export function leadOf(value: unknown): "title" | "tabs" {
  return value === "tabs" ? "tabs" : "title";
}

/**
 * Whether a header led by its tabs draws its meta, which gives way before the tabs do. Hidden while
 * the tabs scroll (`overflow`: some out of view); drawn again only once the row's free room
 * (`slack`, px, measured without it) holds it (`meta` px) and a `gap`, so showing it scrolls nothing
 * and it never flickers. `shown`: whether it is drawn now.
 */
export function metaFits(shown: boolean, overflow: boolean, slack: number, meta: number, gap: number): boolean {
  if (overflow) return false;
  return shown || slack >= meta + gap;
}

/** At most this many characters stay whole at the end of a title cut in its middle that is not a path. */
const TAIL_MAX = 24;

/**
 * A title cut in its middle, as the part that gives way (`head`, cut at its end) and the part kept
 * (`tail`). A path keeps its last step and the separator before it (`.papote/wiki` + `/todo.md`);
 * other text keeps its last third, at most {@link TAIL_MAX} characters, whole characters only.
 * The spaces at the cut are no-break spaces: each part is drawn in a box of its own, whose edge
 * would drop them ("Whole instructions sent" + "Dec 20" read "sentDec 20").
 */
export function middleSplit(text: string): { head: string; tail: string } {
  const cut = Math.max(text.lastIndexOf("/"), text.lastIndexOf("\\"));
  if (cut > 0) return keptSpaces(text.slice(0, cut), text.slice(cut));
  const chars = Array.from(text);
  const keep = Math.min(Math.ceil(chars.length / 3), TAIL_MAX);
  return keptSpaces(chars.slice(0, chars.length - keep).join(""), chars.slice(chars.length - keep).join(""));
}

const NO_BREAK = "\u00a0";

/** `head` and `tail` with the spaces where they meet made no-break spaces, so both are drawn. */
function keptSpaces(head: string, tail: string): { head: string; tail: string } {
  const end = trailingRun(head, " ");
  const start = leadingRun(tail, " ");
  return {
    head: head.slice(0, head.length - end) + NO_BREAK.repeat(end),
    tail: NO_BREAK.repeat(start) + tail.slice(start),
  };
}

/**
 * Whether the header folds: its title row cannot hold the whole title (`title`, px), then each part
 * after it at its least (`parts`: a toolbar's controls, its actions with all that can fold folded),
 * `gap` apart, in `available` px. Folded, the controls move to a row of their own and the title
 * gives way. Unmeasured (`available` not finite or 0) it does not fold.
 */
export function headerFolds(title: number, parts: readonly number[], gap: number, available: number): boolean {
  if (!Number.isFinite(available) || available <= 0) return false;
  const drawn = parts.filter((p) => p > 0);
  const need = title + drawn.reduce((a, b) => a + b, 0) + gap * drawn.length;
  return need > available;
}
