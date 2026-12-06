// The Processes table (mockup monitor-plugin#processes, `.ptable`): one row per process drawn,
// name with its tree guides and what it runs, PID, kind, CPU with a bar, memory, uptime, state
// (active, idle, or over an alert: the culprit an active alert names) and its ⋯ menu. The rows are a pool: each poll fills them in place, rows are added or removed
// at the end only when their number changes, so the focus stays on the button pressed.

import { el, insert, remove, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Kind, Proc } from "../../shared/answers.ts";
import { niceMax } from "../../shared/chart.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import { isActive, isGroup, type GroupRow, type Guide, type Row, type SortKey, type TableRow } from "./model.ts";
import { alertsOn } from "../alerts/model.ts";
import type { AlertWords } from "../alerts/strings.ts";
import type { ProcessesWords } from "./strings.ts";

/** A kind's icon: the shell has no kind colours for views, so the icon tells the kinds apart. */
export const KIND_ICON: Record<Kind, string> = {
  server: "cog",
  agent: "bot",
  lsp: "file-code",
  plugin: "puzzle",
  terminal: "square-terminal",
  other: "circle",
};

/**
 * The guides as text, each level about a chevron wide, its line under the parent's chevron: a
 * figure space is about as wide as a box-drawing line. A shell-drawn guide would be exact.
 */
const GUIDE_TEXT: Record<Guide, string> = { pipe: " │ ", blank: "   ", tee: " ├ ", elbow: " └ " };

export function guideText(guides: readonly Guide[]): string {
  return guides.map((g) => GUIDE_TEXT[g]).join("");
}

/** What the table does when a row's control is used. */
export interface TableActions {
  toggle(pid: number): void;
  menu(pid: number, at: { anchor: string } | { x: number; y: number }): void;
}

/** What the table is given at each update besides the env. */
export interface TableState {
  rows: readonly TableRow[];
  selected: number | null;
  sort: SortKey;
  ascending: boolean;
  /** The CPU bars' full scale, a percent. */
  cpuScale: number;
  href(pid: number): string;
  /** The table's accessible name. */
  label: string;
}

/** The CPU bars' scale: the busiest row's CPU, rounded up, at least 10%. */
export function cpuScale(rows: readonly TableRow[]): number {
  return niceMax(Math.max(10, ...rows.map((r) => (isGroup(r) ? 0 : r.proc.cpuPercent))));
}

/** What a row says under its name. */
function subtitle(row: Row, w: ProcessesWords): string {
  const p = row.proc;
  if (row.other) return "";
  if (row.context) return w.t("contextRow");
  const parts: string[] = [];
  if (p.kind === "server") parts.push(w.t("itself"));
  else if (p.script) parts.push(p.script);
  if (!p.counted) parts.push(w.t("notCounted"));
  return parts.join(" · ");
}

interface Slot {
  node: ElementNode<"ui-table-row">;
  pid: number;
  name: string;
  update(row: Row, e: PageEnv, s: TableState): MutationRecord[];
}

/** The expander: a chevron for a parent, nothing for a leaf. */
function expander(slot: () => Slot, actions: TableActions, w: ProcessesWords): (state: { row: Row }) => Drawn<{ row: Row }> {
  return ({ row }) => {
    if (!row.parent) return { node: el("ui-stack", { gap: 0 }), update: () => [] };
    const button = el("ui-icon-button", { icon: "chevron-down", label: "", size: "small" }, [], { press: () => { actions.toggle(slot().pid); } });
    const icon = new LiveProp(button, "icon");
    const label = new LiveProp(button, "label");
    return {
      node: button,
      update: (s) => [
        ...icon.set(s.row.expanded ? "chevron-down" : "chevron-right"),
        ...label.set(w.t(s.row.expanded ? "collapse" : "expand", { name: s.row.proc.name })),
      ],
    };
  };
}

function makeSlot(w: ProcessesWords, aw: AlertWords, actions: TableActions, wide: boolean): Slot {
  const self: { slot: Slot | null } = { slot: null };
  const slot = (): Slot => self.slot as Slot;
  const exp = new Holder<{ row: Row }>({ gap: 0 });
  const guides = new LiveText("");
  const name = new LiveText("");
  const link = el("ui-link", { href: "" }, [name.node]);
  const linkHref = new LiveProp(link, "href");
  const nameText = el("ui-text", {}, [link]);
  const nameLook = new LiveProp(nameText, "emphasis");
  const sub = new LiveText("");
  const nameCell = el("ui-row", { gap: 1, align: "center" }, [
    el("ui-text", { emphasis: "low" }, [guides.node]),
    exp.node,
    el("ui-stack", { gap: 0 }, [nameText, el("ui-text", { size: "small", emphasis: "low" }, [sub.node])]),
  ], { contextmenu: ({ x, y }) => { actions.menu(slot().pid, { x, y }); } });
  const cell = (live: LiveText) => {
    const node = el("ui-text", {}, [live.node]);
    return { node, look: new LiveProp(node, "emphasis"), live };
  };
  const pid = cell(new LiveText(""));
  const kindText = new LiveText("");
  const kind = el("ui-badge", { icon: "circle" }, [kindText.node]);
  const kindIcon = new LiveProp(kind, "icon");
  // The other processes have no kind: the badge is not there for them.
  const kindBox = new Holder<boolean>({ gap: 0 });
  const kindPart = (noKind: boolean): Drawn<boolean> => ({ node: noKind ? el("ui-stack", { gap: 0 }) : kind, update: () => [] });
  const cpu = cell(new LiveText(""));
  const bar = el("ui-progress", { label: "", value: 0, max: 100 });
  const barValue = new LiveProp(bar, "value");
  const barMax = new LiveProp(bar, "max");
  const barLabel = new LiveProp(bar, "label");
  const memory = cell(new LiveText(""));
  const uptime = cell(new LiveText(""));
  const dot = el("ui-text", { tone: "success" }, ["●"]);
  const dotTone = new LiveProp(dot, "tone");
  const dotLook = new LiveProp(dot, "emphasis");
  const tip = el("ui-tooltip", { for: dot.id, text: "" });
  const tipText = new LiveProp(tip, "text");
  const more = el("ui-icon-button", { icon: "ellipsis", label: "", size: "small" }, [], { press: () => { actions.menu(slot().pid, { anchor: more.id }); } });
  const moreLabel = new LiveProp(more, "label");
  const cells: ElementNode[] = [
    nameCell,
    pid.node,
    ...(wide ? [kindBox.node] : []),
    el("ui-stack", { gap: 1 }, [cpu.node, bar]),
    memory.node,
    ...(wide ? [uptime.node] : []),
    el("ui-row", { gap: 0 }, [dot, tip]),
    more,
  ];
  const node = el("ui-table-row", {}, cells);
  const s: Slot = {
    node,
    pid: 0,
    name: "",
    update(row, e, st) {
      const p = row.proc;
      const f = e.formats;
      s.pid = p.pid;
      s.name = p.name;
      const look = row.context ? "low" : null;
      const active = isActive(p);
      const over = row.context || row.other ? undefined : alertsOn(e.state.alerts, p.pid)[0];
      const noKind = row.other === true;
      return [
        ...exp.show(row.parent ? "parent" : "leaf", expander(slot, actions, w), { row }),
        ...guides.set(guideText(row.guides)),
        ...name.set(p.name),
        ...linkHref.set(st.href(p.pid)),
        ...nameLook.set(p.pid === st.selected ? "high" : look),
        ...sub.set(subtitle(row, w)),
        ...pid.live.set(String(p.pid)),
        ...pid.look.set(look),
        ...kindBox.show(noKind ? "none" : "kind", () => kindPart(noKind), noKind),
        ...(noKind ? [] : [...kindText.set(e.words.t(`kind.${p.kind}`)), ...kindIcon.set(KIND_ICON[p.kind])]),
        ...cpu.live.set(f.percent(p.cpuPercent)),
        ...cpu.look.set(look),
        ...barValue.set(Math.min(p.cpuPercent, st.cpuScale)),
        ...barMax.set(st.cpuScale),
        ...barLabel.set(w.t("cpuBar", { name: p.name, value: f.percent(p.cpuPercent) })),
        ...memory.live.set(f.bytes(p.rssBytes)),
        ...memory.look.set(row.context ? "low" : "high"),
        ...uptime.live.set(p.startedAt > 0 ? f.duration(e.now - p.startedAt) : ""),
        ...uptime.look.set(look),
        ...dotTone.set(over ? "danger" : active ? "success" : null),
        ...dotLook.set(over || active ? null : "low"),
        ...tipText.set(over ? aw.t(`over.${over.id}`) : w.t(active ? "activeTip" : "idleTip")),
        ...moreLabel.set(w.t("actions", { name: p.name, pid: String(p.pid) })),
      ];
    },
  };
  self.slot = s;
  return s;
}

/** The header row of the other processes: the group's name and the totals under CPU and Memory. */
function makeGroupSlot(w: ProcessesWords, wide: boolean): { node: ElementNode<"ui-table-row">; update(row: GroupRow, e: PageEnv): MutationRecord[] } {
  const title = new LiveText("");
  const note = new LiveText("");
  const cpu = new LiveText("");
  const memory = new LiveText("");
  const blank = () => el("ui-stack", { gap: 0 });
  const node = el("ui-table-row", {}, [
    el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "high" }, [title.node]), el("ui-text", { size: "small", emphasis: "low" }, [note.node])]),
    blank(),
    ...(wide ? [blank()] : []),
    el("ui-text", { emphasis: "high" }, [cpu.node]),
    el("ui-text", { emphasis: "high" }, [memory.node]),
    ...(wide ? [blank()] : []),
    blank(),
    blank(),
  ]);
  return {
    node,
    update: (row, e) => [
      ...title.set(row.count === row.total ? w.t("othersTitle", { count: String(row.total) }) : w.t("othersTitleOf", { matched: String(row.count), total: String(row.total) })),
      ...note.set(row.drawn < row.count ? w.t("othersNoteFirst", { drawn: String(row.drawn) }) : w.t("othersNote")),
      ...cpu.set(e.formats.percent(row.cpuPercent)),
      ...memory.set(e.formats.bytes(row.rssBytes)),
    ],
  };
}

/** The columns' headings; the sorted one is marked with its arrow. */
function columns(w: ProcessesWords, wide: boolean, sort: SortKey, ascending: boolean): { label: string; align?: "start" | "end" }[] {
  const mark = (key: SortKey, label: string) => (key === sort ? w.t(ascending ? "sortedAsc" : "sorted", { column: label }) : label);
  return [
    { label: mark("name", w.t("colName")) },
    { label: mark("pid", w.t("colPid")), align: "end" },
    ...(wide ? [{ label: mark("kind", w.t("colKind")) }] : []),
    { label: mark("cpu", w.t("colCpu")), align: "end" as const },
    { label: mark("memory", w.t("colMemory")), align: "end" as const },
    ...(wide ? [{ label: mark("uptime", w.t("colUptime")), align: "end" as const }] : []),
    { label: w.t("colState") },
    { label: "" },
  ];
}

/** The table, `wide` with the kind and uptime columns. */
export function processTable(w: ProcessesWords, aw: AlertWords, actions: TableActions, wide: boolean): { node: ElementNode<"ui-table">; update(e: PageEnv, s: TableState): MutationRecord[] } {
  const node = el("ui-table", { label: "", columns: [] }, []);
  const cols = new LiveProp(node, "columns");
  const tableLabel = new LiveProp(node, "label");
  // One slot per row, of the kind its row needs: the group header's differs from a process's, so a
  // slot whose kind changed is replaced (only when the group's place moves).
  const slots: { group: boolean; node: ElementNode<"ui-table-row">; update(row: TableRow, e: PageEnv, s: TableState): MutationRecord[] }[] = [];
  const update = (e: PageEnv, s: TableState): MutationRecord[] => {
    const out: MutationRecord[] = [
      ...cols.set(columns(w, wide, s.sort, s.ascending)),
      ...tableLabel.set(s.label),
    ];
    while (slots.length > s.rows.length) {
      slots.pop();
      out.push(remove(node, slots.length));
    }
    s.rows.forEach((row, i) => {
      const group = isGroup(row);
      if (slots[i] && slots[i]?.group !== group) {
        // Everything from here on is replaced, in order.
        for (let at = slots.length; at > i; at -= 1) out.push(remove(node, at - 1));
        slots.splice(i);
      }
      let slot = slots[i];
      if (!slot) {
        if (group) {
          const g = makeGroupSlot(w, wide);
          slot = { group: true, node: g.node, update: (r, env) => (isGroup(r) ? g.update(r, env) : []) };
        } else {
          const p = makeSlot(w, aw, actions, wide);
          slot = { group: false, node: p.node, update: (r, env, st) => (isGroup(r) ? [] : p.update(r, env, st)) };
        }
        slots.push(slot);
        out.push(insert(node, i, slot.node));
      }
      out.push(...slot.update(row, e, s));
    });
    return out;
  };
  return { node, update };
}
