// The Processes table (mockup monitor-plugin#processes, `.ptable`): one row per process drawn, on
// one line: its name (the table draws its tree guides and chevron from the row's depth, before the
// link), its owner (owner.ts) and what it runs, PID, kind, CPU, memory, uptime, state (active,
// idle, or over an alert: the culprit an active alert names) and its ⋯ menu, which a right-click
// on the row or the Menu key opens too. The rows are a pool: each poll fills them in place, rows
// are added or removed at the end only when their number changes, so the focus stays on the
// button pressed.

import { el, insert, remove, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { AlertId, Kind, Proc } from "../../shared/answers.ts";
import { clip } from "../../shared/format.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import { isActive, isGroup, type GroupRow, type Row, type SortKey, type TableRow } from "./model.ts";
import { ownerKey, ownerNode, type OwnerCell } from "./owner.ts";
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

/** The status dot of a process: over an alert, active or idle. */
export function dotOf(p: Proc | null, over: { id: AlertId } | undefined, w: ProcessesWords, aw: AlertWords): { tone: "danger" | "success" | "neutral"; label: string } {
  if (over) return { tone: "danger", label: aw.t(`over.${over.id}`) };
  const active = p !== null && isActive(p);
  return { tone: active ? "success" : "neutral", label: w.t(active ? "activeTip" : "idleTip") };
}

/** What the table does when a row's control is used. */
export interface TableActions {
  /** A tree row's chevron (the table draws it and the guides) was pressed. */
  toggle(pid: number): void;
  /** A sortable heading was pressed. */
  sort(key: SortKey): void;
  menu(pid: number, at: { anchor: string } | { x: number; y: number }): void;
}

/** What the table is given at each update besides the env. */
export interface TableState {
  rows: readonly TableRow[];
  selected: number | null;
  sort: SortKey;
  ascending: boolean;
  href(pid: number): string;
  /** What a row says of its process's owner; null for none. */
  owner(p: Proc): OwnerCell | null;
  /** The table's accessible name. */
  label: string;
}

/** What a row says of itself, beside its owner. */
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

function makeSlot(w: ProcessesWords, aw: AlertWords, actions: TableActions): Slot {
  const self: { slot: Slot | null } = { slot: null };
  const slot = (): Slot => self.slot as Slot;
  const name = new LiveText("");
  // The first cell is the link itself: the table draws the tree's guides and chevron before the
  // cell, and only an inline cell stays on their line (a stack, a row or a text is a block, and
  // went under them, unindented). A parent kept for context is the quiet link. `truncate`: one
  // line, so a squeezed column never breaks a name ("papote-server") in the middle.
  const link = el("ui-link", { href: "", truncate: true }, [name.node]);
  const linkHref = new LiveProp(link, "href");
  const nameLook = new LiveProp(link, "emphasis");
  const sub = new LiveText("");
  // Its own cell, on the same line: the owner first (a conversation's title is a link), then what the row says of itself.
  const owner = new Holder<OwnerCell | null>({ gap: 0 });
  const ownerCell = el("ui-row", { gap: 1, align: "center" }, [owner.node, el("ui-text", { size: "small", emphasis: "low", truncate: true }, [sub.node])]);
  // `truncate` is a text's one line: a figure never wraps, and its column is as wide as it.
  const cell = (live: LiveText) => {
    const node = el("ui-text", { truncate: true }, [live.node]);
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
  const memory = cell(new LiveText(""));
  const uptime = cell(new LiveText(""));
  const dot = el("ui-status-dot", { label: "", tone: "success" });
  const dotTone = new LiveProp(dot, "tone");
  const dotLabel = new LiveProp(dot, "label");
  const more = el("ui-icon-button", { icon: "ellipsis", label: "", size: "small" }, [], { press: () => { actions.menu(slot().pid, { anchor: more.id }); } });
  const moreLabel = new LiveProp(more, "label");
  const cells: ElementNode[] = [link, ownerCell, pid.node, kindBox.node, cpu.node, memory.node, uptime.node, el("ui-row", { gap: 0 }, [dot]), more];
  const node = el("ui-table-row", {}, cells);
  const rowKey = new LiveProp(node, "key");
  const rowDepth = new LiveProp(node, "depth");
  const rowExpandable = new LiveProp(node, "expandable");
  const rowExpanded = new LiveProp(node, "expanded");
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
      const over = row.context || row.other ? undefined : alertsOn(e.state.alerts, p.pid)[0];
      const status = dotOf(p, over, w, aw);
      const noKind = row.other === true;
      const ownedBy = row.other || row.context ? null : st.owner(p);
      return [
        ...owner.show(ownerKey(ownedBy), (c) => ({ node: ownerNode(c && { ...c, text: clip(c.text) }), update: () => [] }), ownedBy),
        ...rowKey.set(String(p.pid)),
        ...rowDepth.set(row.depth),
        ...rowExpandable.set(row.parent),
        ...rowExpanded.set(row.parent ? row.expanded : null),
        ...name.set(p.name),
        ...linkHref.set(st.href(p.pid)),
        ...nameLook.set(look),
        ...sub.set(clip(subtitle(row, w))),
        ...pid.live.set(String(p.pid)),
        ...pid.look.set(look),
        ...kindBox.show(noKind ? "none" : "kind", () => kindPart(noKind), noKind),
        ...(noKind ? [] : [...kindText.set(e.words.t(`kind.${p.kind}`)), ...kindIcon.set(KIND_ICON[p.kind])]),
        ...cpu.live.set(f.percent(p.cpuPercent)),
        ...cpu.look.set(look),
        ...memory.live.set(f.bytes(p.rssBytes)),
        ...memory.look.set(row.context ? "low" : "high"),
        ...uptime.live.set(p.startedAt > 0 ? f.duration(e.now - p.startedAt) : ""),
        ...uptime.look.set(look),
        ...dotTone.set(status.tone),
        ...dotLabel.set(status.label),
        ...moreLabel.set(w.t("actions", { name: p.name, pid: String(p.pid) })),
      ];
    },
  };
  self.slot = s;
  return s;
}

/** The header row of the other processes: the group's name and the totals under CPU and Memory. */
function makeGroupSlot(w: ProcessesWords): { node: ElementNode<"ui-table-row">; update(row: GroupRow, e: PageEnv): MutationRecord[] } {
  const title = new LiveText("");
  const note = new LiveText("");
  const cpu = new LiveText("");
  const memory = new LiveText("");
  const blank = () => el("ui-stack", { gap: 0 });
  const node = el("ui-table-row", { kind: "group" }, [
    el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "high" }, [title.node]), el("ui-text", { size: "small", emphasis: "low" }, [note.node])]),
    blank(),
    blank(),
    blank(),
    el("ui-text", { emphasis: "high", truncate: true }, [cpu.node]),
    el("ui-text", { emphasis: "high", truncate: true }, [memory.node]),
    blank(),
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

/**
 * The columns, in order: the sortable ones carry their sort key, the others their heading, if any.
 * Owner, kind and uptime hide in a narrow table, so each row stays on one line; the owner is still
 * the drawer's "Started by" (the process's own page) and the row menu's Open the conversation.
 */
const COLUMNS: readonly { key: SortKey | null; label?: "colOwner" | "colState"; align?: "end"; hideBelow?: "regular" }[] = [
  { key: "name" },
  { key: null, label: "colOwner", hideBelow: "regular" },
  { key: "pid", align: "end" },
  { key: "kind", hideBelow: "regular" },
  { key: "cpu", align: "end" },
  { key: "memory", align: "end" },
  { key: "uptime", align: "end", hideBelow: "regular" },
  { key: null, label: "colState" },
  { key: null },
];

const HEADINGS: Record<SortKey, "colName" | "colPid" | "colKind" | "colCpu" | "colMemory" | "colUptime"> = {
  name: "colName", pid: "colPid", kind: "colKind", cpu: "colCpu", memory: "colMemory", uptime: "colUptime",
};

/** The columns' headings, the sortable ones as buttons; the sort in force is the table's `sort`. */
function columns(w: ProcessesWords): { label: string; align?: "end"; sortable?: boolean; hideBelow?: "regular" }[] {
  return COLUMNS.map((c) => {
    const heading = c.key !== null ? HEADINGS[c.key] : c.label;
    return {
      label: heading ? w.t(heading) : "",
      ...(c.align ? { align: c.align } : {}),
      ...(c.key !== null ? { sortable: true } : {}),
      ...(c.hideBelow ? { hideBelow: c.hideBelow } : {}),
    };
  });
}

/** The table: owner, kind and uptime hide when it is narrow. */
export function processTable(w: ProcessesWords, aw: AlertWords, actions: TableActions): { node: ElementNode<"ui-table">; update(e: PageEnv, s: TableState): MutationRecord[] } {
  const node = el("ui-table", { label: "", columns: columns(w) }, [], {
    sort: ({ column }) => { const key = COLUMNS[column]?.key; if (key) actions.sort(key); },
    toggle: ({ key }) => { actions.toggle(Number(key)); },
    // A right-click on a row, or the Menu key on it: the row's menu, where the pointer or the row is.
    rowcontextmenu: ({ key, x, y }) => { actions.menu(Number(key), { x, y }); },
  });
  const sortProp = new LiveProp(node, "sort");
  const tableLabel = new LiveProp(node, "label");
  // One slot per row, of the kind its row needs: the group header's differs from a process's, so a
  // slot whose kind changed is replaced (only when the group's place moves).
  const slots: { group: boolean; node: ElementNode<"ui-table-row">; update(row: TableRow, e: PageEnv, s: TableState): MutationRecord[] }[] = [];
  const update = (e: PageEnv, s: TableState): MutationRecord[] => {
    const out: MutationRecord[] = [
      ...sortProp.set({ column: COLUMNS.findIndex((c) => c.key === s.sort), dir: s.ascending ? "asc" : "desc" }),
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
          const g = makeGroupSlot(w);
          slot = { group: true, node: g.node, update: (r, env) => (isGroup(r) ? g.update(r, env) : []) };
        } else {
          const p = makeSlot(w, aw, actions);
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
