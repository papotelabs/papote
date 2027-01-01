// Two parts of the Browser tab's window (tab.ts) that redraw only when what they show changed: the
// strip of tabs, and the slim note under the toolbar.

import { el, insert, remove, text, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { StripTab } from "./chromeModel.ts";
import type { Slot } from "./slot.ts";

/** The strip: a `ui-tab` for each page, rebuilt when anything one shows changed. `again`: the next draw rebuilds it. */
export function stripOf(strip: ElementNode<"ui-tabs">): { draw(out: MutationRecord[], props: StripTab[]): void; again(): void } {
  let key = "";
  let count = 0;
  return {
    again: () => { key = ""; },
    draw(out, props) {
      const next = JSON.stringify(props);
      if (next === key) return;
      key = next;
      for (let i = count - 1; i >= 0; i -= 1) out.push(remove(strip, i));
      props.forEach((p, i) => { out.push(insert(strip, i, el("ui-tab", p))); });
      count = props.length;
    },
  };
}

/** What the note shows: an error with its button (`retry`: Retry, or Dismiss), or a link's ask (a warning). */
export interface Note {
  message: string;
  tone: "danger" | "warning";
  retry: { label: string; press(): void } | null;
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
