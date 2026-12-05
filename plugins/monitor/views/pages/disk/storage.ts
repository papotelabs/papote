// "Papote's data folder" (mockup monitor-plugin#disk, the first card): its size and change, a bar
// of its categories, a table of them with their share and change and a total row, then the
// workspaces' worktrees and mockups apart from the total, and each workspace folder found.
//
// Drawn once per measurement (every 10 minutes): the page builds it again when one comes.
//
// The mockup's colour squares before each category are left out: no component draws a small
// patch of colour (a `ui-svg` is a framed box at least 48 px tall), so the bar's colours follow
// the table's rows in order. Its "Show in Explorer" buttons are left out too: a view has no way
// to open a folder outside the workspace (a `ui-link` takes no local path: Remote rendering).

import { el, type ElementNode } from "@papote/plugin/view";
import type { DiskMeasured } from "../../shared/answers.ts";
import { meter } from "../../shared/chart.ts";
import type { PageEnv } from "../../shared/page.ts";
import { DATA_ORDER, WORKSPACE_ORDER, categoryColor, changeSpan, dataRows, itemsWord, workspaceRows, type ChangeSpan, type Row } from "./model.ts";
import type { DiskKey, DiskWords } from "./strings.ts";

/** The bar spans the card: drawn wider than `CHART_WIDTH` (a `ui-svg` never grows past its drawn width), scaled down to fit. */
const BAR_WIDTH = 1600;
const BAR_HEIGHT = 32;

/** The categories the page has words for (`cat.<key>`, `where.<key>`); `w.t` of another key throws. */
const NAMED: ReadonlySet<string> = new Set([...DATA_ORDER, ...WORKSPACE_ORDER]);

/** A category's name: its words, or its key when the page does not know it. */
export function categoryName(key: string, w: DiskWords): string {
  return NAMED.has(key) ? w.t(`cat.${key}` as DiskKey) : key;
}

function where(r: Row, d: DiskMeasured, folders: number, w: DiskWords): string {
  if (r.key === "logs" && d.logFolder) return d.logFolder;
  if (r.key === "worktrees" || r.key === "mockups") return w.plural(`where.${r.key}`, folders);
  return NAMED.has(r.key) ? w.t(`where.${r.key}` as DiskKey) : "";
}

const small = (text: string): ElementNode => el("ui-text", { size: "small", emphasis: "low" }, [text]);

/** A change, signed, or a dash when it is not known. */
function change(c: number | null, env: PageEnv, w: DiskWords): string {
  return c === null ? w.t("noChange") : env.formats.bytesChange(c);
}

function changeHeading(span: ChangeSpan, env: PageEnv, w: DiskWords): string {
  return span.kind === "since" ? w.t("colSince", { when: env.formats.when(span.since, env.now) }) : w.t("col24h");
}

function row(r: Row, d: DiskMeasured, folders: number, env: PageEnv, w: DiskWords): ElementNode {
  const f = env.formats;
  const wide = env.size !== "compact";
  const place = where(r, d, folders, w);
  const name = el("ui-stack", { gap: 0 }, [el("ui-text", {}, [categoryName(r.key, w)]), ...(!wide && place ? [small(place)] : [])]);
  return el("ui-table-row", {}, [
    name,
    ...(wide ? [small(place)] : []),
    w.plural(`items.${itemsWord(r.key)}`, r.items),
    el("ui-text", { emphasis: "high" }, [f.bytes(r.size)]),
    r.share === null ? w.t("noChange") : f.percent(r.share),
    change(r.change, env, w),
  ]);
}

/** The line under the table: how far back the change goes, when it is not a full day. */
function spanNote(span: ChangeSpan, env: PageEnv, w: DiskWords): string | null {
  if (span.kind === "since") return w.t("changeShort", { when: env.formats.when(span.since, env.now) });
  if (span.kind === "none") return w.t("changeNone");
  return null;
}

export function storagePanel(d: DiskMeasured, env: PageEnv, w: DiskWords): ElementNode {
  const f = env.formats;
  const wide = env.size !== "compact";
  const { rows, total } = dataRows(d);
  const outside = workspaceRows(d);
  const span = changeSpan(d);
  const headChange = d.dataFolder.change === null ? "" : span.kind === "since"
    ? w.t("dataChangeSince", { change: f.bytesChange(d.dataFolder.change), when: f.when(span.since, env.now) })
    : w.t("dataChange", { change: f.bytesChange(d.dataFolder.change) });
  const bar = el("ui-svg", {
    svg: meter({ width: BAR_WIDTH, height: BAR_HEIGHT, total: Math.max(total.size, 1), segments: rows.map((r) => ({ value: r.size, color: categoryColor(r.key) })) }),
    label: w.t("bar", { parts: rows.map((r) => w.t("barPart", { name: categoryName(r.key, w), size: f.bytes(r.size) })).join(", ") }),
    zoom: false,
  });
  const columns = [
    { label: w.t("colCategory") },
    ...(wide ? [{ label: w.t("colWhere") }] : []),
    { label: w.t("colItems"), align: "end" as const },
    { label: w.t("colSize"), align: "end" as const },
    { label: w.t("colShare"), align: "end" as const },
    { label: changeHeading(span, env, w), align: "end" as const },
  ];
  const blank = wide ? [""] : [];
  const totalRow = el("ui-table-row", {}, [
    el("ui-text", { emphasis: "high" }, [w.t("totalRow")]),
    ...blank,
    "",
    el("ui-text", { emphasis: "high" }, [f.bytes(total.size)]),
    total.share === null ? w.t("noChange") : f.percent(total.share),
    change(total.change, env, w),
  ]);
  const groupRow = el("ui-table-row", {}, [
    el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "high" }, [w.t("inWorkspacesRow")]), small(w.t("inWorkspacesNote", { size: f.bytes(total.size) }))]),
    ...blank, "", "", "", "",
  ]);
  const table = el("ui-table", { label: w.t("table"), columns }, [
    ...rows.map((r) => row(r, d, 0, env, w)),
    totalRow,
    ...(outside.length > 0 ? [groupRow, ...outside.map((r) => row(r, d, r.folders, env, w))] : []),
  ]);
  const notes = [
    spanNote(span, env, w),
    w.t("dataNote", { path: d.dataFolder.path }),
    d.logFolder ? w.t("logsNote", { path: d.logFolder }) : w.t("logsUnknown"),
  ].filter((n): n is string => n !== null);
  return el("ui-panel", { label: w.t("dataTitle") }, [
    el("ui-stack", { gap: 3, pad: 3 }, [
      el("ui-row", { gap: 2, align: "end", wrap: true }, [
        el("ui-text", { emphasis: "high" }, [w.t("dataTitle")]),
        el("ui-text", { size: "large", emphasis: "high" }, [f.bytes(d.dataFolder.size)]),
        ...(headChange ? [small(headChange)] : []),
      ]),
      bar,
      table,
      ...notes.map(small),
      foldersPart(d, env, w),
    ]),
  ]);
}

/** Each workspace folder found, with its worktrees and mockups, and when a workspace counts. */
function foldersPart(d: DiskMeasured, env: PageEnv, w: DiskWords): ElementNode {
  const f = env.formats;
  const part = (p: { size: number; items: number }, key: "worktrees" | "mockups") =>
    w.t("folderPart", { size: f.bytes(p.size), items: w.plural(`items.${itemsWord(key)}`, p.items) });
  const body = d.workspaces.length === 0
    ? small(w.t("foldersNone"))
    : el("ui-table", { label: w.t("foldersTable"), columns: [{ label: w.t("colFolder") }, { label: w.t("colWorktrees"), align: "end" }, { label: w.t("colMockups"), align: "end" }] },
      d.workspaces.map((ws) => el("ui-table-row", {}, [
        el("ui-stack", { gap: 0 }, [
          el("ui-text", { size: "small" }, [el("ui-code", {}, [ws.folder])]),
          ...(ws.workspace ? [small(w.t("folderWorkspace", { slug: ws.workspace }))] : []),
        ]),
        part(ws.worktrees, "worktrees"),
        part(ws.mockups, "mockups"),
      ])));
  return el("ui-stack", { gap: 2 }, [
    el("ui-text", { size: "small", emphasis: "high" }, [w.t("foldersTitle")]),
    body,
    small(w.t("foldersNote")),
  ]);
}
