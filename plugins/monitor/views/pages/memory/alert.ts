// The Memory page's alert note (mockup monitor-plugin#memory and #alert): while the memory alert
// holds, a warning panel above the chart says how much Papote holds against the bar since when,
// names the largest process and links to it in Processes, filtered to it. Nothing while it does not.

import { el, type MutationRecord } from "@papote/plugin/view";
import { alertOf, culpritTarget, type ActiveAlert } from "../../shared/answers.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import type { MemoryWords } from "./strings.ts";

function note(w: MemoryWords): Drawn<PageEnv> {
  const now = new LiveText("");
  const culprit = new LiveText("");
  const link = el("ui-link", { href: "" }, [w.t("alertShow")]);
  const href = new LiveProp(link, "href");
  const node = el("ui-panel", { tone: "warning", label: w.t("alertTitle") }, [
    el("ui-row", { gap: 2, pad: 3, align: "center", wrap: true }, [
      el("ui-badge", { icon: "triangle-alert", tone: "warning" }, [w.t("alertTitle")]),
      el("ui-text", { size: "small" }, [now.node]),
      el("ui-text", { size: "small" }, [culprit.node]),
      el("ui-text", { size: "small" }, [link]),
    ]),
  ]);
  const update = (e: PageEnv): MutationRecord[] => {
    const a = alertOf(e.state.alerts, "memory") as ActiveAlert;
    const f = e.formats;
    const target = culpritTarget(a);
    return [
      ...now.set(w.t("alertNow", { value: f.bytes(a.value), bar: f.bytes(a.bar), time: f.time(a.since) })),
      ...culprit.set(a.culprit ? w.t("alertCulprit", { name: a.culprit.name, size: f.bytes(a.culprit.rssBytes) }) : ""),
      ...href.set(target ? e.href(target.page, target.path, target.query) : e.href("processes")),
    ];
  };
  return { node, update };
}

/** The note's box: the panel while the memory alert holds, empty otherwise. */
export function memoryAlert(w: MemoryWords): Drawn<PageEnv> {
  const holder = new Holder<PageEnv>();
  const update = (e: PageEnv): MutationRecord[] => alertOf(e.state.alerts, "memory")
    ? holder.show("on", () => note(w), e)
    : holder.show("off", () => ({ node: el("ui-stack", { gap: 0 }), update: () => [] }), e);
  return { node: holder.node, update };
}
