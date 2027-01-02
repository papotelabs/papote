// The Processes page of the Monitor tab (wiki: Monitor plugin › The tab; mockups
// monitor-plugin#processes and #culprit): papote-server and its children as a tree, sorted within
// each parent (memory by default) or flat, a filter box (`pid:17702` too) and kind chips, a menu
// per row and a drawer for the process the address names. A process an active alert names has the
// "over an alert" dot, and a `pid:` filter naming it reads "From the alert at HH:MM" (culprit.html).
//
// The address holds what the person chose, so a link opens the page as it was:
// `/monitor/processes[/<pid>]?filter=pid:17702&kind=lsp&sort=cpu&dir=asc&view=flat` (model.ts).
// Only the collapsed parents are not in it, as they mean nothing in another window: they are kept
// past a page change and a restart (shared/kept.ts).
//
// Read-only: there is no Stop anywhere. The row menu offers what a view can do: the details, the
// conversation that owns the process (processes/owner.ts) and the Memory page. Copy PID and Copy
// command line are in the drawer.

import { el, send, setProp, type MutationRecord } from "@papote/plugin/view";
import { KINDS, type Kind } from "../shared/answers.ts";
import { MAX_COLLAPSED, keptCollapsed } from "../shared/kept.ts";
import { conversationOf } from "../shared/owner.ts";
import { ownerCell } from "./processes/owner.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../shared/live.ts";
import type { Page, PageEnv } from "../shared/page.ts";
import { hrefTo, isOtherPid, ownQuery, processDrawer } from "./processes/drawer.ts";
import { defaultDirection, allOthers, kindCounts, othersOf, readQuery, visibleRows, writeQuery, type Query, type Shown, type TableRow } from "./processes/model.ts";
import { processesWords, type ProcessesWords } from "./processes/strings.ts";
import { alertOfFilter } from "./alerts/model.ts";
import { alertWords, type AlertWords } from "./alerts/strings.ts";
import { KIND_ICON, processTable } from "./processes/table.ts";

/** The kinds that have a chip: the server is one process, always there. */
const CHIP_KINDS: readonly Kind[] = KINDS.filter((k) => k !== "server");

/** The PID the address names (`/monitor/processes/17702`), or null. */
export function selectedPid(path: readonly string[]): number | null {
  const first = path[0];
  return first !== undefined && /^\d+$/.test(first) ? Number(first) : null;
}

/** The page's toolbar: the filter, the kind chips, All processes and Tree / Flat. */
function toolbar(env: PageEnv, w: ProcessesWords, set: (change: Partial<Query>) => void): Drawn<PageEnv> {
  const q = readQuery(env.query);
  const field = el("ui-text-field", { label: w.t("filter"), labelHidden: true, placeholder: w.t("filterPlaceholder"), value: q.filter, search: true }, [], {
    input: ({ value }) => { set({ filter: value }); },
  });
  const fieldValue = new LiveProp(field, "value");
  const fieldTip = el("ui-tooltip", { for: field.id, text: w.t("filterTip") });
  const all = el("ui-chip", { label: "", selected: q.kind === null }, [], { press: () => { set({ kind: null }); } });
  const allLabel = new LiveProp(all, "label");
  const allSelected = new LiveProp(all, "selected");
  let lastQuery: Readonly<Record<string, string>> = env.query;
  const chips = CHIP_KINDS.map((kind) => {
    const node = el("ui-chip", { label: "", icon: KIND_ICON[kind], selected: q.kind === kind }, [], {
      press: () => { set({ kind: readQuery(lastQuery).kind === kind ? null : kind }); },
    });
    return { kind, node, label: new LiveProp(node, "label"), selected: new LiveProp(node, "selected"), disabled: new LiveProp(node, "disabled") };
  });
  const shape = el("ui-segmented", { label: w.t("showAs"), value: q.flat ? "flat" : "tree", options: [{ value: "tree", label: w.t("tree") }, { value: "flat", label: w.t("flat") }] }, [], {
    change: ({ value }) => { set({ flat: value === "flat" }); },
  });
  const shapeValue = new LiveProp(shape, "value");
  const allBox = el("ui-checkbox", { label: w.t("allProcesses"), checked: q.all }, [], {
    change: ({ checked }) => { set({ all: checked }); },
  });
  const allChecked = new LiveProp(allBox, "checked");
  const allTip = el("ui-tooltip", { for: allBox.id, text: w.t("allProcessesTip") });
  // The page's own toolbar, under the tabs; the tooltips beside it, as they draw nothing in a row.
  const node = el("ui-stack", { gap: 0 }, [
    el("ui-page-toolbar", { label: w.t("tools") }, [field, all, ...chips.map((c) => c.node), allBox, shape]),
    fieldTip,
    allTip,
  ]);
  const update = (e: PageEnv): MutationRecord[] => {
    lastQuery = e.query;
    const now = readQuery(e.query);
    const counts = kindCounts(e.state.processes?.processes ?? []);
    const total = e.state.processes?.processes.length ?? 0;
    return [
      ...fieldValue.set(now.filter),
      ...allChecked.set(now.all),
      ...allLabel.set(w.t("all", { count: total })),
      ...allSelected.set(now.kind === null),
      ...chips.flatMap((c) => [
        ...c.label.set(w.t(`chip.${c.kind}`, { count: counts[c.kind] })),
        ...c.selected.set(now.kind === c.kind),
        ...c.disabled.set(counts[c.kind] === 0 && now.kind !== c.kind),
      ]),
      ...shapeValue.set(now.flat ? "flat" : "tree"),
    ];
  };
  return { node, update };
}

/** The line under the toolbar while a filter or a kind narrows the list: the count and Show all. */
function narrowed(w: ProcessesWords, aw: AlertWords, clear: () => void): (state: { e: PageEnv; shown: Shown }) => Drawn<{ e: PageEnv; shown: Shown }> {
  return () => {
    const from = new LiveText("");
    const fromBadge = el("ui-badge", { tone: "warning", icon: "triangle-alert" }, [from.node]);
    const fromBox = new Holder<string>();
    const count = new LiveText("");
    const buttonText = new LiveText("");
    const button = el("ui-button", { size: "small", emphasis: "low" }, [buttonText.node], { press: clear });
    const node = el("ui-row", { gap: 3, align: "center", justify: "between", wrap: true }, [
      el("ui-row", { gap: 2, align: "center", wrap: true }, [fromBox.node, el("ui-text", { size: "small", emphasis: "low" }, [count.node])]),
      button,
    ]);
    return {
      node,
      update: (s) => {
        const alert = alertOfFilter(s.e.state.alerts, readQuery(s.e.query).filter);
        const text = alert ? aw.t("fromAlert", { time: s.e.formats.time(alert.since) }) : "";
        return [
          ...fromBox.show(text === "" ? "off" : "on", (t) => ({ node: t === "" ? el("ui-stack", { gap: 0 }) : fromBadge, update: () => [] }), text),
          ...from.set(text),
          ...count.set(readQuery(s.e.query).all
            ? w.t("matchedAll", { matched: s.shown.matched, total: s.shown.total, othersMatched: s.shown.group?.count ?? 0, othersTotal: s.shown.group?.total ?? allOthers(s.e.state.processes).length })
            : w.t("matched", { matched: s.shown.matched, total: s.shown.total })),
          ...buttonText.set(w.t("showAll", { count: s.shown.total })),
        ];
      },
    };
  };
}

function build(env: PageEnv): Drawn<PageEnv> {
  const w = processesWords(env.formats.locale);
  const aw = alertWords(env.formats.locale);
  const collapsed = new Set<number>(keptCollapsed.get());
  let lastEnv = env;
  let menuPid: number | null = null;

  const set = (change: Partial<Query>) => {
    const next = { ...readQuery(lastEnv.query), ...change };
    lastEnv.go("processes", lastEnv.path, writeQuery(next), true);
  };
  const redraw = () => { send(...update(lastEnv)); };

  // The row menu, one for the page, opened on the row's ⋯, by a right-click on the row or by the Menu key.
  // Open the conversation: offered for a process a conversation of this workspace owns, opened
  // beside the page (`?c=`); a conversation of another workspace opens from the row's link.
  const openConversation = el("ui-menu-item", { label: w.t("openConversation"), disabled: true }, [], {
    select: () => {
      const c = menuConversation(lastEnv, menuPid);
      if (c !== null) lastEnv.go("processes", lastEnv.path, { ...ownQuery(lastEnv), c });
    },
  });
  const menu = el("ui-menu", { open: false, label: w.t("menu") }, [
    el("ui-menu-item", { label: w.t("showDetails") }, [], { select: () => { if (menuPid !== null) lastEnv.go("processes", [String(menuPid)], ownQuery(lastEnv)); } }),
    openConversation,
    el("ui-menu-item", { label: w.t("seeOnMemory") }, [], { select: () => { lastEnv.go("memory"); } }),
  ], { close: () => { send(setProp(menu, "open", false)); } });

  const table = processTable(w, aw, {
    toggle: (pid) => {
      if (collapsed.has(pid)) collapsed.delete(pid);
      else collapsed.add(pid);
      // Kept (shared/kept.ts): the last ones collapsed, at most MAX_COLLAPSED.
      keptCollapsed.set([...collapsed].slice(-MAX_COLLAPSED));
      redraw();
    },
    // A new column sorts in its own first direction (names A to Z, numbers largest first); the same column flips.
    sort: (key) => {
      const now = readQuery(lastEnv.query);
      set(now.sort === key ? { dir: now.dir === "asc" ? "desc" : "asc" } : { sort: key, dir: defaultDirection(key) });
    },
    menu: (pid, at) => {
      menuPid = pid;
      const records = "anchor" in at
        ? [setProp(menu, "at", null), setProp(menu, "anchor", at.anchor)]
        : [setProp(menu, "anchor", null), setProp(menu, "at", { x: at.x, y: at.y })];
      send(...records, setProp(openConversation, "disabled", menuConversation(lastEnv, pid) === null), setProp(menu, "open", true));
    },
  });

  const empty = new Holder<PageEnv>();
  const tableBox = el("ui-stack", { gap: 0 }, [table.node, empty.node, menu]);
  const drawer = new Holder<PageEnv>();
  const tools = toolbar(env, w, set);
  const narrow = new Holder<{ e: PageEnv; shown: Shown }>();
  const footLeft = new LiveText("");
  const footer = el("ui-row", { gap: 3, align: "center", justify: "between", wrap: true }, [
    el("ui-text", { size: "small", emphasis: "low" }, [footLeft.node]),
    el("ui-row", { gap: 3, align: "center" }, [
      el("ui-row", { gap: 1, align: "center" }, [el("ui-status-dot", { label: w.t("active"), tone: "success" }), el("ui-text", { size: "small", emphasis: "low" }, [w.t("active")])]),
      el("ui-row", { gap: 1, align: "center" }, [el("ui-status-dot", { label: w.t("idle"), tone: "neutral" }), el("ui-text", { size: "small", emphasis: "low" }, [w.t("idle")])]),
      el("ui-row", { gap: 1, align: "center" }, [el("ui-status-dot", { label: aw.t("overAlert"), tone: "danger" }), el("ui-text", { size: "small", emphasis: "low" }, [aw.t("overAlert")])]),
    ]),
  ]);

  // The table across the page, or beside the drawer (5 of 7 columns: the mockup's 22rem drawer at
  // 1280 px); the grid stacks them in a narrow box. The table never moves (a node cannot be
  // placed twice): only its cell's span changes, and the drawer's cell is empty when closed.
  const tableCell = el("ui-grid-cell", { columns: 7 }, [tableBox]);
  const tableSpan = new LiveProp(tableCell, "columns");
  const layout = el("ui-grid", { columns: 7, gap: 3 }, [tableCell, el("ui-grid-cell", { columns: 2 }, [drawer.node])]);

  const node = el("ui-stack", { gap: 3 }, [tools.node, narrow.node, layout, footer]);

  /** The drawer of process `pid`, keyed by whether it is another computer process; closed when none is selected. */
  function drawerFor(pid: number | null, e: PageEnv): MutationRecord[] {
    if (pid === null) return drawer.show("closed", blank, e);
    const key = isOtherPid(e, pid) ? `${String(pid)}:other` : String(pid);
    const close = () => { lastEnv.go("processes", [], ownQuery(lastEnv)); };
    return drawer.show(key, (s) => processDrawer(pid, s, w, aw, { close, redraw }, isOtherPid(s, pid)), e);
  }

  function update(e: PageEnv): MutationRecord[] {
    lastEnv = e;
    const q = readQuery(e.query);
    const procs = e.state.processes?.processes ?? [];
    const shown = visibleRows(procs, q, collapsed, othersOf(e.state.processes, q), e.state.processes?.othersTotal);
    const rows: TableRow[] = [...shown.rows, ...(shown.group ? [shown.group, ...shown.others] : [])];
    const pid = selectedPid(e.path);
    const narrowing = q.filter.trim() !== "" || q.kind !== null;
    const drawerRecords = drawerFor(pid, e);
    const out: MutationRecord[] = [
      ...tools.update(e),
      ...narrow.show(narrowing ? "on" : "off", narrowing ? narrowed(w, aw, () => { set({ filter: "", kind: null }); }) : blank, { e, shown }),
      ...tableSpan.set(pid === null ? 7 : 5),
      ...drawerRecords,
    ];
    out.push(
      ...table.update(e, {
        rows,
        selected: pid,
        sort: q.sort,
        ascending: q.dir === "asc",
        href: (p) => hrefTo(e, p),
        owner: (p) => ownerCell(e, p),
        label: w.t(tableLabelKey(q.all, narrowing)),
      }),
      ...empty.show(emptyKey(e, shown), () => emptyPart(e, shown, w), e),
      ...footLeft.set(footerText(e, q, shown, w)),
    );
    return out;
  }
  return { node, update };
}

/** The conversation of this workspace that owns process `pid`, for the row menu; null for none. */
export function menuConversation(e: PageEnv, pid: number | null): string | null {
  const p = (e.state.processes?.processes ?? []).find((q) => q.pid === pid);
  const c = conversationOf(p?.owner);
  const mine = e.state.processes?.workspace ?? null;
  return c !== null && mine !== null && c.workspace === mine ? c.id : null;
}

function blank<S>(): Drawn<S> {
  return { node: el("ui-stack", { gap: 0 }), update: () => [] };
}

function tableLabelKey(all: boolean, narrowing: boolean): "tableAllFiltered" | "tableAll" | "tableFiltered" | "table" {
  if (all) return narrowing ? "tableAllFiltered" : "tableAll";
  return narrowing ? "tableFiltered" : "table";
}

function emptyKey(e: PageEnv, shown: Shown): string {
  if (shown.rows.length > 0 || shown.group !== null) return "rows";
  return e.state.processes === null || e.state.processes.processes.length === 0 ? "none" : "nomatch";
}

/** Under an empty table: why it is empty. */
function emptyPart(e: PageEnv, shown: Shown, w: ProcessesWords): Drawn<PageEnv> {
  const key = emptyKey(e, shown);
  if (key === "rows") return { node: el("ui-stack", { gap: 0 }), update: () => [] };
  if (key === "none") return { node: el("ui-text", { size: "small", emphasis: "low" }, [e.state.processes ? w.t("noProcesses") : ""]), update: () => [] };
  return { node: el("ui-empty", { title: w.t("noMatch"), text: w.t("noMatchText"), icon: "funnel" }), update: () => [] };
}

function footerText(e: PageEnv, q: Query, shown: Shown, w: ProcessesWords): string {
  if (!e.state.processes) return "";
  const count = w.plural("footer", shown.total);
  const sort = w.t(`sort.${q.sort}`);
  const text = w.t(q.flat ? "footerFlat" : "footerTree", { count, sort });
  // Papote's number first, then the others', named as not Papote's.
  const others = q.all && e.state.processes.others ? ` · ${w.plural("others", e.state.processes.others.length)}` : "";
  return text + others;
}

export const processesPage: Page = { sources: ["alerts"], build };
