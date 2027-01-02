// One run's image as the card and the tab's image page draw it: the image (or where it is, with
// Cancel), its facts, and the buttons. Only `ui-*` components; what a press does is the caller's.

import { el, type ElementNode } from "@papote/plugin/view";
import type { ImageSummary, JobSummary } from "../shared/types.ts";
import { activeImage, firstLine, imageStateText, sizeText } from "./model.ts";
import type { Strings } from "./strings.ts";

/** What a press on the image block does. */
export interface ImageActions {
  /** Shows image `n` of the run (from 0). */
  select(n: number): void;
  cancel(): void;
  variation(): void;
  copyPath(path: string): void;
  reveal(path: string): void;
  /** Opens the image in the tab; none on the tab's own page. */
  open?(n: number): void;
}

export interface ImageBlock {
  job: JobSummary;
  /** The image shown, from 0. */
  shown: number;
  /** What the model received, for the card; none on the tab's page. */
  received?: string;
  busy: { cancel: boolean; variation: boolean };
}

const small = (text: string) => el("ui-text", { size: "small", emphasis: "low" }, [text]);

function picker(b: ImageBlock, s: Strings, a: ImageActions): ElementNode | null {
  const count = b.job.images.length;
  if (count < 2) return null;
  return el("ui-row", { gap: 1, align: "center" }, [
    el("ui-icon-button", { icon: "chevron-left", label: s.t("previous"), size: "small", disabled: b.shown === 0 }, [], { press: () => a.select(b.shown - 1) }),
    small(s.t("ofImages", { n: b.shown + 1, count })),
    el("ui-icon-button", { icon: "chevron-right", label: s.t("next"), size: "small", disabled: b.shown >= count - 1 }, [], { press: () => a.select(b.shown + 1) }),
  ]);
}

function picture(image: ImageSummary, job: JobSummary, s: Strings, a: ImageActions, busy: boolean): ElementNode {
  if (image.state === "done") {
    // Its zoom and pan are the shell's to keep, per image (in a card: per conversation, nothing for a secret one).
    return el("ui-image", { label: s.t("imageAlt", { prompt: job.prompt.slice(0, 200) }), source: "image.source", args: { id: image.id }, rev: image.id, zoom: true, keep: `zoom:${image.id}` });
  }
  if (image.state === "failed" || image.state === "cancelled") {
    return el("ui-text", { emphasis: "low" }, [imageStateText(image, s)]);
  }
  const line: ElementNode[] = [el("ui-text", { emphasis: "high" }, [imageStateText(image, s)])];
  if (image.state === "running" && image.startedAt !== null) line.push(el("ui-time", { at: image.startedAt, mode: "duration" }));
  return el("ui-stack", { gap: 2 }, [
    el("ui-row", { gap: 2, align: "center", justify: "between" }, [
      el("ui-row", { gap: 2, align: "center" }, line),
      el("ui-button", { label: s.t("cancel"), icon: "square", size: "small", disabled: busy }, [s.t("cancel")], { press: () => a.cancel() }),
    ]),
    el("ui-progress", { label: imageStateText(image, s), value: null }),
    small(job.steps !== null ? `${s.t("steps", { steps: job.steps })} · ${s.t("noSteps")}` : s.t("noSteps")),
  ]);
}

function facts(image: ImageSummary, job: JobSummary, s: Strings): ElementNode {
  const item = (label: string, value: string, mono = false) => el("ui-kv-item", mono ? { label, mono } : { label }, [value]);
  const items = [item(s.t("imagePrompt"), job.prompt), item(s.t("imageWorkflow"), job.workflowName)];
  const size = sizeText(job.width, job.height);
  if (size) items.push(item(s.t("imageSize"), size));
  if (image.seed !== null) items.push(item(s.t("imageSeed"), String(image.seed), true));
  if (image.seconds !== null) items.push(item(s.t("imageTime"), s.seconds(image.seconds)));
  if (image.path ?? image.filename) items.push(item(s.t("imageFile"), image.path ?? image.filename ?? "", true));
  return el("ui-kv", { label: s.t("title") }, items);
}

function buttons(b: ImageBlock, image: ImageSummary, s: Strings, a: ImageActions): ElementNode {
  const done = image.state === "done";
  const row: ElementNode[] = [];
  if (a.open && done) row.push(el("ui-button", { label: s.t("open"), icon: "maximize-2", size: "small" }, [s.t("open")], { press: () => a.open?.(b.shown) }));
  if (done && image.path) {
    const path = image.path;
    row.push(el("ui-button", { label: s.t("copyPath"), icon: "copy", size: "small" }, [s.t("copyPath")], { press: () => a.copyPath(path) }));
    row.push(el("ui-button", { label: s.t("showInFolder"), icon: "folder-open", size: "small" }, [s.t("showInFolder")], { press: () => a.reveal(path) }));
  }
  if (b.job.final && b.job.images.some((i) => i.state === "done")) {
    row.push(el("ui-button", { label: s.t("variation"), icon: "dices", size: "small", disabled: b.busy.variation }, [s.t("variation")], { press: () => a.variation() }));
  }
  return el("ui-row", { gap: 2, wrap: true }, row);
}

/** The image block of `b`; the shown image is kept within the run. */
export function imageBlock(b: ImageBlock, s: Strings, a: ImageActions): ElementNode {
  const images = b.job.images;
  const image = images[Math.min(Math.max(b.shown, 0), images.length - 1)] ?? activeImage(b.job);
  if (!image) return small(s.t("runNotLoaded"));
  const parts: (ElementNode | null)[] = [picker(b, s, a), picture(image, b.job, s, a, b.busy.cancel), facts(image, b.job, s), buttons(b, image, s, a)];
  if (b.received) {
    parts.push(el("ui-disclosure", { label: s.t("received"), detail: firstLine(b.received), keep: `received:${b.job.id}` }, [el("ui-text", { size: "small" }, [b.received])]));
  }
  return el("ui-stack", { gap: 3 }, parts.filter((p): p is ElementNode => p !== null));
}
