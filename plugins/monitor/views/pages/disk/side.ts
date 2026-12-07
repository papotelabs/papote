// The Disk page's two lower cards (mockup monitor-plugin#disk, `.two`): the drive holding the data
// folder, and the largest items. Drawn once per measurement.
//
// The drive card follows the disk alert (`alerts`): a tick on the meter where free space reaches
// the bar, its legend line, the free badge in the warning tone while the alert holds, and the days
// to the alert at the pace Papote grew (alerts/model.ts `diskEstimate`). Left out: the file
// system's name (NTFS), which `disk` does not answer. Left out of the largest items: their colour squares (no component draws a
// patch of colour; the category is named instead) and "Show in Explorer" (no view can open a
// folder outside the workspace).

import { el, type ElementNode } from "@papote/plugin/view";
import { alertOf, type DiskMeasured } from "../../shared/answers.ts";
import { meterProps } from "../../shared/chart.ts";
import type { PageEnv } from "../../shared/page.ts";
import { volumeParts, volumeSegments } from "./model.ts";
import { diskEstimate } from "../alerts/model.ts";
import { categoryName } from "./storage.ts";
import type { DiskWords } from "./strings.ts";

const METER_HEIGHT = 28;
/** The words that name each part of the drive's meter, in its tooltip. */
const SEGMENT_NAME = { data: "legendData", workspaces: "legendWorkspaces", elsewhere: "legendElsewhere" } as const;

const small = (text: string): ElementNode => el("ui-text", { size: "small", emphasis: "low" }, [text]);

export function volumeCard(d: DiskMeasured, env: PageEnv, w: DiskWords): ElementNode {
  const f = env.formats;
  const v = d.volume;
  const p = volumeParts(d);
  if (!v || !p) {
    return el("ui-card", { title: w.t("volumeUnknown") }, [small(w.t("volumeUnknown"))]);
  }
  const title = w.t("volumeTitle", { mount: v.mount });
  const settings = env.state.alerts?.settings.disk;
  const bar = settings?.on ? settings.bytes : null;
  const holds = alertOf(env.state.alerts, "disk") !== null;
  // Free space reaches the bar when the used part reaches the drive less the bar.
  const tick = bar !== null && bar < p.total ? p.total - bar : null;
  const estimate = diskEstimate(d, env.state.alerts);
  const legend = [
    [w.t("legendData"), p.data],
    [w.t("legendWorkspaces"), p.workspaces],
    [w.t("legendElsewhere"), p.elsewhere],
    [w.t("legendFree"), p.free],
  ] as const;
  return el("ui-card", { title, subtitle: w.t("volumeTotal", { total: f.bytes(p.total) }) }, [
    el("ui-card-actions", {}, [el("ui-badge", holds ? { tone: "warning", icon: "triangle-alert" } : { tone: "success" }, [w.t("volumeFree", { free: f.bytes(p.free) })])]),
    el("ui-chart", meterProps(
      w.t("volumeMeter", { mount: v.mount, data: f.bytes(p.data), workspaces: f.bytes(p.workspaces), elsewhere: f.bytes(p.elsewhere), free: f.bytes(p.free) }),
      p.total,
      volumeSegments(p).map((s) => ({ name: w.t(SEGMENT_NAME[s.key]), value: s.value, color: s.color })),
      METER_HEIGHT,
      tick ?? undefined,
    )),
    el("ui-row", { gap: 4, wrap: true }, [
      ...legend.map(([name, size]) => el("ui-text", { size: "small" }, [w.t("legendValue", { name, size: f.bytes(size) })])),
      ...(bar !== null ? [el("ui-text", { size: "small", tone: "warning" }, [w.t("legendAlert", { size: f.bytes(bar) })])] : []),
    ]),
    ...(holds && bar !== null ? [el("ui-text", { size: "small", tone: "warning" }, [w.t("alertHolds", { free: f.bytes(p.free), size: f.bytes(bar) })])] : []),
    ...(estimate.kind === "days" ? [small(w.t("estimateDays", { rate: f.bytesChange(estimate.perDay), days: estimate.days < 1 ? w.t("underADay") : w.plural("days", Math.round(estimate.days)) }))] : []),
    ...(estimate.kind === "notGrowing" ? [small(w.t("estimateFlat", { rate: f.bytesChange(estimate.perDay) }))] : []),
    small(w.t("volumeNote")),
  ]);
}

export function largestCard(d: DiskMeasured, env: PageEnv, w: DiskWords): ElementNode {
  const f = env.formats;
  const title = w.t("largestTitle");
  const over = f.bytes(d.largestOver);
  const body = d.largest.length === 0
    ? small(w.t("largestNone", { size: over }))
    : el("ui-table", { label: w.t("largestTable"), columns: [{ label: w.t("colPath") }, { label: w.t("colSize"), align: "end" }] },
      d.largest.map((item) => {
        const category = categoryName(item.category, w);
        return el("ui-table-row", {}, [
          el("ui-stack", { gap: 0 }, [
            el("ui-text", { size: "small" }, [el("ui-code", {}, [item.path])]),
            small(w.t(item.folder ? "itemFolder" : "itemFile", { category })),
          ]),
          el("ui-text", { emphasis: "high" }, [f.bytes(item.size)]),
        ]);
      }));
  return el("ui-card", { title, subtitle: w.t("largestOver", { size: over }) }, [
    body,
    small(w.t("readOnly")),
    ...(d.unreadable > 0 ? [small(w.plural("unreadable", d.unreadable))] : []),
  ]);
}
