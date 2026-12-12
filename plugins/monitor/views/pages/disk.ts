// The Disk page of the Monitor tab (wiki: Monitor plugin › The tab, › The data folder, › The
// answer of `disk`; mockup monitor-plugin#disk): the header strip, Papote's data folder by
// category with the workspaces apart, the drive holding it, and the largest items.
//
// `disk` is measured every 10 minutes and holds no control, so the page draws a measurement once
// and builds it again only when a new one comes (`measuredAt`, `nextAt`) or the disk alert's
// state or bar changes (`alerts`); a poll answering the same sends nothing. Before the first answer it says it is measuring.

import { el, type ElementNode } from "@papote/plugin/view";
import { alertOf, type Alerts, type Disk } from "../shared/answers.ts";
import { Holder, type Drawn } from "../shared/live.ts";
import type { Page, PageEnv } from "../shared/page.ts";
import { headerStrip } from "./disk/header.ts";
import { largestCard, volumeCard } from "./disk/side.ts";
import { storagePanel } from "./disk/storage.ts";
import { diskWords, type DiskWords } from "./disk/strings.ts";

/** What the page shows: a measurement, the wait for the first one, or why it has none. */
export type DiskView = { kind: "measured"; key: string } | { kind: "measuring" } | { kind: "failed"; reason: string | null };

export function diskView(disk: Disk | null, error: { message: string | null } | undefined): DiskView {
  if (disk && disk.measuring !== true) return { kind: "measured", key: `${String(disk.measuredAt)}:${String(disk.nextAt)}` };
  if (!disk && error) return { kind: "failed", reason: error.message };
  return { kind: "measuring" };
}

const still = (node: ElementNode): Drawn<PageEnv> => ({ node, update: () => [] });

function drawn(env: PageEnv, w: DiskWords): Drawn<PageEnv> {
  const d = env.state.disk;
  const view = diskView(d, env.state.errors.disk);
  if (view.kind === "failed") {
    return still(el("ui-empty", { title: w.t("failed"), text: w.t("failedText", { reason: view.reason ?? w.t("failedShape") }), icon: "hard-drive" }));
  }
  if (!d || d.measuring === true) {
    return still(el("ui-stack", { gap: 3, align: "center", pad: 4 }, [
      el("ui-spinner", { label: w.t("measuring") }),
      el("ui-empty", { title: w.t("measuring"), text: w.t("measuringText"), icon: "hard-drive" }),
    ]));
  }
  return still(el("ui-stack", { gap: 3 }, [
    headerStrip(d, env, w),
    storagePanel(d, env, w),
    // Side by side, folded to one column at compact width by the grid itself.
    el("ui-grid", { columns: 2, gap: 3 }, [volumeCard(d, env, w), largestCard(d, env, w)]),
  ]));
}

/** What of `alerts` the drive card draws: the disk alert's bar and whether it holds. */
export function diskAlertKey(alerts: Alerts | null): string {
  const s = alerts?.settings.disk;
  if (!s) return "none";
  const bar = s.on ? String(s.bytes) : "off";
  const holds = alertOf(alerts, "disk") ? "on" : "-";
  return `${bar}:${holds}`;
}

function pageKey(e: PageEnv): string {
  const v = diskView(e.state.disk, e.state.errors.disk);
  if (v.kind === "measured") return `${v.key}:${diskAlertKey(e.state.alerts)}`;
  if (v.kind === "failed") return `failed:${v.reason ?? ""}`;
  return "measuring";
}

function build(env: PageEnv): Drawn<PageEnv> {
  const w = diskWords(env.formats.locale);
  const holder = new Holder<PageEnv>({ gap: 0 });
  return { node: holder.node, update: (e) => holder.show(pageKey(e), (s) => drawn(s, w), e) };
}

export const diskPage: Page = { sources: ["disk", "alerts"], build };
