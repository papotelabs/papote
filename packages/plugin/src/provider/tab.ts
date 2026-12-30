// What every provider plugin's tab does alike: draw a source into its region (a failed read a
// toast and a muted "not loaded" with Retry, failed.ts), the header's one time and the status
// page's link, Refresh (the one action: it reads everything again, the CLI's detection included),
// and the tab's life (a new locale, the first read and the reads again).

import {
  onEnvironmentChange, onInit, send, setProp, type ElementNode, type MutationRecord, type Region, type ToolbarItem,
} from "../view/index.js";
import { loading, type CommonStrings, type ProviderReader, type ReadingStrings, type Source } from "./draw.js";
import { askedAgain, setFailedPlugin, setReadAgain, sourcePart, viewPlugin, type FailedPlace } from "./failed.js";
import { httpsOnly } from "./model.js";
import { startRefresher } from "./refresher.js";
import { sentence, sharedWord, updatedLine } from "./shared.js";
import type { StatusReadOf } from "./types.js";

/**
 * Draws `source` into `region`: the spinner, `ok`'s node, or, when the read failed, a danger toast
 * in `failed`'s words with Retry and a muted "X not loaded" with Retry in its place (failed.ts).
 * `place` names the failure's toast, what is missing and what Retry reads; left out, the toast is
 * the place's own by its "Reading…" words, the line says "Not loaded", and Retry reads everything
 * again.
 */
export function drawSource<T>(
  region: Region, source: Source<T>, s: ReadingStrings & { locale?: string }, ok: (v: T) => ElementNode, failed: (reason: string) => string,
  place: Partial<FailedPlace> = {},
): MutationRecord[] {
  const where: FailedPlace = { id: `read:${s.t("reading")}`, ...(s.locale === undefined ? {} : { locale: s.locale }), ...place };
  return region.fill(sourcePart(source, where, { loading: () => loading(s), ok, failed }));
}

/** The header's one action, Refresh, disabled while a refresh runs. */
export const refreshItems = (s: { t(key: "refresh"): string }, busy: boolean): ToolbarItem[] => [
  { key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) },
];

/** What the tab's actions and the status's extras touch on the page. */
export interface TabPage {
  toolbar: ElementNode<"ui-page-toolbar">;
  statusLink: ElementNode<"ui-link">;
  readLine: Region;
}

/** "Updated {time}" in the header, and the link to the status's page (the read's own, else `statusPage`): once the status is read. */
export function statusAside(
  page: Pick<TabPage, "readLine" | "statusLink">, status: Source<StatusReadOf>, s: CommonStrings, statusPage: string,
): MutationRecord[] {
  if (status.state !== "ok") return [];
  return [
    ...page.readLine.fill(updatedLine(s.locale, status.value.readAt)),
    setProp(page.statusLink, "href", httpsOnly(status.value.status.url) ?? statusPage),
  ];
}

/** The status source drawn into the page's services body, with the header's time and its link (see `statusAside`). */
export function drawStatusSource<S extends StatusReadOf>(
  page: Pick<TabPage, "readLine" | "statusLink"> & { statusBody: Region }, status: Source<S>, s: CommonStrings,
  ok: (v: S) => ElementNode, statusPage: string,
): MutationRecord[] {
  return [
    ...drawSource(page.statusBody, status, s, ok, (reason) => sentence(s.t("svcFailed", { reason })), { id: "read:status", what: sharedWord(s.locale, "statusNotLoaded") }),
    ...statusAside(page, status, s, statusPage),
  ];
}

/** What the tab's actions need. */
export interface TabActionsHooks {
  /** The page on screen, or null before it is drawn. */
  page(): TabPage | null;
  /** The words in the locale as of now. */
  strings(): CommonStrings;
  reads: Pick<ProviderReader, "all" | "cli">;
  /** Reads the plugin's one more source again (a quota, a sign-in), once a Refresh has detected the CLI; none when it has none. */
  readExtra?(): Promise<void>;
  /** Draws the CLI's region again (its spinner follows `looking`). */
  drawCli(): MutationRecord[];
}

/** Refresh, with its busy state. */
export interface TabActions {
  /** A Refresh is detecting the CLI again. */
  looking(): boolean;
  /** Reads every source; the CLI is left to a Refresh that runs. */
  readAll(fresh: boolean): Promise<void>;
  /** Refresh: detects the CLI again and reads every source again, the button disabled until they answer. */
  refreshNow(): Promise<void>;
}

export function tabActions(h: TabActionsHooks): TabActions {
  let refreshing = false;
  const readAll = (fresh: boolean): Promise<void> => h.reads.all(fresh, !refreshing);
  async function refreshNow(): Promise<void> {
    const page = h.page();
    if (refreshing || !page) return;
    refreshing = true;
    // Asked by the person: a failure that stays is told again.
    askedAgain();
    send(setProp(page.toolbar, "items", refreshItems(h.strings(), true)), ...h.drawCli());
    try {
      // The detection takes seconds: the other sources are read beside it, the plugin's one more again once the CLI is known.
      await Promise.all([h.reads.all(true, false), h.reads.cli(true).then(() => h.readExtra?.())]);
    } finally {
      refreshing = false;
      const now = h.page();
      if (now) send(setProp(now.toolbar, "items", refreshItems(h.strings(), false)), ...h.drawCli());
    }
  }
  return { looking: () => refreshing, readAll, refreshNow };
}

/** What the tab's module holds and does; `S` is the plugin's `Strings`. */
export interface TabHooks<S> {
  /** The plugin's name, for the log of a failed refresh. */
  name: string;
  /** The plugin's name as the person reads it ("Codex"); left out, `name` with a capital. */
  title?: string;
  strings(locale: string): S;
  setStrings(s: S): void;
  /** Draws the whole page again. */
  drawPage(): MutationRecord[];
  readAll(fresh: boolean): Promise<void>;
  /** The interval of the reads again, in minutes, as the setting says. */
  setEvery?: (minutes: number) => void;
  /** Starts the reads again by itself, instead of the refresher that follows the setting. */
  startReads?: (read: () => Promise<void>) => void;
}

/** Starts the tab: redraws on a new locale, reads when shown, then again by itself. */
export function startTab<S extends { locale: string }>(h: TabHooks<S>): void {
  onEnvironmentChange(({ locale }, changed) => {
    if (!changed.includes("locale")) return;
    h.setStrings(h.strings(locale));
    send(...h.drawPage());
  });
  onInit(async (_context, init) => {
    h.setStrings(h.strings(init.locale));
    send(...h.drawPage());
    const read = () => h.readAll(false);
    // Retry of a place that names no read of its own: everything, past the backend's shared answer.
    setReadAgain(() => { void h.readAll(true); });
    setFailedPlugin(viewPlugin(h, init.plugin));
    if (h.startReads) h.startReads(read);
    else startRefresher(h.name, read, h.setEvery ?? (() => undefined));
    await read();
  });
}
