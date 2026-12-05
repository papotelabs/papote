// "Top consumers" (mockup monitor-plugin#memory, the second card): the processes by memory now,
// each a link to its row in Processes (`/monitor/processes/<pid>`), its change over the range, an
// "N more" row for the rest, then the computer's memory and Papote's share of it.
//
// The mockup's colour mark per row is left out (no component draws a small patch of colour: see
// byKind.ts); the kind is said under the name instead. The mockup's in-use and free memory and the commit (virtual) size are left out: the backend's
// `machine` gives the total only.

import { el, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Proc } from "../../shared/answers.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import { span } from "../../shared/series.ts";
import type { Changes } from "./changes.ts";
import { changeOf, consumers, shareOf, type Change } from "./model.ts";
import type { MemoryWords } from "./strings.ts";

/** A growth over the range drawn in the danger tone, as the mockup marks rust-analyzer's. */
const GROWTH_BYTES = 250 * 1024 ** 2;

/** What a row says under the process's name. */
function subtitle(p: Proc, env: PageEnv, w: MemoryWords): string {
  if (p.kind === "server") return w.t("itself");
  const kind = env.words.t(`kind.${p.kind}`);
  if (!p.counted) return w.t("notCounted", { kind });
  return p.script ? `${kind} · ${p.script}` : kind;
}

function changeText(c: Change, env: PageEnv, w: MemoryWords): string {
  if (c === null) return "";
  if (c.kind === "new") return w.t("isNew");
  return c.bytes === 0 ? w.t("noChange") : env.formats.bytesChange(c.bytes);
}

interface Row {
  link: LiveProp<"ui-link", "href">;
  name: LiveText;
  sub: LiveText;
  change: LiveText;
  changeTone: LiveProp<"ui-text", "tone">;
  size: LiveText;
}

/** The list: `count` named rows, then the summary row when `rest`. */
function list(count: number, rest: boolean, env: PageEnv, w: MemoryWords, changes: Changes): Drawn<PageEnv> {
  if (count === 0 && !rest) return { node: el("ui-text", { size: "small", emphasis: "low" }, [w.t("noProcesses")]), update: () => [] };
  const rows: Row[] = [];
  const nodes: ElementNode[] = Array.from({ length: count }, () => {
    const name = new LiveText("");
    const link = el("ui-link", { href: env.href("processes") }, [name.node]);
    const changeLive = new LiveText("");
    const change = el("ui-text", { size: "small", emphasis: "low" }, [changeLive.node]);
    const row: Row = { link: new LiveProp(link, "href"), name, sub: new LiveText(""), change: changeLive, changeTone: new LiveProp(change, "tone"), size: new LiveText("") };
    rows.push(row);
    return el("ui-table-row", {}, [
      el("ui-stack", { gap: 0 }, [el("ui-text", {}, [link]), el("ui-text", { size: "small", emphasis: "low" }, [row.sub.node])]),
      change,
      el("ui-text", { emphasis: "high" }, [row.size.node]),
    ]);
  });
  const restText = new LiveText("");
  const restSize = new LiveText("");
  if (rest) {
    nodes.push(el("ui-table-row", {}, [
      el("ui-text", { emphasis: "low" }, [restText.node]),
      el("ui-text", {}, [""]),
      el("ui-text", {}, [restSize.node]),
    ]));
  }
  const columns = [{ label: w.t("colProcess") }, { label: w.t("colChange"), align: "end" as const }, { label: w.t("colSize"), align: "end" as const }];
  const node = el("ui-table", { label: w.t("topList"), columns }, nodes);
  const update = (e: PageEnv): MutationRecord[] => {
    const now = consumers(e.state.processes?.processes ?? []);
    const { from } = span(e.state, e.now);
    const out: MutationRecord[] = [];
    rows.forEach((row, i) => {
      const p = now.top[i];
      if (!p) return;
      const c = changeOf(p, changes.points(p, e.state.range), from);
      out.push(
        ...row.link.set(e.href("processes", [String(p.pid)])),
        ...row.name.set(p.name),
        ...row.sub.set(subtitle(p, e, w)),
        ...row.change.set(changeText(c, e, w)),
        ...row.changeTone.set(c?.kind === "bytes" && c.bytes >= GROWTH_BYTES ? "danger" : null),
        ...row.size.set(e.formats.bytes(p.rssBytes)),
      );
    });
    if (rest) out.push(
      ...restText.set(w.plural("rest", now.rest.count, { size: e.formats.bytes(now.rest.under) })),
      ...restSize.set(e.formats.bytes(now.rest.bytes)),
    );
    return out;
  };
  return { node, update };
}

/** The computer's memory and Papote's share of it; nothing when the total is not known. */
function machineSummary(w: MemoryWords): Drawn<PageEnv> {
  const computer = new LiveText("");
  const share = new LiveText("");
  const meter = el("ui-progress", { label: "", value: 0, max: 1 });
  const meterValue = new LiveProp(meter, "value");
  const meterMax = new LiveProp(meter, "max");
  const meterLabel = new LiveProp(meter, "label");
  const line = (term: string, value: LiveText) =>
    el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-text", { size: "small", emphasis: "low" }, [term]), el("ui-text", { size: "small" }, [value.node])]);
  const node = el("ui-stack", { gap: 1 }, [el("ui-divider", {}), line(w.t("computer"), computer), line(w.t("share"), share), meter]);
  const update = (e: PageEnv): MutationRecord[] => {
    const total = e.state.processes?.machine.memoryBytes ?? 0;
    const rss = e.state.processes?.totals.rssBytes ?? 0;
    const pct = shareOf(rss, total);
    const percent = pct !== null ? e.formats.percent(pct) : "";
    return [
      ...computer.set(w.t("computerValue", { total: e.formats.bytes(total) })),
      ...share.set(w.t("shareValue", { share: percent, rss: e.formats.bytes(rss) })),
      ...meterValue.set(rss),
      ...meterMax.set(Math.max(total, 1)),
      ...meterLabel.set(w.t("shareMeter", { share: percent })),
    ];
  };
  return { node, update };
}

const nothing = (): Drawn<PageEnv> => ({ node: el("ui-stack", { gap: 0 }), update: () => [] });

export function consumersCard(w: MemoryWords, changes: Changes): Drawn<PageEnv> {
  const sub = new LiveText("");
  const table = new Holder<PageEnv>();
  const machine = new Holder<PageEnv>();
  const node = el("ui-panel", { label: w.t("top") }, [
    el("ui-stack", { gap: 2, pad: 3 }, [
      el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
        el("ui-heading", { level: 2, size: "small" }, [w.t("top")]),
        el("ui-text", { size: "small", emphasis: "low" }, [sub.node]),
      ]),
      table.node,
      machine.node,
    ]),
  ]);
  const update = (e: PageEnv): MutationRecord[] => {
    const p = e.state.processes;
    const now = consumers(p?.processes ?? []);
    changes.want(now.top, e.state.range, p?.sampledAt ?? e.now, (h, a) => e.call(h, a));
    const known = (p?.machine.memoryBytes ?? 0) > 0;
    return [
      ...sub.set(w.t("topSub", { range: e.words.t(`range.${e.state.range}`) })),
      ...table.show(`${String(now.top.length)}:${String(now.rest.count > 0)}`, (s) => list(now.top.length, now.rest.count > 0, s, w, changes), e),
      // Only the computer's total is known (`machine`): without it the summary is left out.
      ...machine.show(known ? "machine" : "none", () => (known ? machineSummary(w) : nothing()), e),
    ];
  };
  return { node, update };
}
