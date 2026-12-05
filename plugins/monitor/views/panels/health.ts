// Monitor's panel for the Dashboard (`dashboard.panel` `health`, "Papote's health"; wiki: Monitor
// plugin › The Dashboard panel, mockup monitor-plugin#dashboard). The Dashboard hosts it in a
// `ui-slot`, in its own worker: it draws only its content, never a frame or a heading.
//
// - `init` gives `slot: "dashboard.panel"` and the context `{ instance, dashboard, columns, rows,
//   config }`. `config.rows` picks which of CPU, memory and disk it shows (all three when absent),
//   read as untrusted (health/model.ts `readContext`); the panel has no control to change it.
// - One column (or a compact box): the sparklines span 10 minutes. From two: an hour, and each
//   row names its top consumer.
// - Polling (health/poll.ts): `alerts` every 10 s, the usage every 60 s, so the panel never keeps
//   the backend's sampler fast; paused while hidden.
// Bundled into dist/panels/health.js by `pnpm build`.

import { ROOT_ID, call, insert, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, remove, send, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { formats, type Formats } from "../shared/format.ts";
import { sharedWords, type SharedWords } from "../shared/strings.ts";
import type { Drawn } from "../shared/live.ts";
import { buildPanel, type PanelEnv } from "./health/draw.ts";
import { rangeFor, readContext, type PanelContext } from "./health/model.ts";
import { PanelPoller, sourcesFor } from "./health/poll.ts";
import { healthWords, type HealthWords } from "./health/strings.ts";

let words: HealthWords = healthWords("en");
let shared: SharedWords = sharedWords("en");
let format: Formats = formats("en");
let ctx: PanelContext = readContext({});
let size: ViewSize = "regular";
let poller: PanelPoller | null = null;
let mounted: { key: string; drawn: Drawn<PanelEnv> } | null = null;
let scheduled = false;

/** The columns the panel draws for: one in a compact box, whatever the dashboard gave it. */
const columns = (): number => (size === "compact" ? 1 : ctx.columns);

function env(): PanelEnv | null {
  if (!poller) return null;
  return { state: poller.state, words, shared, formats: format, columns: columns(), now: Math.floor(Date.now() / 1000) };
}

/** The tree is built again only when its shape changes: the locale, the width class or the rows. */
function records(e: PanelEnv): MutationRecord[] {
  const key = `${words.locale}:${String(columns() >= 2)}:${ctx.rows.join(",")}`;
  if (mounted?.key === key) return mounted.drawn.update(e);
  const out: MutationRecord[] = mounted ? [remove(ROOT_ID, 0)] : [];
  const drawn = buildPanel(e, ctx.rows);
  mounted = { key, drawn };
  out.push(insert(ROOT_ID, 0, drawn.node), ...drawn.update(e));
  return out;
}

/** Draws what changed, once per turn of the event loop. */
function draw(): void {
  if (scheduled) return;
  scheduled = true;
  queueMicrotask(() => {
    scheduled = false;
    const e = env();
    if (e) send(...records(e));
  });
}

function useContext(context: Record<string, unknown>): void {
  ctx = readContext(context);
  poller?.setRange(rangeFor(columns()));
  poller?.want(sourcesFor(ctx.rows));
  draw();
}

onInit((context, init) => {
  words = healthWords(init.locale);
  shared = sharedWords(init.locale);
  format = formats(init.locale);
  ctx = readContext(context);
  size = init.size;
  poller = new PanelPoller(
    { call: (h, a) => call(h, a), setTimer: (fn, ms) => setTimeout(fn, ms), clearTimer: (t) => { clearTimeout(t as ReturnType<typeof setTimeout>); } },
    rangeFor(columns()),
    draw,
  );
  poller.want(sourcesFor(ctx.rows));
  draw();
});

onContext(useContext);

onEnvironmentChange((environment, changed) => {
  if (changed.includes("size")) {
    size = environment.size;
    poller?.setRange(rangeFor(columns()));
  }
  if (changed.includes("locale")) {
    words = healthWords(environment.locale);
    shared = sharedWords(environment.locale);
    format = formats(environment.locale);
  }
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
