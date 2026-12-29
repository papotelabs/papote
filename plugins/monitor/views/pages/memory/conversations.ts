// "By conversation" (mockup monitor-plugin#memory, the card under the chart and the consumers):
// what each conversation's `claude` and what it starts hold now, from `byConversation` of the
// `processes` answer (a compaction's processes count with their conversation), the top 5 by
// memory, each a link that opens the conversation, with its processes, memory now and its peak
// over the range. Hidden while the Agents kind is not counted (the `kinds` setting), as the
// chart leaves those processes out.
//
// The bar against the workspace's `claudeMaxMemoryMb` cap is drawn only when the cap is known
// (`capMb`). A native backend cannot read it today (`settings.get` answers only the plugin's own
// settings), so the page passes none and the card shows the table without the bar and the note.

import { el, type MutationRecord } from "@papote/plugin/view";
import type { Processes } from "../../shared/answers.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import { conversationHref, type ConversationUse } from "../../shared/owner.ts";
import type { PageEnv } from "../../shared/page.ts";
import type { MemoryWords } from "./strings.ts";

/** How many conversations the card lists. */
export const CONVERSATIONS_SHOWN = 5;
/** From this share of the cap a conversation is marked amber. */
export const NEAR_CAP = 0.8;
const MB = 1024 ** 2;

/** One line of the card. */
export interface ConversationRow extends ConversationUse {
  /** Memory now against the cap, 0 to 1 and over; null without a cap. */
  share: number | null;
  near: boolean;
}

/** The conversations the card lists: the top ones by memory now, each with its share of `capMb`. */
export function conversationRows(list: readonly ConversationUse[], capMb: number | null): ConversationRow[] {
  const cap = capMb !== null && capMb > 0 ? capMb * MB : null;
  return list.toSorted((a, b) => b.memoryNow - a.memoryNow || a.id.localeCompare(b.id))
    .slice(0, CONVERSATIONS_SHOWN)
    .map((c) => {
      const share = cap === null ? null : c.memoryNow / cap;
      return { ...c, share, near: share !== null && share >= NEAR_CAP };
    });
}

/** Whether the card is shown: while the Agents kind is counted. */
export function showsConversations(p: Processes | null): boolean {
  return p !== null && p.totals.byKind.agent?.counted !== false;
}

interface Line {
  href: LiveProp<"ui-link", "href">;
  title: LiveText;
  processes: LiveText;
  now: LiveText;
  peak: LiveText;
  meter: { value: LiveProp<"ui-meter", "value">; text: LiveProp<"ui-meter", "text">; tone: LiveProp<"ui-meter", "tone">; label: LiveProp<"ui-meter", "label"> } | null;
}

/** The table of `count` lines, with the cap's column when `capMb`. */
function table(count: number, capMb: number | null, w: MemoryWords): Drawn<PageEnv> {
  if (count === 0) return { node: el("ui-text", { size: "small", emphasis: "low" }, [w.t("noConversations")]), update: () => [] };
  const lines: Line[] = [];
  const rows = Array.from({ length: count }, () => {
    const title = new LiveText("");
    const link = el("ui-link", { href: "" }, [title.node]);
    const meter = capMb === null ? null : el("ui-meter", { label: "", value: 0, max: 1, size: "small", text: "" });
    const line: Line = {
      href: new LiveProp(link, "href"), title, processes: new LiveText(""), now: new LiveText(""), peak: new LiveText(""),
      meter: meter && { value: new LiveProp(meter, "value"), text: new LiveProp(meter, "text"), tone: new LiveProp(meter, "tone"), label: new LiveProp(meter, "label") },
    };
    lines.push(line);
    // One line a row: a long title is cut with an ellipsis (whole for assistive software), a figure never wraps.
    return el("ui-table-row", {}, [
      el("ui-text", { truncate: true }, [link]),
      el("ui-text", { truncate: true }, [line.processes.node]),
      el("ui-text", { emphasis: "high", truncate: true }, [line.now.node]),
      el("ui-text", { truncate: true }, [line.peak.node]),
      ...(meter ? [meter] : []),
    ]);
  });
  const columns = [
    { label: w.t("colConversation") },
    { label: w.t("colProcesses"), align: "end" as const },
    { label: w.t("colNow"), align: "end" as const },
    { label: "", align: "end" as const },
    ...(capMb === null ? [] : [{ label: w.t("colCap", { cap: w.t("capMb", { mb: capMb }) }) }]),
  ];
  const node = el("ui-table", { label: w.t("conversationsList"), columns }, rows);
  const columnsProp = new LiveProp(node, "columns");
  const update = (e: PageEnv): MutationRecord[] => {
    const f = e.formats;
    const list = conversationRows(e.state.processes?.byConversation ?? [], capMb);
    const range = e.words.t(`range.${e.state.range}`);
    // The peak's heading names the range, which changes without the table being built again.
    const out: MutationRecord[] = [...columnsProp.set(columns.map((c, i) => (i === 3 ? { ...c, label: w.t("colPeak", { range }) } : c)))];
    lines.forEach((line, i) => {
      const c = list[i];
      if (!c) return;
      const title = c.title ?? e.words.t("owner.untitled");
      out.push(
        ...line.href.set(conversationHref(e, { page: "memory", path: [], query: {} }, c.id, c.workspace)),
        ...line.title.set(title),
        ...line.processes.set(f.number(c.processes)),
        ...line.now.set(f.bytes(c.memoryNow)),
        ...line.peak.set(f.bytes(c.memoryPeak)),
      );
      if (line.meter && c.share !== null) {
        const percent = f.percent(c.share * 100);
        out.push(
          ...line.meter.value.set(Math.min(c.share, 1)),
          ...line.meter.text.set(percent),
          ...line.meter.tone.set(c.near ? "warning" : null),
          ...line.meter.label.set(w.t("capMeter", { title, percent })),
        );
      }
    });
    return out;
  };
  return { node, update };
}

/** The card itself, its table rebuilt when the number of lines changes. */
function card(w: MemoryWords, capMb: number | null): Drawn<PageEnv> {
  const body = new Holder<PageEnv>();
  const note = capMb === null ? [] : [el("ui-text", { size: "small", emphasis: "low" }, [w.t("capNote", { cap: w.t("capMb", { mb: capMb }) })])];
  const node = el("ui-card", { title: w.t("byConversation"), subtitle: w.t("byConversationSub", { count: CONVERSATIONS_SHOWN }) }, [
    el("ui-stack", { gap: 2 }, [body.node, ...note]),
  ]);
  const update = (e: PageEnv): MutationRecord[] => {
    const count = conversationRows(e.state.processes?.byConversation ?? [], capMb).length;
    return body.show(String(count), () => table(count, capMb, w), e);
  };
  return { node, update };
}

/** The card while the Agents kind is counted; `capMb` the workspace's `claudeMaxMemoryMb` when known, else null (no bar, no note). */
export function conversationsCard(w: MemoryWords, capMb: number | null): Drawn<PageEnv> {
  const shown = new Holder<PageEnv>();
  const update = (e: PageEnv): MutationRecord[] => {
    const on = showsConversations(e.state.processes);
    return shown.show(on ? "card" : "hidden", () => (on ? card(w, capMb) : { node: el("ui-stack", { gap: 0 }), update: () => [] }), e);
  };
  return { node: shown.node, update };
}
