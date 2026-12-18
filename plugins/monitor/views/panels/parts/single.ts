// The trees of the one-subject panels: cpu, memory and disk (the notice line, then that metric's
// row from ./rows.ts) and alerts (the notice line, a callout for every alert that holds, and the
// footer). Built once per shape, then updated in place like the health panel.

import { el, type MutationRecord } from "@papote/plugin/view";
import { Holder, type Drawn } from "../../shared/live.ts";
import type { RowId } from "../health/model.ts";
import { ALERTS_PANEL_SOURCES, sourcesFor } from "../health/poll.ts";
import type { PanelEnv } from "./env.ts";
import { alertCount, alertList, footerLine, showNotice } from "./lines.ts";
import { metricRow } from "./rows.ts";

/** The panel of one metric: why its sources could not be read, then its row. */
export function buildMetric(env0: PanelEnv, id: RowId): Drawn<PanelEnv> {
  const sources = sourcesFor([id]);
  const notice = new Holder<PanelEnv>();
  const row = metricRow(env0, id);
  const node = el("ui-stack", { gap: 1 }, [notice.node, row.node]);
  return { node, update: (env) => [...showNotice(notice, env, sources), ...row.update(env)] };
}

/** The alerts panel: every alert that holds, or "All normal · N processes"; "Open Monitor" below. */
export function buildAlerts(env0: PanelEnv): Drawn<PanelEnv> {
  const notice = new Holder<PanelEnv>();
  const list = new Holder<PanelEnv>();
  const foot = footerLine(env0);
  const node = el("ui-stack", { gap: 1 }, [notice.node, list.node, foot.node]);
  const update = (env: PanelEnv): MutationRecord[] => [
    ...showNotice(notice, env, ALERTS_PANEL_SOURCES),
    // Rebuilt when the number of alerts changes; each callout updates its own lines.
    ...list.show(String(alertCount(env)), alertList, env),
    ...foot.update(env),
  ];
  return { node, update };
}
