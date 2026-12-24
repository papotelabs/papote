// A finding's evidence as it is drawn: a screenshot inline (`ui-image`, whose bytes the shell reads
// from this plugin's `evidence` handler) with a link to its file, a video inline as a looping muted
// clip (`ui-video`, same handler) with its caption and a link to its file, a log as preformatted text. The files live under .papote/qa/.

import { el, navigate, type WireElement } from "@papote/plugin/view";
import type { Evidence } from "../shared/types.ts";
import { baseName, evidenceLink, evidenceRoute } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

const KIND_KEY = { screenshot: "evidenceKind_screenshot", video: "evidenceKind_video", log: "evidenceKind_log" } as const satisfies Record<Evidence["kind"], Key>;

/** The words the item is known by: its caption, else its file's name, else its kind. */
export function evidenceLabel(s: Strings, item: Evidence): string {
  return item.caption ?? (item.path ? baseName(item.path) : s.t(KIND_KEY[item.kind]));
}

/** One piece of evidence. */
export function evidenceView(s: Strings, item: Evidence): WireElement {
  const label = evidenceLabel(s, item);
  const { path } = item;
  if (item.kind === "screenshot" && path) {
    return el("ui-stack", { gap: 1 }, [
      // A primary click on the picture opens it, as the link below does; right and middle clicks do not.
      el("ui-image", { label, source: "evidence", args: { path } }, [], { click: ({ button }) => { if (button === 0) navigate(evidenceRoute(path)); } }),
      el("ui-row", { gap: 2, wrap: true, align: "center" }, [
        el("ui-text", { size: "small", emphasis: "low" }, [label]),
        el("ui-link", { href: evidenceLink(path) }, [s.t("openImage")]),
      ]),
    ]);
  }
  if (item.kind === "video" && path) {
    return el("ui-stack", { gap: 1 }, [
      el("ui-video", { label, source: "evidence", args: { path }, loop: true, muted: true, autoplay: true, controls: true, maxHeight: 240 }, []),
      el("ui-row", { gap: 2, wrap: true, align: "center" }, [
        ...(item.caption ? [el("ui-text", { size: "small", emphasis: "low" }, [label])] : []),
        el("ui-link", { href: evidenceLink(path) }, [s.t("openVideo", { name: baseName(path) })]),
      ]),
    ]);
  }
  if (item.kind === "log" && item.text) {
    return el("ui-code-block", { text: item.text, label, wrap: true, copyLabel: s.t("copy") });
  }
  return el("ui-row", { gap: 2, wrap: true, align: "center" }, [
    el("ui-badge", {}, [s.t(KIND_KEY[item.kind])]),
    ...(item.caption ? [el("ui-text", {}, [item.caption])] : []),
    ...(path ? [el("ui-code", {}, [path])] : []),
  ]);
}
