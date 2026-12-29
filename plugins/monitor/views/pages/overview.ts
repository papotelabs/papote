// The Overview page of the Monitor tab (wiki: Monitor plugin › The tab; mockup
// monitor-plugin#overview): the CPU, memory and disk tiles, the processes holding the most
// memory beside the day's alert events, and the note on what is counted. Each tile's state and
// footer follow `alerts` (overview/tiles.ts); the Events card lists its events (overview/events.ts).

import { el, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Proc } from "../shared/answers.ts";
import { clip } from "../shared/format.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../shared/live.ts";
import type { Page, PageEnv } from "../shared/page.ts";
import { alertWords } from "./alerts/strings.ts";
import { eventsCard } from "./overview/events.ts";
import { cpuTile, diskTile, memoryTile } from "./overview/tiles.ts";
import { overviewWords, type OverviewWords } from "./overview/strings.ts";

/** How many processes "Top by memory" lists. */
export const TOP = 7;

/** The `TOP` processes holding the most memory, largest first. */
export function topByMemory(processes: readonly Proc[], top = TOP): Proc[] {
  return [...processes].sort((a, b) => b.rssBytes - a.rssBytes || a.pid - b.pid).slice(0, top);
}

/** What a row says under the process's name: what it runs, or the server's "itself". */
function subtitle(p: Proc, env: PageEnv, w: OverviewWords): string {
  if (p.kind === "server") return w.t("itself");
  const kind = env.words.t(`kind.${p.kind}`);
  if (!p.counted) return w.t("notCounted", { kind });
  return p.script ?? (env.size === "compact" ? kind : "");
}

interface Row {
  name: LiveText;
  sub: LiveText;
  kind: LiveText | null;
  bar: LiveProp<"ui-progress", "value">;
  barMax: LiveProp<"ui-progress", "max">;
  barLabel: LiveProp<"ui-progress", "label">;
  size: LiveText;
}

/** The table of the top processes, `count` rows; at compact width the kind moves beside the name. */
function topTable(count: number, env: PageEnv, w: OverviewWords): Drawn<PageEnv> {
  if (count === 0) return { node: el("ui-text", { size: "small", emphasis: "low" }, [w.t("noProcesses")]), update: () => [] };
  const wide = env.size !== "compact";
  const rows: Row[] = [];
  const nodes: ElementNode[] = [];
  for (let i = 0; i < count; i += 1) {
    const bar = el("ui-progress", { label: "", value: 0, max: 1 });
    const row: Row = {
      name: new LiveText(""),
      sub: new LiveText(""),
      kind: wide ? new LiveText("") : null,
      bar: new LiveProp(bar, "value"),
      barMax: new LiveProp(bar, "max"),
      barLabel: new LiveProp(bar, "label"),
      size: new LiveText(""),
    };
    rows.push(row);
    const cells: ElementNode[] = [
      // One line a row: the name, then what it runs, small; a figure never wraps (`truncate` is a text's one line).
      el("ui-row", { gap: 2, align: "center" }, [el("ui-text", { truncate: true }, [row.name.node]), el("ui-text", { size: "small", emphasis: "low", truncate: true }, [row.sub.node])]),
      ...(row.kind ? [el("ui-text", { size: "small", truncate: true }, [row.kind.node])] : []),
      bar,
      el("ui-text", { truncate: true }, [row.size.node]),
    ];
    nodes.push(el("ui-table-row", {}, cells));
  }
  const columns = [
    { label: w.t("colProcess") },
    ...(wide ? [{ label: w.t("colKind") }] : []),
    { label: w.t("colShare") },
    { label: w.t("colMemory"), align: "end" as const },
  ];
  const node = el("ui-table", { label: w.t("topTable"), columns }, nodes);
  const update = (e: PageEnv): MutationRecord[] => {
    const top = topByMemory(e.state.processes?.processes ?? []);
    const largest = top[0]?.rssBytes ?? 1;
    const out: MutationRecord[] = [];
    rows.forEach((row, i) => {
      const p = top[i];
      if (!p) return;
      const name = p.name;
      out.push(
        ...row.name.set(name),
        ...row.sub.set(clip(subtitle(p, e, w))),
        ...(row.kind ? row.kind.set(e.words.t(`kind.${p.kind}`)) : []),
        ...row.bar.set(p.rssBytes),
        ...row.barMax.set(Math.max(largest, 1)),
        ...row.barLabel.set(w.t("shareOf", { name, share: e.formats.percent((p.rssBytes / Math.max(largest, 1)) * 100) })),
        ...row.size.set(e.formats.bytes(p.rssBytes)),
      );
    });
    return out;
  };
  return { node, update };
}

function build(env: PageEnv): Drawn<PageEnv> {
  const w = overviewWords(env.formats.locale);
  const aw = alertWords(env.formats.locale);
  const tiles = [cpuTile(env, w, aw), memoryTile(env, w, aw), diskTile(env, w, aw)];
  const events = eventsCard(w, aw);
  const table = new Holder<PageEnv>();
  const allText = new LiveText("");
  const allLink = el("ui-link", { href: env.href("processes") }, [allText.node]);
  const allHref = new LiveProp(allLink, "href");
  const note = new LiveText("");
  const top = el("ui-card", { title: w.t("top"), level: 3 }, [el("ui-card-actions", {}, [allLink]), table.node]);
  const node = el("ui-stack", { gap: 3 }, [
    el("ui-grid", { columns: 3, gap: 3, label: w.t("tiles") }, tiles.map((t) => t.node)),
    // Side by side, folded to one column at compact width by the grid itself.
    el("ui-grid", { columns: 2, gap: 3 }, [top, events.node]),
    el("ui-text", { size: "small", emphasis: "low" }, [note.node]),
  ]);
  const update = (e: PageEnv): MutationRecord[] => {
    const p = e.state.processes;
    const rows = Math.min(TOP, p?.processes.length ?? 0);
    return [
      ...tiles.flatMap((t) => t.update(e)),
      ...events.update(e),
      ...table.show(String(rows), (s) => topTable(rows, s, w), e),
      ...allText.set(p ? w.plural("allProcesses", p.processes.length) : ""),
      ...allHref.set(e.href("processes")),
      ...note.set(w.t("note", { cores: p && p.machine.cpus > 0 ? w.plural("cores", p.machine.cpus) : "…" })),
    ];
  };
  return { node, update };
}

export const overviewPage: Page = { sources: ["history", "disk", "alerts"], build };
