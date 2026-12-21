// What every Monitor panel's entry file (views/panels/<id>.ts) runs: the view's lifecycle in its
// worker. The Dashboard hosts each panel in a `ui-slot`, in its own worker; a panel draws only its
// content, never a frame or a heading.
//
// - `init` gives `slot: "dashboard.panel"` and the context `{ instance, dashboard, columns, rows,
//   config }`, read as untrusted (health/model.ts `readContext`).
// - One column: the sparklines span 10 minutes. From two: an hour, and each row names its top
//   consumer. Decided on the dashboard's `columns` alone, never on the view's size class: a panel
//   at Half or Three quarters width is a compact box too (under 768 px), and its rows wrap.
// - Polling (health/poll.ts): only the sources the panel's spec asks for, at the panel cadences;
//   paused while hidden, stopped on dispose.
// - The tree is built again only when its shape changes (the locale, one column or more, or the
//   spec's `shape`); otherwise each change sends only what changed, once per turn of the event loop.

import { ROOT_ID, call, insert, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, remove, send, type MutationRecord } from "@papote/plugin/view";
import { formats, type Formats } from "../../shared/format.ts";
import type { Drawn } from "../../shared/live.ts";
import { sharedWords, type SharedWords } from "../../shared/strings.ts";
import { isWide, rangeFor, readContext, type PanelContext } from "../health/model.ts";
import { PanelPoller, type PanelSource } from "../health/poll.ts";
import { healthWords, type HealthWords } from "../health/strings.ts";
import type { PanelEnv } from "./env.ts";

/** What makes one panel: what it reads, its tree, and what of its context changes the tree's shape. */
export interface PanelSpec {
  sources(ctx: PanelContext): readonly PanelSource[];
  build(env: PanelEnv, ctx: PanelContext): Drawn<PanelEnv>;
  /** The part of the context the tree is built for, beyond the locale and the width; none when absent. */
  shape?(ctx: PanelContext): string;
}

/** Runs the panel `spec` in this worker: registers its lifecycle handlers. */
export function runPanel(spec: PanelSpec): void {
  let words: HealthWords = healthWords("en");
  let shared: SharedWords = sharedWords("en");
  let format: Formats = formats("en");
  let ctx: PanelContext = readContext({});
  let poller: PanelPoller | null = null;
  let mounted: { key: string; drawn: Drawn<PanelEnv> } | null = null;
  let scheduled = false;

  /** The columns the panel draws for: the dashboard's, whatever the size class of its box. */
  const columns = (): number => ctx.columns;

  const setLocale = (locale: string): void => {
    words = healthWords(locale);
    shared = sharedWords(locale);
    format = formats(locale);
  };

  const records = (e: PanelEnv): MutationRecord[] => {
    const key = `${words.locale}:${String(isWide(columns()))}:${spec.shape?.(ctx) ?? ""}`;
    if (mounted?.key === key) return mounted.drawn.update(e);
    const out: MutationRecord[] = mounted ? [remove(ROOT_ID, 0)] : [];
    const drawn = spec.build(e, ctx);
    mounted = { key, drawn };
    out.push(insert(ROOT_ID, 0, drawn.node), ...drawn.update(e));
    return out;
  };

  const draw = (): void => {
    if (scheduled) return;
    scheduled = true;
    queueMicrotask(() => {
      scheduled = false;
      if (!poller) return;
      const e: PanelEnv = { state: poller.state, words, shared, formats: format, columns: columns(), now: Math.floor(Date.now() / 1000) };
      send(...records(e));
    });
  };

  onInit((context, init) => {
    setLocale(init.locale);
    ctx = readContext(context);
    poller = new PanelPoller(
      { call: (h, a) => call(h, a), setTimer: (fn, ms) => setTimeout(fn, ms), clearTimer: (t) => { clearTimeout(t as ReturnType<typeof setTimeout>); } },
      rangeFor(columns()),
      draw,
    );
    poller.want(spec.sources(ctx));
    draw();
  });

  onContext((context) => {
    ctx = readContext(context);
    poller?.setRange(rangeFor(columns()));
    poller?.want(spec.sources(ctx));
    draw();
  });

  // The size class changes nothing the panel draws (its rows wrap); only the locale rebuilds it.
  onEnvironmentChange((environment, changed) => {
    if (changed.includes("locale")) setLocale(environment.locale);
    draw();
  });

  onVisibilityChange((visible) => {
    if (visible) poller?.resume();
    else poller?.pause();
  });

  onDispose(() => {
    poller?.dispose();
    poller = null;
  });
}
