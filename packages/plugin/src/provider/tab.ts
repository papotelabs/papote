// What every provider plugin's tab does alike: draw a source into its region, the status's
// read line and link, Refresh and Look again, and the tab's life (a new locale, the first read and
// the reads again).

import {
  onEnvironmentChange, onInit, send, setProp, type ElementNode, type MutationRecord, type Region, type ToolbarItem,
} from "../view/index.js";
import { failure, loading, small, type CommonStrings, type ProviderReader, type ReadingStrings, type Source } from "./draw.js";
import { httpsOnly } from "./model.js";
import { startRefresher } from "./refresher.js";
import type { StatusReadOf } from "./types.js";

/** Draws `source` into `region`: the spinner, the failure in `failed`'s words, or `ok`'s node. */
export function drawSource<T>(
  region: Region, source: Source<T>, s: ReadingStrings, ok: (v: T) => ElementNode, failed: (reason: string) => string,
): MutationRecord[] {
  if (source.state === "loading") return region.fill(loading(s));
  if (source.state === "failed") return region.fill(failure(failed(source.reason)));
  return region.fill(ok(source.value));
}

/** The header's one action, Refresh, disabled while a refresh runs. */
export const refreshItems = (s: { t(key: "refresh"): string }, busy: boolean): ToolbarItem[] => [
  { key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) },
];

/** What the tab's actions and the status's extras touch on the page. */
export interface TabPage {
  toolbar: ElementNode<"ui-page-toolbar">;
  lookAgain: ElementNode<"ui-button">;
  statusLink: ElementNode<"ui-link">;
  readLine: Region;
}

/** When the status was read, and the link to its page (the read's own, else `statusPage`): once the status is read. */
export function statusAside(
  page: Pick<TabPage, "readLine" | "statusLink">, status: Source<StatusReadOf>, s: CommonStrings, statusPage: string,
): MutationRecord[] {
  if (status.state !== "ok") return [];
  return [
    ...page.readLine.fill(small(s.t("readAt", { time: s.time(status.value.readAt) }))),
    setProp(page.statusLink, "href", httpsOnly(status.value.status.url) ?? statusPage),
  ];
}

/** The status source drawn into the page's services body, with its read line and link (see `statusAside`). */
export function drawStatusSource<S extends StatusReadOf>(
  page: Pick<TabPage, "readLine" | "statusLink"> & { statusBody: Region }, status: Source<S>, s: CommonStrings,
  ok: (v: S) => ElementNode, statusPage: string,
): MutationRecord[] {
  return [
    ...drawSource(page.statusBody, status, s, ok, (reason) => s.t("svcFailed", { reason })),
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
  /** Reads the plugin's one more source again (a quota, a sign-in), once a Look again has read the CLI; none when it has none. */
  readExtra?(): Promise<void>;
  /** Draws the CLI's region again (its spinner follows `looking`). */
  drawCli(): MutationRecord[];
}

/** Refresh and Look again, with their busy states. */
export interface TabActions {
  /** A Look again is running. */
  looking(): boolean;
  /** Reads every source; the CLI is left to a Look again that runs. */
  readAll(fresh: boolean): Promise<void>;
  /** Refresh: reads every source again, the button disabled until they answer. */
  refreshNow(): Promise<void>;
  /** Look again: reads the CLI with its detection, then the plugin's one more source again. */
  detect(): Promise<void>;
}

export function tabActions(h: TabActionsHooks): TabActions {
  let looking = false;
  let refreshing = false;
  const readAll = (fresh: boolean): Promise<void> => h.reads.all(fresh, !looking);
  async function refreshNow(): Promise<void> {
    const page = h.page();
    if (refreshing || !page) return;
    refreshing = true;
    send(setProp(page.toolbar, "items", refreshItems(h.strings(), true)));
    try {
      await readAll(true);
    } finally {
      refreshing = false;
      const now = h.page();
      if (now) send(setProp(now.toolbar, "items", refreshItems(h.strings(), false)));
    }
  }
  async function detect(): Promise<void> {
    const page = h.page();
    if (looking || !page) return;
    looking = true;
    send(setProp(page.lookAgain, "disabled", true), ...h.drawCli());
    await h.reads.cli(true);
    looking = false;
    const now = h.page();
    if (now) send(setProp(now.lookAgain, "disabled", null), ...h.drawCli());
    await h.readExtra?.();
  }
  return { looking: () => looking, readAll, refreshNow, detect };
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
    if (h.startReads) h.startReads(read);
    else startRefresher(h.name, read, h.setEvery ?? (() => undefined));
    await read();
  });
}
