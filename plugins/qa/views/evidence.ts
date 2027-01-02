// A finding's evidence as it is drawn: a screenshot inline (`ui-image`, whose bytes the shell reads
// from this plugin's `evidence` handler) with a link to its file, a video inline as a looping muted
// clip (`ui-video`, same handler) with its caption and a link to its file, a log as preformatted text. The files live under .papote/qa/.
// Each carries a `keep` named by its file, so its zoom, position or scroll comes back as it was left.

import { el, type WireElement } from "@papote/plugin/view";
import type { Evidence } from "../shared/types.ts";
import { baseName, evidenceLink } from "./model.ts";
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
      // Zoom, pan, fit and maximise on the picture itself; the link below still opens its file in Files.
      el("ui-image", { label, source: "evidence", args: { path }, zoom: true, keep: `evidence:${path}` }),
      el("ui-row", { gap: 2, wrap: true, align: "center" }, [
        el("ui-text", { size: "small", emphasis: "low" }, [label]),
        el("ui-link", { href: evidenceLink(path) }, [s.t("openImage")]),
      ]),
    ]);
  }
  if (item.kind === "video" && path) {
    return el("ui-stack", { gap: 1 }, [
      el("ui-video", { label, source: "evidence", args: { path }, loop: true, muted: true, autoplay: true, controls: true, maxHeight: 240, keep: `evidence:${path}` }, []),
      el("ui-row", { gap: 2, wrap: true, align: "center" }, [
        ...(item.caption ? [el("ui-text", { size: "small", emphasis: "low" }, [label])] : []),
        el("ui-link", { href: evidenceLink(path) }, [s.t("openVideo", { name: baseName(path) })]),
      ]),
    ]);
  }
  if (item.kind === "log" && item.text) {
    return el("ui-code-block", { text: item.text, label, wrap: true, copyLabel: s.t("copy"), ...(path ? { keep: `evidence:${path}` } : {}) });
  }
  return el("ui-row", { gap: 2, wrap: true, align: "center" }, [
    el("ui-badge", {}, [s.t(KIND_KEY[item.kind])]),
    ...(item.caption ? [el("ui-text", {}, [item.caption])] : []),
    ...(path ? [el("ui-code", {}, [path])] : []),
  ]);
}
