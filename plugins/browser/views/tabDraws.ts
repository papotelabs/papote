// Two parts of the Browser tab's window (tab.ts) that redraw only when what they show changed: the
// strip of tabs, and the slim note under the toolbar (and what it says).

import { el, setProp, text, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { StripTab } from "./chromeModel.ts";
import { keyedChildren } from "./keyed.ts";
import type { TabState } from "./model.ts";
import type { Slot } from "./slot.ts";
import type { Words } from "./strings.ts";

/** The props of a tab that change in place; `key` never does (a tab's node is its id's). */
const TAB_PROPS = ["label", "icon", "closable", "current", "mark"] as const;

/**
 * The strip: one `ui-tab` node per tab id (the shell keys its tab buttons by node, so a node kept
 * keeps the keyboard focus), its props set when they changed. `again`: the next draw sets them all.
 */
export function stripOf(strip: ElementNode<"ui-tabs">): { draw(out: MutationRecord[], props: StripTab[]): void; again(): void } {
  return keyedChildren<StripTab>(strip, 0, {
    key: (p) => p.key,
    make: (p) => el("ui-tab", p),
    update(node, next, before) {
      const tab = node as ElementNode<"ui-tab">;
      return TAB_PROPS.filter((name) => before === undefined || JSON.stringify(before[name]) !== JSON.stringify(next[name]))
        .map((name) => setProp(tab, name, next[name] ?? null)); // `null` removes a mark that went
    },
  });
}

/** What the note shows: an error with its button (`retry`: Retry, or Dismiss), or a link's ask (a warning). */
export interface Note {
  message: string;
  tone: "danger" | "warning";
  retry: { label: string; press(): void } | null;
}

/**
 * What the slim line under the toolbar shows for state `s`: an error, or a link's ask (warning),
 * else none. The tab list's failure (`listError`) has Retry, which clears it and reads the list
 * again; any other error has Dismiss, as nothing it could retry.
 */
export function noteFor(s: Pick<TabState, "error" | "asked">, listError: string | null, w: Words, act: { clear(): void; retry(): void }): Note | null {
  if (s.error && s.error === listError) return { message: s.error, tone: "danger", retry: { label: w.t("retry"), press: () => { act.clear(); act.retry(); } } };
  if (s.error) return { message: s.error, tone: "danger", retry: { label: w.t("dismiss"), press: act.clear } };
  return s.asked !== null ? { message: w.t("linkAsks"), tone: "warning", retry: null } : null;
}

/** The slim line under the toolbar in `slot`, or nothing (`null`). `again`: the next draw rebuilds it. */
export function noteOf(slot: Slot): { draw(out: MutationRecord[], note: Note | null): void; again(): void } {
  let key = "";
  return {
    again: () => { key = ""; },
    draw(out, note) {
      const next = note === null ? "" : `${note.tone}:${note.retry?.label ?? ""}:${note.message}`;
      if (next === key) return;
      key = next;
      if (note === null) {
        out.push(...slot.set(null));
        return;
      }
      const retry = note.retry === null ? [] : [el("ui-button", { size: "small" }, [text(note.retry.label)], { press: note.retry.press })];
      out.push(...slot.set(el("ui-callout", { tone: note.tone, anchor: "note" }, [text(note.message), ...retry])));
    },
  };
}
