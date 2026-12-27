// What every provider plugin's Dashboard panel does alike: the services part (the overall line,
// the services that are not operational, the open incidents, the link to the status page), and
// the panel's life (a new width, a new locale, the first read and the reads again).

import { el, onContext, onEnvironmentChange, onInit, Region, type ElementNode } from "../view/index.js";
import { failure, loading, serviceRow, type CommonStrings, type Look, type Source } from "./draw.js";
import { columnsOf, httpsOnly, troubled } from "./model.js";
import { startRefresher } from "./refresher.js";
import type { StatusLike, StatusReadOf } from "./types.js";

/** What differs between plugins' services part. */
export interface ServicesOptions<S extends StatusLike> {
  /** One column: the overall line only. */
  narrow: boolean;
  /** The overall line of the status. */
  overall(status: S): ElementNode;
  /** A service's mark, from its state. */
  look: (status: string) => Look;
  /** The status page's address, until a read says its own. */
  statusPage: string;
}

/** The services part: reading, failed, or the status (see `ServicesOptions`). */
export function servicesPart<S extends StatusLike>(status: Source<StatusReadOf<S>>, s: CommonStrings, o: ServicesOptions<S>): ElementNode {
  if (status.state === "loading") return loading(s);
  if (status.state === "failed") return failure(s.t("svcFailed", { reason: status.reason }));
  const st = status.value.status;
  if (o.narrow) return o.overall(st);
  // The default level (2): the panel's host shifts a lent view's headings under its title (`ui-slot`'s `headingOffset`).
  const parts: ElementNode[] = [el("ui-heading", {}, [s.t("servicesHeading")]), o.overall(st)];
  const bad = troubled(st.components);
  if (bad.length > 0) parts.push(el("ui-stack", { gap: 1 }, bad.map((x) => serviceRow(x, s, o.look))));
  for (const i of st.incidents) {
    const url = httpsOnly(i.url);
    parts.push(url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { size: "small" }, [i.name]));
  }
  parts.push(el("ui-link", { href: httpsOnly(st.url) ?? o.statusPage }, [s.t("svcLink")]));
  return el("ui-stack", { gap: 2 }, parts);
}

/** A panel that lists the services beside the CLI's state: its root and the two boxes drawn again alone as their answers come. */
export interface ServicesPanelPage {
  root: ElementNode;
  servicesBox: Region;
  cliBox: Region;
}

/**
 * The services and the CLI one above the other at one column (`narrow`), else in a two-column grid
 * that keeps both columns at any width; `open` (the link to the plugin's tab) closes the services.
 */
export function servicesPanelPage(narrow: boolean, open: ElementNode): ServicesPanelPage {
  const servicesBox = new Region({});
  const cliBox = new Region({});
  const root = narrow
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, cliBox.node, open])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 2 }, [servicesBox.node, open]), cliBox.node]);
  return { root, servicesBox, cliBox };
}

/** What the panel's module holds and does; `S` is the plugin's `Strings`. */
export interface PanelHooks<S> {
  /** The plugin's name, for the log of a failed refresh. */
  name: string;
  /** The plugin's words in a locale. */
  strings(locale: string): S;
  setStrings(s: S): void;
  columns(): number;
  setColumns(columns: number): void;
  /** Draws the whole panel again. */
  redraw(): void;
  /** Reads every source. */
  readAll: () => Promise<void>;
  /** The columns when the Dashboard's context says none; 2 by default. */
  defaultColumns?: number;
  /** Starts the reads again by itself, instead of the refresher that follows the setting. */
  startReads?: (read: () => Promise<void>) => void;
}

/** Starts the panel: redraws on a new width or locale, reads when shown, then again by itself. */
export function startPanel<S extends { locale: string }>(h: PanelHooks<S>): void {
  onContext((context) => {
    const next = columnsOf(context, h.defaultColumns);
    if (next === h.columns()) return;
    h.setColumns(next);
    h.redraw();
  });
  onEnvironmentChange(({ locale }, changed) => {
    if (!changed.includes("locale")) return;
    h.setStrings(h.strings(locale));
    h.redraw();
  });
  onInit(async (context, init) => {
    h.setStrings(h.strings(init.locale));
    h.setColumns(columnsOf(context, h.defaultColumns));
    h.redraw();
    if (h.startReads) h.startReads(h.readAll);
    else startRefresher(h.name, h.readAll, () => undefined);
    await h.readAll();
  });
}
