// What the Git plugin's three Dashboard panels share (`dashboard.panel` `branch`, `pulls`,
// `worktrees`; views/panels/*.ts). The Dashboard hosts each in a `ui-slot`, in its own worker: it
// draws only its content, never a frame or a heading, and never sees the dashboard's data.
//
// - **Reads.** One read through a poller: at once, again when the panel is shown after being
//   hidden, on the plugin's own view events (`changes`, `branch`: a write, a commit, a push, a
//   worktree made or ended), and on a slow timer while shown (Git does not watch the folder). Never
//   two reads at once: an event during a read asks for one more after it.
// - **Draws** only when what it shows changed (a signature of the words, the size and the answer).
// - Of the context (`instance`, `dashboard`, `columns`, `rows`, `config`) only `columns` is read;
//   the panels have no setting.

import {
  ROOT_ID, el, insert, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send,
  type ElementNode, type Outcome,
} from "@papote/plugin/view";
import { columnsOf } from "./model.ts";
import { panelWords, type Key, type PanelWords } from "./strings.ts";

/** What a panel draws with, besides its answer. */
export interface Frame {
  w: PanelWords;
  columns: number;
  size: string;
  /** Reads again now (Try again). */
  retry: () => void;
}

export interface PanelSpec<T> {
  /** One read of what the panel shows: its checked answer, or why not. */
  read(w: PanelWords): Promise<Outcome<T>>;
  /** The wait between two reads while shown, from the end of the last. */
  everyMs: number;
  /** The view events that read again, each unless `wanted` says no (the notice of the panel's own read). */
  events: readonly string[];
  wanted?(name: string, data: unknown, last: T | null): boolean;
  /** The words while the first answer is awaited. */
  loading: Key;
  /** The content of an answer. */
  body(value: T, frame: Frame): ElementNode;
}

/** The Try again state of a read that failed. */
export function problemNode(reason: string, frame: Frame): ElementNode {
  return el("ui-error-state", { title: frame.w.t("problem", { reason }), retryLabel: frame.w.t("tryAgain") }, [], { retry: frame.retry });
}

/** Starts a panel: call once, from the view's entry module. */
export function startPanel<T>(spec: PanelSpec<T>): void {
  let w = panelWords("en");
  let size = "regular";
  let columns = 1;
  let value: T | null = null;
  let problem: string | null = null;
  let started = false;
  let drawn: string | null = null;

  const frame = (): Frame => ({ w, columns, size, retry: () => { poll.refresh(); } });

  function body(): ElementNode {
    if (problem !== null) return problemNode(problem, frame());
    // The title says it: a spinner's label is visible text too, so it has none here.
    if (value === null) return el("ui-empty", { title: w.t(spec.loading) }, [el("ui-spinner", {})]);
    return spec.body(value, frame());
  }

  function draw(): void {
    if (!started) return;
    const sig = JSON.stringify([w.locale, columns, size, problem, value]);
    if (sig === drawn) return;
    const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
    drawn = sig;
    records.push(insert(ROOT_ID, 0, body()));
    send(...records);
  }

  const poll = poller<Outcome<T>>({
    read: () => spec.read(w),
    onAnswer: (outcome) => {
      if (outcome.ok) {
        value = outcome.value;
        problem = null;
      } else problem = outcome.reason;
      draw();
    },
    everyMs: spec.everyMs,
  });

  onInit((context, init) => {
    w = panelWords(init.locale);
    size = init.size;
    columns = columnsOf(context);
    started = true;
    draw();
    poll.start();
  });

  onContext((context) => {
    columns = columnsOf(context);
    draw();
  });

  onEnvironmentChange((environment) => {
    w = panelWords(environment.locale);
    size = environment.size;
    draw();
  });

  for (const name of spec.events) {
    onViewEvent(name, (data) => {
      if (spec.wanted === undefined || spec.wanted(name, data, value)) poll.refresh();
    });
  }

  onDispose(() => {
    poll.stop();
  });
}
