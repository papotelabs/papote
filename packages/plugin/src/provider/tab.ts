// What every provider plugin's tab does alike: draw a source into its region, the header's one
// time and the status page's link, Refresh (the one action: it reads everything again, the CLI's
// detection included), and the tab's life (a new locale, the first read and the reads again).

import {
  onEnvironmentChange, onInit, send, setProp, type ElementNode, type MutationRecord, type Region,
} from "../view/index.js";
import { failure, loading, type CommonStrings, type ProviderReader, type Source } from "./draw.js";
import { httpsOnly } from "./model.js";
import { startRefresher } from "./refresher.js";
import { refreshItems, updatedLine } from "./shared.js";
import type { StatusReadOf } from "./types.js";

/** Draws `source` into `region`: the spinner, the failure in `failed`'s words, or `ok`'s node. */
export function drawSource<T>(
  region: Region, source: Source<T>, s: CommonStrings, ok: (v: T) => ElementNode, failed: (reason: string) => string,
): MutationRecord[] {
  if (source.state === "loading") return region.fill(loading(s));
  if (source.state === "failed") return region.fill(failure(failed(source.reason)));
  return region.fill(ok(source.value));
}

/** What the tab's actions and the status's extras touch on the page. */
export interface TabPage {
  toolbar: ElementNode<"ui-page-toolbar">;
  statusLink: ElementNode<"ui-link">;
  readLine: Region;
}

/** "Updated {time}" in the header, and the link to the status's page (the read's own, else `statusPage`): once the status is read. */
export function statusAside(
  page: Pick<TabPage, "readLine" | "statusLink">, status: Source<StatusReadOf>, s: { locale: string }, statusPage: string,
): MutationRecord[] {
  if (status.state !== "ok") return [];
  return [
    ...page.readLine.fill(updatedLine(s.locale, status.value.readAt)),
    setProp(page.statusLink, "href", httpsOnly(status.value.status.url) ?? statusPage),
  ];
}

/** What the tab's actions need. */
export interface TabActionsHooks {
  /** The page on screen, or null before it is drawn. */
  page(): TabPage | null;
  /** The words in the locale as of now. */
  strings(): { locale: string };
  reads: Pick<ProviderReader, "all" | "cli">;
  /** Reads the plugin's one more source again (a quota, a sign-in), once a Refresh has detected the CLI. */
  readExtra(): Promise<void>;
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
  /** `refreshNow` under its old name, for a plugin that still draws a Look again: a tab has none. Goes with the last such button. */
  detect(): Promise<void>;
}

export function tabActions(h: TabActionsHooks): TabActions {
  let refreshing = false;
  const readAll = (fresh: boolean): Promise<void> => h.reads.all(fresh, !refreshing);
  async function refreshNow(): Promise<void> {
    const page = h.page();
    if (refreshing || !page) return;
    refreshing = true;
    send(setProp(page.toolbar, "items", refreshItems(h.strings(), true)), ...h.drawCli());
    try {
      // The detection takes seconds: the other sources are read beside it, the plugin's one more again once the CLI is known.
      await Promise.all([h.reads.all(true, false), h.reads.cli(true).then(() => h.readExtra())]);
    } finally {
      refreshing = false;
      const now = h.page();
      if (now) send(setProp(now.toolbar, "items", refreshItems(h.strings(), false)), ...h.drawCli());
    }
  }
  return { looking: () => refreshing, readAll, refreshNow, detect: refreshNow };
}

/** What the tab's module holds and does; `S` is the plugin's `Strings`. */
export interface TabHooks<S> {
  /** The plugin's name, for the log of a failed refresh. */
  name: string;
  strings(locale: string): S;
  setStrings(s: S): void;
  /** Draws the whole page again. */
  drawPage(): MutationRecord[];
  readAll(fresh: boolean): Promise<void>;
  /** The interval of the reads again, in minutes, as the setting says. */
  setEvery: (minutes: number) => void;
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
    startRefresher(h.name, () => h.readAll(false), h.setEvery);
    await h.readAll(false);
  });
}
