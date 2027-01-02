// A view that awaits before it draws. `onInit`'s handler may await first (its kept values with
// `keptState().load()`, its unsaved documents, a first read) and build the view only then. What the
// shell says meanwhile about the view's surroundings would find no view to apply it to: a handler
// written as `tab?.setSize(size)` drops it, and one written as `draw()` draws before the first
// draw. So those messages (a repeated `init`: size, theme, locale, folder; `context`; `hidden`,
// `visible`; `focus`) wait, from the start of a handler that awaits to the view's first `send`, and
// are then taken in order, as if they had come right after it: the view is built from the `init` it
// was given, then told what changed since, as a view that draws at once is. Until then the view's
// `environment()`, `context()` and `visible()` say what its handlers were told, not more.
//
// They also stop waiting when the handler is done, and after INIT_HOLD_MS at most: a view that
// sends nothing, or that waits for one of them before it draws, is never stuck. Nothing waits for a
// handler that does not await, nor once the view sent anything. The answers to the view's own
// calls, its view events, `flush`, `ping` and `dispose` never wait.

/** How long the shell's messages wait at most for the view's first `send`. */
export const INIT_HOLD_MS = 5000;

/** The messages that wait: what the shell says of the view's surroundings. */
const HELD: ReadonlySet<string> = new Set(["init", "context", "hidden", "visible", "focus"]);

type Message = Record<string, unknown>;

/** What the hold needs of the view. */
export interface InitHoldHost {
  /** Takes a message that waited, as if it came now. */
  take(tag: string, data: Message): void;
  disposed(): boolean;
}

export interface InitHold {
  /** Runs `onInit`'s handler and answers what it answered; while it awaits with nothing sent, `keep` holds. */
  run(fn: () => unknown): unknown;
  /** A message from the shell. Answers true when it waits: the caller then leaves it. */
  keep(tag: string, data: Message): boolean;
  /** The view sent records: what waits is taken once the code that sent them has run on. */
  sent(): void;
}

export function createInitHold(host: InitHoldHost): InitHold {
  /** The messages waiting, oldest first; null while nothing is held back. */
  let waiting: [string, Message][] | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  /** Whether the view ever sent records: its handlers then have a view to reach. */
  let drew = false;

  /** The wait is over: the messages are taken in order, or dropped (`taken` false: the view failed). */
  function end(taken: boolean): void {
    const held = waiting;
    waiting = null;
    if (timer !== null) clearTimeout(timer);
    timer = null;
    if (held === null || !taken || host.disposed()) return;
    for (const [tag, data] of held) host.take(tag, data);
  }

  return {
    run(fn) {
      const out = fn();
      if (!(out instanceof Promise) || drew || waiting !== null) return out;
      waiting = [];
      timer = setTimeout(() => { end(true); }, INIT_HOLD_MS);
      // Its rejection still reaches the caller, which fails the view: nothing is told to a failed view.
      return out.then(
        (value: unknown) => { end(true); return value; },
        (error: unknown) => { end(false); throw error; },
      );
    },

    keep(tag, data) {
      if (waiting === null || !HELD.has(tag)) return false;
      waiting.push([tag, data]);
      return true;
    },

    sent() {
      if (drew) return;
      drew = true;
      // Not at once: the code that sent them may still put in place what it built (`tab = new Tab()`).
      if (waiting !== null) void Promise.resolve().then(() => { end(true); });
    },
  };
}
