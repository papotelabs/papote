// The Disk page's header strip (mockup monitor-plugin#disk, `.mo-head`): the data folder's path and
// where it came from, its size, the workspaces' total, the drive's free space, and when it was
// measured and is measured next.
//
// The mockup's "Measure now" button is left out: the backend has no handler that measures on
// demand (it measures every 10 minutes, and at once when a new workspace folder is seen).

import { el, type ElementNode } from "@papote/plugin/view";
import type { DiskMeasured } from "../../shared/answers.ts";
import type { PageEnv } from "../../shared/page.ts";
import type { DiskWords } from "./strings.ts";

/** Where the data folder's path came from, in words; empty for a source the page does not know. */
export function fromWords(from: string, w: DiskWords): string {
  if (from === "commandLine") return w.t("fromCommandLine");
  if (from === "default") return w.t("fromDefault");
  return "";
}

export function headerStrip(d: DiskMeasured, env: PageEnv, w: DiskWords): ElementNode {
  const f = env.formats;
  const from = fromWords(d.dataFolder.from, w);
  const folder = el("ui-stack", { gap: 0 }, [
    el("ui-row", { gap: 1, align: "center", wrap: true }, [
      el("ui-text", { size: "small", emphasis: "low" }, [w.t("dataFolder")]),
      el("ui-text", { size: "small" }, [el("ui-code", {}, [d.dataFolder.path])]),
    ]),
    ...(from ? [el("ui-text", { size: "small", emphasis: "low" }, [from])] : []),
  ]);
  const v = d.volume;
  const sizes = el("ui-stack", { gap: 0 }, [
    el("ui-text", { emphasis: "high" }, [w.t("headSizes", { data: f.bytes(d.dataFolder.size), workspaces: f.bytes(d.inWorkspaces) })]),
    el("ui-text", { size: "small", emphasis: "low" }, [v ? w.t("headFree", { free: f.bytes(v.free), mount: v.mount }) : w.t("headNoVolume")]),
  ]);
  const when = el("ui-text", { size: "small", emphasis: "low" }, [w.t("measuredAt", { time: f.time(d.measuredAt), next: f.time(d.nextAt) })]);
  const strip = el("ui-row", { gap: 4, align: "center", justify: "between", wrap: true }, [
    el("ui-row", { gap: 4, align: "center", wrap: true }, [folder, sizes]),
    when,
  ]);
  if (d.dataFolder.found) return strip;
  return el("ui-stack", { gap: 2 }, [strip, el("ui-panel", { tone: "warning" }, [el("ui-text", {}, [w.t("notFound")])])]);
}
