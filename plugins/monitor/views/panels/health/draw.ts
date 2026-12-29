// The Papote's health panel's tree (mockup monitor-plugin#dashboard): the alert line while an alert
// holds, one row per shown row (its name a link to its page, its figure, a sparkline or the drive's
// bar) and the footer. Built once per shape (locale, width, rows) from the parts every Monitor
// panel shares (../parts), then updated in place, so a poll never takes the focus off a link.

import { el, type MutationRecord } from "@papote/plugin/view";
import { Holder, type Drawn } from "../../shared/live.ts";
import type { PanelEnv } from "../parts/env.ts";
import { alertCallout, alertCount, footerLine, nothing, showNotice } from "../parts/lines.ts";
import { metricRow } from "../parts/rows.ts";
import { isWide, type RowId } from "./model.ts";
import { sourcesFor } from "./poll.ts";

export type { PanelEnv } from "../parts/env.ts";

/** The whole panel for `rows`; `update` sends only what changed. */
export function buildPanel(env0: PanelEnv, rows: readonly RowId[]): Drawn<PanelEnv> {
  const sources = sourcesFor(rows);
  const notice = new Holder<PanelEnv>();
  const alert = new Holder<PanelEnv>();
  const foot = new Holder<PanelEnv>();
  const drawn = rows.map((id) => metricRow(env0, id));
  // A row's own lines sit together (gap 0 in rows.ts); from two columns each row ends on its top
  // consumer's line, so the rows stand further apart, lest that line read as the next row's. One
  // column keeps them close: its three rows and footer fit the panel's 3 grid rows.
  const node = el("ui-stack", { gap: isWide(env0.columns) ? 3 : 1 }, [notice.node, alert.node, ...drawn.map((r) => r.node), foot.node]);
  const update = (env: PanelEnv): MutationRecord[] => {
    // The footer gives way to the first alert's line: three rows have no room for both.
    const hasAlert = alertCount(env) > 0;
    return [
      ...showNotice(notice, env, sources),
      ...alert.show(hasAlert ? "alert" : "none", hasAlert ? (e) => alertCallout(e, 0) : nothing, env),
      ...drawn.flatMap((r) => r.update(env)),
      ...foot.show(hasAlert ? "none" : "footer", hasAlert ? nothing : footerLine, env),
    ];
  };
  return { node, update };
}
