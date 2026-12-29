// The Dashboard panel of a key-based provider plugin (`dashboard.panel` `status`, titled as the
// provider): the provider's state, whether a key was found and where, how many models it offers
// and its default model (the balanced tier's), in a view the Dashboard hosts in a `ui-slot`. It
// draws only its content (the Dashboard draws the frame and the title) and never sees the layout.
// One column stacks the facts; two or more set them in a key-value list beside the state. A
// missing key says where to set it; a key the provider refused, where to replace it. `config` is
// not read: the panel has no setting. Read on start and every minute while shown (what the core
// holds: no network, no Detect). A plugin's `views/panel.ts` calls `startPanel` with what it is.

import { ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, poller, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { KeyedProvider } from "./plugin.ts";
import type { ProviderPluginStatus } from "./types.ts";
import { Region, failedPlace, readWorked, inOrder, keyBadge, keyLine, loading, readStatus, stateBadge, updatedLine, type Source } from "./draw.ts";
import { columnsOf, defaultModel, modelLabel } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

const EVERY_MS = 60_000;

/** One panel's state. */
interface Panel {
  s: Strings;
  columns: number;
  status: Source<ProviderPluginStatus>;
  page: { root: ElementNode; box: Region } | null;
  /** Retry of a failed read: the state read again. */
  retry: () => void;
}

const narrow = (panel: Panel) => panel.columns <= 1;

function facts(panel: Panel, st: ProviderPluginStatus): ElementNode {
  const { s } = panel;
  const model = defaultModel(st);
  const fact = (label: string, value: string, mono = false) => el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, [value]);
  const named = model === null ? null : modelLabel(st, model);
  return el("ui-kv", { label: s.t("title"), layout: narrow(panel) ? "stacked" : "inline" }, [
    fact(s.t("modelCount"), s.plural("models", st.models.length)),
    named === null ? fact(s.t("defaultModel"), s.t("none")) : fact(s.t("defaultModel"), named, named === model),
  ]);
}

function body(panel: Panel): ElementNode {
  const { s, status } = panel;
  if (status.state === "loading") return loading(s);
  // A failed read: the toast, and the muted line with Retry in its place.
  if (status.state === "failed") return failedPlace(s, status.reason, panel.retry);
  readWorked(s);
  const st = status.value;
  const badge = keyBadge(st, s);
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, [stateBadge(st, s), ...(badge ? [badge] : [])])];
  const pointer = keyLine(st, s);
  if (pointer) parts.push(pointer);
  parts.push(facts(panel, st));
  if (st.detectedAt !== null && !narrow(panel)) parts.push(updatedLine(s.locale, st.detectedAt));
  return el("ui-stack", { gap: 2 }, parts);
}

const drawBox = (panel: Panel): MutationRecord[] => (panel.page ? panel.page.box.fill(body(panel)) : []);

/** Starts `plugin`'s panel: to call once, from the view's module. */
export function startPanel(plugin: KeyedProvider): void {
  const panel: Panel = { s: strings(plugin, "en"), columns: 1, status: { state: "loading" }, page: null, retry: () => undefined };

  /** Draws the whole panel again (a new width or locale). */
  function redraw(): void {
    const out: MutationRecord[] = panel.page ? [remove(ROOT_ID, 0)] : [];
    const box = new Region({});
    // No link to the tab: it is hidden until its "Show the tab" setting is on.
    panel.page = { root: el("ui-stack", { gap: 3 }, [box.node]), box };
    out.push(insert(ROOT_ID, 0, panel.page.root), ...drawBox(panel));
    send(...out);
  }

  const take = inOrder((v: Source<ProviderPluginStatus>) => {
    panel.status = v;
    send(...drawBox(panel));
  });
  panel.retry = () => { void take(readStatus(plugin, false)); };

  onContext((context) => {
    const next = columnsOf(context);
    if (next === panel.columns) return;
    panel.columns = next;
    redraw();
  });

  onEnvironmentChange(({ locale }, changed) => {
    if (!changed.includes("locale")) return;
    panel.s = strings(plugin, locale);
    redraw();
  });

  onInit(async (context, init) => {
    panel.s = strings(plugin, init.locale);
    panel.columns = columnsOf(context);
    redraw();
    poller<void>({
      read: () => take(readStatus(plugin, false)),
      onAnswer: () => undefined,
      onError: (e) => { console.error("%s: the read failed", plugin.id, e); },
      everyMs: EVERY_MS,
      readOnStart: false,
    }).start();
    await take(readStatus(plugin, false));
  });
}
