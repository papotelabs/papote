// The line above the tab's page and above the panel's rows: a spinner while the first answers are
// read, else why reads failed (one line per distinct reason, in the danger tone), else nothing.
// The tab and the panel each word it with their own catalogue.

import { el } from "@papote/plugin/view";
import type { Words } from "./i18n.ts";
import type { Drawn } from "./live.ts";
import type { PollError } from "./store.ts";

type NoticeWords = Words<"loading" | "readFailed" | "badShape">;

/** Why the reads of `sources` failed, each reason once; empty when none did. */
export function failures<S extends string>(errors: Partial<Record<S, PollError>>, sources: readonly S[], w: NoticeWords): string[] {
  const lines = sources.flatMap((s) => {
    const e = errors[s];
    if (!e) return [];
    return [e.message === null ? w.t("badShape") : w.t("readFailed", { message: e.message })];
  });
  return [...new Set(lines)];
}

/** The notice for `lines` (`"loading"`: the spinner); empty when there are none. */
export function notice<E>(lines: readonly string[] | "loading", w: NoticeWords): Drawn<E> {
  // The spinner draws its label beside it: the words are said once, by it.
  if (lines === "loading") return { node: el("ui-row", { gap: 2, align: "center" }, [el("ui-spinner", { label: w.t("loading") })]), update: () => [] };
  return { node: el("ui-stack", { gap: lines.length > 0 ? 1 : 0 }, lines.map((t) => el("ui-text", { size: "small", tone: "danger" }, [t]))), update: () => [] };
}
