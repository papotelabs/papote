// What the Git plugin's three Dashboard panels share (`dashboard.panel` `branch`, `pulls`,
// `worktrees`; views/panels/*.ts). The Dashboard hosts each in a `ui-slot`, in its own worker: it
// draws only its content, never a frame or a heading, and never sees the dashboard's data.
//
// - **Reads.** One read through a poller: at once, again when the panel is shown after being
//   hidden, on the plugin's own view events (`changes`, `branch`: a write, a commit, a push, a
//   worktree made or ended), and on a slow timer while shown (Git does not watch the folder). Never
//   two reads at once: an event during a read asks for one more after it.
// - **A read that failed** is never drawn (plugin authoring guide › Failures and starts go through
//   toasts): it is a danger toast with why and Retry, and the panel says what is missing, with
//   Retry. The reads go on by themselves, so the toast comes when the failure is new or the person
//   pressed Retry, and once more with a bell entry when the next read fails too; after that a
//   failure that repeats says nothing more.
// - **Draws** only when what it shows changed (a signature of the words, the size and the answer).
// - Of the context (`instance`, `dashboard`, `columns`, `rows`, `config`) only `columns` is read;
//   the panels have no setting.

import {
  ROOT_ID, el, fail, insert, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send,
  type ElementNode, type Outcome,
} from "@papote/plugin/view";
import { columnsOf } from "./model.ts";
import { panelWords, type Key, type PanelWords } from "./strings.ts";

/** What a panel draws with, besides its answer. */
export interface Frame {
  w: PanelWords;
  columns: number;
  size: string;
  /** Reads again now (Retry). */
  retry: () => void;
}

export interface PanelSpec<T> {
  /** The panel's own name (`branch`): its failure's toast has it in its id. */
  id: string;
  /** What the panel says is missing when its read failed (`Branch not loaded`). */
  missing: Key;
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

/** Starts a panel: call once, from the view's entry module. */
export function startPanel<T>(spec: PanelSpec<T>): void {
  let w = panelWords("en");
  let size = "regular";
  let columns = 1;
  let value: T | null = null;
  let problem: string | null = null;
  /** The reads that failed in a row, whether the person asked for the one under way, and whether the bell has the failure. */
  let failures = 0;
  let asked = false;
  let rung = false;
  let started = false;
  let drawn: string | null = null;

  const retry = (): void => {
    asked = true;
    poll.refresh();
  };
  const frame = (): Frame => ({ w, columns, size, retry });

  /** A read failed: told when it is new or was asked for, and once with a bell entry when it keeps failing. */
  function failed(reason: string): void {
    failures += 1;
    const ring = !asked && failures >= 2 && !rung;
    if (reason !== problem || asked || ring) {
      fail(w.t("problem", { what: w.t(spec.missing), reason }), { id: `git-panel-${spec.id}`, action: { label: w.t("retry"), run: retry }, lasting: ring });
    }
    rung ||= ring;
    problem = reason;
  }

  function body(): ElementNode {
    // Why is a toast: here, what is missing.
    if (problem !== null) return el("ui-empty", { title: w.t(spec.missing) }, [el("ui-button", { emphasis: "low", icon: "refresh-cw" }, [w.t("retry")], { press: retry })]);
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
        failures = 0;
        rung = false;
      } else failed(outcome.reason);
      asked = false;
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
