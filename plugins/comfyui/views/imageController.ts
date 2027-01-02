// The run behind an image block, for the card and the tab's image page alike: read with `job.get`,
// followed while an image is being made (the backend's `jobs` event, and a read every few seconds
// in case one is missed), and the presses: Cancel (this run's images only), Make a variation, Copy
// path, Show in folder.

import { call, copyText, el, onViewEvent, poller, reason, revealFolder, toast, type ElementNode, type Poller } from "@papote/plugin/view";
import { jobOf, jobsEventOf, type JobSummary } from "../shared/types.ts";
import { act, tell } from "./act.ts";
import { imageBlock, type ImageActions } from "./imageView.ts";
import { CARD_MS } from "./model.ts";
import type { Strings } from "./strings.ts";

export interface Controller {
  /** Draws the block as it stands. */
  draw(): ElementNode;
  /** Reads the run now. */
  refresh(): Promise<void>;
  /** Shows image `n` (from 0), as the caller's address names it; drawn again only when it changed. */
  show(n: number): void;
  stop(): void;
}

export interface ControllerOptions {
  job: string;
  /** The image shown first, from 0. */
  shown: number;
  received?: string;
  strings: () => Strings;
  /** Draws the block again (the caller's region). */
  redraw(): void;
  /** The run is gone or unreadable: the caller draws why. */
  missing(reason: string): void;
  open?(n: number): void;
  /** The person moved to image `n` (Previous, Next), or a variation brought a new one: the tab puts it in its address. */
  moved?(n: number): void;
}

/** The same run as drawn: all but the backend's clock, which moves at each read. */
export const sameRun = (a: JobSummary, b: JobSummary): boolean => JSON.stringify({ ...a, now: 0 }) === JSON.stringify({ ...b, now: 0 });

/** What a cancel's answer tells: stopped, or not known to be (ComfyUI could not say it still held one). */
export const stoppedKey = (answer: unknown): "stopped" | "stopUnsure" =>
  typeof answer === "object" && answer !== null && "unsure" in answer && typeof answer.unsure === "number" && answer.unsure > 0 ? "stopUnsure" : "stopped";

export function controller(o: ControllerOptions): Controller {
  let job: JobSummary | null = null;
  let shown = o.shown;
  const busy = { cancel: false, variation: false };
  let poll: Poller | null = null;
  let stopped = false;

  /** `pressed`: after a press, whose busy button is drawn again whatever the run says. */
  const take = (next: JobSummary, pressed = false) => {
    if (stopped) return;
    // A run only gains images: one with fewer was read before the one shown (a reply that
    // came after an event), and is older than it.
    if (job !== null && next.images.length < job.images.length) {
      if (pressed) o.redraw();
      return;
    }
    const grew = job !== null && next.images.length > job.images.length;
    // A read that changes nothing draws nothing: the image shown is not built again, which
    // would fetch it afresh and lose its zoom.
    const same = job !== null && sameRun(job, next);
    job = next;
    if (grew) shown = next.images.length - 1;
    shown = Math.min(Math.max(shown, 0), Math.max(next.images.length - 1, 0));
    if (grew) o.moved?.(shown);
    if (!same || pressed) o.redraw();
    if (next.final) poll?.stop();
    else poll?.start();
  };

  const read = async (): Promise<JobSummary | null> => {
    try {
      const v = jobOf(await call("job.get", { job: o.job }));
      if (v === null) o.missing(o.strings().t("runNotLoaded"));
      return v;
    } catch (e) {
      // A run the backend no longer keeps is gone; any other failure (a busy or restarted
      // backend) is tried again at the next read.
      if (/no longer kept/.test(reason(e))) o.missing(reason(e));
      return null;
    }
  };

  poll = poller<JobSummary | null>({ read, onAnswer: (v) => { if (v) take(v); }, everyMs: CARD_MS });
  poll.start();

  // A view keeps its event handlers: a controller stopped (the tab left the image) ignores them.
  onViewEvent("jobs", (data) => {
    if (stopped) return;
    const mine = jobsEventOf(data).find((j) => j.id === o.job);
    if (mine) take(mine);
  });

  const actions: ImageActions = {
    select: (n) => { shown = n; o.moved?.(n); o.redraw(); },
    cancel: async () => {
      busy.cancel = true;
      o.redraw();
      const s = o.strings();
      const answer = await act<{ job?: unknown; unsure?: unknown }>("job.cancel", { job: o.job }, (r) => s.t("cancelFailed", { reason: r }));
      busy.cancel = false;
      const next = jobOf(answer?.job);
      if (next) {
        toast(s.t(stoppedKey(answer)));
        take(next, true);
      } else o.redraw();
    },
    variation: async () => {
      busy.variation = true;
      o.redraw();
      const s = o.strings();
      const next = jobOf(await act("job.variation", { job: o.job }, (r) => s.t("failed", { reason: r })));
      busy.variation = false;
      // A run with one more image: `take` shows the new one.
      if (next) take(next, true);
      else o.redraw();
    },
    copyPath: (path) => {
      const s = o.strings();
      copyText(path).then(() => toast(s.t("copied")), (e: unknown) => tell(reason(e)));
    },
    reveal: (path) => {
      revealFolder(path).catch((e: unknown) => tell(reason(e), { cause: e }));
    },
    ...(o.open ? { open: o.open } : {}),
  };

  return {
    draw: () => {
      const s = o.strings();
      if (!job) return el("ui-spinner", { label: s.t("readingState") });
      return imageBlock({ job, shown, busy, ...(o.received ? { received: o.received } : {}) }, s, actions);
    },
    refresh: async () => {
      const v = await read();
      if (v) take(v);
    },
    show: (n) => {
      // Before the run is read, the address's image is the one it will show; after, kept within the run.
      const next = job === null ? n : Math.min(Math.max(n, 0), Math.max(job.images.length - 1, 0));
      if (next === shown) return;
      shown = next;
      o.redraw();
    },
    stop: () => {
      stopped = true;
      poll?.stop();
    },
  };
}
