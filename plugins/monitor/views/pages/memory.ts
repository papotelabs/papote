// The Memory page of the Monitor tab (wiki: Monitor plugin › The tab; mockup monitor-plugin#memory):
// the processes' memory over the range stacked by kind, with the peak and a legend that hides a
// kind; the top consumers now with their change over the range, each opening in Processes; the
// computer's memory and Papote's share of it. While the memory alert holds, a note above says so
// and links to its culprit (memory/alert.ts); the chart can scale to the alert's bar.
// Under them, what each conversation holds (memory/conversations.ts), while Agents are counted.
//
// Which kinds are hidden, and the scale, are no address's: they are a way of looking at the chart,
// kept past a page change and a restart (shared/kept.ts), as the Processes page keeps its
// collapsed parents.

import { el, send } from "@papote/plugin/view";
import type { Kind } from "../shared/answers.ts";
import { keptHidden, keptToAlert } from "../shared/kept.ts";
import type { Drawn } from "../shared/live.ts";
import type { Page, PageEnv } from "../shared/page.ts";
import { memoryAlert } from "./memory/alert.ts";
import { byKindCard } from "./memory/byKind.ts";
import { Changes } from "./memory/changes.ts";
import { consumersCard } from "./memory/consumers.ts";
import { conversationsCard } from "./memory/conversations.ts";
import { memoryWords } from "./memory/strings.ts";

function build(env: PageEnv): Drawn<PageEnv> {
  const w = memoryWords(env.formats.locale);
  let lastEnv = env;
  const redraw = () => { send(...update(lastEnv)); };
  const hidden = new Set<Kind>(keptHidden.get());
  const scale = { toAlert: keptToAlert.get() };
  // The person hid a kind or changed the scale: kept, then drawn.
  const chosen = () => {
    keptHidden.set([...hidden]);
    keptToAlert.set(scale.toAlert);
    redraw();
  };
  const chart = byKindCard(w, { hidden, scale, redraw: chosen });
  const alert = memoryAlert(w);
  const top = consumersCard(w, new Changes(redraw));
  // No cap: a native backend cannot read the workspace's claudeMaxMemoryMb (settings.get answers
  // the plugin's own settings only), so the card has no bar against it.
  const conversations = conversationsCard(w, null);
  // Two columns, the chart the wider, folded to one at compact width by the grid itself; the
  // conversations across the page under them.
  const node = el("ui-stack", { gap: 3 }, [
    alert.node,
    el("ui-grid", { columns: 5, gap: 3, label: w.t("page") }, [
      el("ui-grid-cell", { column: 1, row: 1, columns: 3 }, [chart.node]),
      el("ui-grid-cell", { column: 4, row: 1, columns: 2 }, [top.node]),
    ]),
    conversations.node,
  ]);
  function update(e: PageEnv) {
    lastEnv = e;
    return [...alert.update(e), ...chart.update(e), ...top.update(e), ...conversations.update(e)];
  }
  return { node, update };
}

export const memoryPage: Page = { sources: ["history", "alerts"], build };
