// The Processes page of the Monitor tab (wiki: Monitor plugin › The tab; mockups
// monitor-plugin#processes and #culprit): papote-server and its children as a tree, sorted within
// each parent (memory by default) or flat, a filter box (`pid:17702` too) and kind chips, a menu
// per row and a drawer for the process the address names. A process an active alert names has the
// "over an alert" dot, and a `pid:` filter naming it reads "From the alert at HH:MM" (culprit.html).
//
// The address holds what the person chose, so a link opens the page as it was:
// `/monitor/processes[/<pid>]?filter=pid:17702&kind=lsp&sort=cpu&dir=asc&view=flat` (model.ts).
// Only the collapsed parents are kept in the page, as they mean nothing in another window.
//
// Read-only: there is no Stop anywhere. The row menu offers what a view can do: the details and
// the Memory page. Copy PID, Copy command line and Open the conversation are left out (no
// clipboard for views; who owns a process is not known).

import { el, send, setProp, type MutationRecord } from "@papote/plugin/view";
import { KINDS, type Kind } from "../shared/answers.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../shared/live.ts";
import type { Page, PageEnv } from "../shared/page.ts";
import { hrefTo, isOtherPid, ownQuery, processDrawer } from "./processes/drawer.ts";
import { SORT_KEYS, defaultDirection, kindCounts, othersOf, readQuery, visibleRows, writeQuery, type Query, type Shown, type SortKey, type TableRow } from "./processes/model.ts";
import { processesWords, type ProcessesWords } from "./processes/strings.ts";
import { alertOfFilter } from "./alerts/model.ts";
import { alertWords, type AlertWords } from "./alerts/strings.ts";
import { KIND_ICON, cpuScale, processTable } from "./processes/table.ts";

/** The kinds that have a chip: the server is one process, always there. */
const CHIP_KINDS: readonly Kind[] = KINDS.filter((k) => k !== "server");

/** The PID the address names (`/monitor/processes/17702`), or null. */
export function selectedPid(path: readonly string[]): number | null {
  const first = path[0];
  return first !== undefined && /^\d+$/.test(first) ? Number(first) : null;
}

/** The toolbar: the filter, the kind chips, the order and Tree / Flat. */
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
  const options = SORT_KEYS.map((k) => ({ value: k, label: w.t(`sort.${k}`) }));
  const sort = el("ui-select", { label: w.t("sortBy"), value: q.sort, options }, [], {
    change: ({ value }) => {
      if ((SORT_KEYS as readonly string[]).includes(value)) set({ sort: value as SortKey, dir: defaultDirection(value as SortKey) });
    },
  });
  const sortValue = new LiveProp(sort, "value");
  const dir = el("ui-icon-button", { icon: "arrow-down", label: w.t("descending") }, [], {
    press: () => { const now = readQuery(lastQuery); set({ dir: now.dir === "asc" ? "desc" : "asc" }); },
  });
  const dirIcon = new LiveProp(dir, "icon");
  const dirLabel = new LiveProp(dir, "label");
  const shape = el("ui-segmented", { label: w.t("showAs"), value: q.flat ? "flat" : "tree", options: [{ value: "tree", label: w.t("tree") }, { value: "flat", label: w.t("flat") }] }, [], {
    change: ({ value }) => { set({ flat: value === "flat" }); },
  });
  const shapeValue = new LiveProp(shape, "value");
  const allBox = el("ui-checkbox", { label: w.t("allProcesses"), checked: q.all }, [], {
    change: ({ checked }) => { set({ all: checked }); },
  });
  const allChecked = new LiveProp(allBox, "checked");
  const allTip = el("ui-tooltip", { for: allBox.id, text: w.t("allProcessesTip") });
  const node = el("ui-stack", { gap: 2 }, [
    el("ui-row", { gap: 3, align: "end", justify: "between", wrap: true }, [field, fieldTip, el("ui-row", { gap: 3, align: "end", wrap: true }, [allBox, allTip, sort, dir, shape])]),
    el("ui-row", { gap: 2, align: "center", wrap: true }, [all, ...chips.map((c) => c.node)]),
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
      ...sortValue.set(now.sort),
      ...dirIcon.set(now.dir === "asc" ? "arrow-up" : "arrow-down"),
      ...dirLabel.set(w.t(now.dir === "asc" ? "ascending" : "descending")),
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
            ? w.t("matchedAll", { matched: s.shown.matched, total: s.shown.total, othersMatched: s.shown.group?.count ?? 0, othersTotal: s.shown.group?.total ?? othersOf(s.e.state.processes, true).length })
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
  const wide = env.size !== "compact";
  const collapsed = new Set<number>();
  let lastEnv = env;
  let menuPid: number | null = null;

  const set = (change: Partial<Query>) => {
    const next = { ...readQuery(lastEnv.query), ...change };
    lastEnv.go("processes", lastEnv.path, writeQuery(next), true);
  };
  const redraw = () => { send(...update(lastEnv)); };

  // The row menu, one for the page, opened on the row's ⋯ or by a right-click on its name.
  const menu = el("ui-menu", { open: false, label: w.t("menu") }, [
    el("ui-menu-item", { label: w.t("showDetails") }, [], { select: () => { if (menuPid !== null) lastEnv.go("processes", [String(menuPid)], ownQuery(lastEnv)); } }),
    el("ui-menu-item", { label: w.t("seeOnMemory") }, [], { select: () => { lastEnv.go("memory"); } }),
  ], { close: () => { send(setProp(menu, "open", false)); } });

  const table = processTable(w, aw, {
    toggle: (pid) => {
      if (collapsed.has(pid)) collapsed.delete(pid);
      else collapsed.add(pid);
      redraw();
    },
    menu: (pid, at) => {
      menuPid = pid;
      const records = "anchor" in at
        ? [setProp(menu, "at", null), setProp(menu, "anchor", at.anchor)]
        : [setProp(menu, "anchor", null), setProp(menu, "at", { x: at.x, y: at.y })];
      send(...records, setProp(menu, "open", true));
    },
  }, wide);

  const empty = new Holder<PageEnv>();
  const tableBox = el("ui-stack", { gap: 0 }, [table.node, empty.node, menu]);
  const drawer = new Holder<PageEnv>();
  const tools = toolbar(env, w, set);
  const narrow = new Holder<{ e: PageEnv; shown: Shown }>();
  const footLeft = new LiveText("");
  const footer = el("ui-row", { gap: 3, align: "center", justify: "between", wrap: true }, [
    el("ui-text", { size: "small", emphasis: "low" }, [footLeft.node]),
    el("ui-row", { gap: 3, align: "center" }, [
      el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small", tone: "success" }, ["●"]), el("ui-text", { size: "small", emphasis: "low" }, [w.t("active")])]),
      el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small", emphasis: "low" }, ["●"]), el("ui-text", { size: "small", emphasis: "low" }, [w.t("idle")])]),
      el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small", tone: "danger" }, ["●"]), el("ui-text", { size: "small", emphasis: "low" }, [aw.t("overAlert")])]),
    ]),
  ]);

  // The table across the page, or beside the drawer (5 of 7 columns: the mockup's 22rem drawer at
  // 1280 px); the grid stacks them in a narrow box. The table never moves (a node cannot be
  // placed twice): only its cell's span changes, and the drawer's cell is empty when closed.
  const tableCell = el("ui-grid-cell", { columns: 7 }, [tableBox]);
  const tableSpan = new LiveProp(tableCell, "columns");
  const layout = el("ui-grid", { columns: 7, gap: 3 }, [tableCell, el("ui-grid-cell", { columns: 2 }, [drawer.node])]);

  const node = el("ui-stack", { gap: 3 }, [tools.node, narrow.node, layout, footer]);

  function update(e: PageEnv): MutationRecord[] {
    lastEnv = e;
    const q = readQuery(e.query);
    const procs = e.state.processes?.processes ?? [];
    const shown = visibleRows(procs, q, collapsed, othersOf(e.state.processes, q.all), e.state.processes?.othersTotal);
    const rows: TableRow[] = [...shown.rows, ...(shown.group ? [shown.group, ...shown.others] : [])];
    const pid = selectedPid(e.path);
    const narrowing = q.filter.trim() !== "" || q.kind !== null;
    const out: MutationRecord[] = [
      ...tools.update(e),
      ...narrow.show(narrowing ? "on" : "off", narrowing ? narrowed(w, aw, () => { set({ filter: "", kind: null }); }) : () => ({ node: el("ui-stack", { gap: 0 }), update: () => [] }), { e, shown }),
      ...tableSpan.set(pid !== null ? 5 : 7),
      ...(pid !== null
        ? drawer.show(`${String(pid)}${isOtherPid(e, pid) ? ":other" : ""}`, (s) => processDrawer(pid, s, w, aw, { close: () => { lastEnv.go("processes", [], ownQuery(lastEnv)); }, redraw }, isOtherPid(s, pid)), e)
        : drawer.show("closed", () => ({ node: el("ui-stack", { gap: 0 }), update: () => [] }), e)),
    ];
    out.push(
      ...table.update(e, {
        rows,
        selected: pid,
        sort: q.sort,
        ascending: q.dir === "asc",
        cpuScale: cpuScale(rows),
        href: (p) => hrefTo(e, p),
        label: w.t(q.all ? (narrowing ? "tableAllFiltered" : "tableAll") : narrowing ? "tableFiltered" : "table"),
      }),
      ...empty.show(emptyKey(e, shown), () => emptyPart(e, shown, w), e),
      ...footLeft.set(footerText(e, q, shown, w)),
    );
    return out;
  }
  return { node, update };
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
