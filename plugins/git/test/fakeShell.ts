// A stand-in for the shell, to run the Git tab (views/tab.ts) and the Changes pane (views/pane.ts)
// in a test: the common FakeShell (@papote/plugin-common/testing) with how those two views are
// `init`ed and given their context.

import { FakeShell as CommonFakeShell, type Message } from "@papote/plugin-common/testing";
import { specFaults } from "./specCheck.ts";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

/** A toast as a view sends it. */
export interface Toast {
  t: "toast";
  id: string;
  text: string;
  tone?: string;
  action?: { label: string };
}

/**
 * Loads the views once while the test file is read, so that no test pays for it. A test starts a view
 * with `vi.resetModules()` and `import()`: after the first time this only runs the modules again, but
 * the first `import` also reads and compiles every module the view imports. Under load (vitest's
 * workers all compiling at once, other packages' builds alongside) that alone took 1-2 s, and it made
 * the first test of a file time out on Windows CI. Loading here happens before any test's time limit
 * starts. `load` holds the `import()`s, written in the test file so their paths resolve from there.
 */
export async function preload(load: () => Promise<unknown>): Promise<void> {
  // A view starts when its module is imported: a shell must be in place first.
  const shell = new FakeShell();
  shell.install();
  await load();
  await shell.settle();
}

/** The timers started since a shell was last installed, and the mark of the `setTimeout` that notes them. */
let started: unknown[] = [];
const NOTED = Symbol("papote-git-test-timers");
/** The real `clearTimeout`, taken before any test fakes the timers: a fake one leaves a real timer running. */
const clearReal = globalThis.clearTimeout;

/**
 * Stops the timers the view of the shell installed before left running, and notes the ones started
 * from now on. A view outlives its test: one that waits two seconds for its write of the address to
 * come back (views/reviewAddress.ts) would else write it again into the shell of a later test.
 */
function stopEarlierTimers(): void {
  for (const timer of started) clearReal(timer as ReturnType<typeof setTimeout>);
  started = [];
  const scope = globalThis as unknown as { setTimeout: ((...args: unknown[]) => unknown) & { [NOTED]?: true } };
  const base = scope.setTimeout;
  // Noted already, unless a test's fake timers took its place since.
  if (base[NOTED] === true) return;
  scope.setTimeout = Object.assign((...args: unknown[]): unknown => {
    const timer = base(...args);
    started.push(timer);
    return timer;
  }, { [NOTED]: true as const });
}

export class FakeShell extends CommonFakeShell {
  /** The views' own store (`viewState`), as Papote keeps it for the plugin in the workspace. */
  readonly state = new Map<string, unknown>();

  /**
   * After each batch of records, what the shell would refuse of the tree (specCheck.ts) is added to
   * `refused`, which every test already expects empty: the shell drops such a node with no error.
   */
  protected override afterRecords(): void {
    for (const fault of specFaults(this.nodes)) if (!this.refused.includes(fault)) this.refused.push(fault);
  }

  override install(): void {
    stopEarlierTimers();
    super.install();
  }

  /** Answers `state-get` and `state-set` from `state`; a value goes as its JSON, as the shell's does. */
  protected override onMessage(message: Message): boolean {
    const m = message as unknown as { t: string; id: number; keys?: string[]; key?: string; value?: unknown };
    if (m.t === "state-get") {
      const keys = m.keys ?? [...this.state.keys()];
      const values = Object.fromEntries(keys.filter((k) => this.state.has(k)).map((k) => [k, JSON.parse(JSON.stringify(this.state.get(k))) as unknown]));
      this.post({ t: "result", id: m.id, ok: true, value: { values } });
      return true;
    }
    if (m.t === "state-set" && typeof m.key === "string") {
      if (m.value === null) this.state.delete(m.key);
      else this.state.set(m.key, m.value);
      this.post({ t: "result", id: m.id, ok: true, value: null });
      return true;
    }
    return false;
  }

  init(path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "git", path, query }, size);
  }

  /** `init` of a pane of the Git tab, the work area at `path`. */
  initPane(path: string[] = [], size = "compact", query: Record<string, string> = {}): void {
    this.initView("shell.pane", { pane: "changes", tab: "git", route: { tab: "git", path, query } }, size);
  }

  /** `init` of the Review pane, the work area at `path` with `query`; the pane `compact` unless `size` says. */
  initReview(path: string[] = [], query: Record<string, string> = {}, size = "compact"): void {
    this.initView("shell.pane", { pane: "review", tab: "git", route: { tab: "git", path, query } }, size);
  }

  reviewContext(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ pane: "review", tab: "git", route: { tab: "git", path, query } });
  }

  /** The toasts the view sent, in order: a failure is in the danger tone, a start neutral; one with the `id` of an earlier one replaces it on screen. */
  toasts(): Toast[] {
    return this.sent("toast") as unknown as Toast[];
  }

  /** The texts of the toasts in `tone` (every toast when left out), in order. */
  told(tone?: string): string[] {
    return this.toasts().filter((t) => tone === undefined || t.tone === tone).map((t) => t.text);
  }

  /** The person presses the button of the toast `id` (its Retry), as the shell's `toast-action`. */
  pressToast(id: string): void {
    this.post({ t: "toast-action", id });
  }

  /** The pane or tab is in front again: the shell's `focus`. */
  focus(): void {
    this.post({ t: "focus" });
  }

  /** `init` sent again with another locale, as the shell does when the person changes it. */
  relocale(locale: string, path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "git", path, query }, size, locale);
  }

  /** A failed call keeps its error's own `code` when it has one (`timeout`), as the host's does. */
  protected override failure(e: unknown): { code: string | number; message: string } {
    const base = super.failure(e);
    const code = typeof e === "object" && e !== null ? (e as { code?: unknown }).code : undefined;
    return typeof code === "string" || typeof code === "number" ? { ...base, code } : base;
  }

  /** `settle` stops waiting for answers still out: a test holds one to answer it later. */
  holdCalls(): void {
    this.settleWaitsForCalls = false;
  }

  /** The path of the tab's address last told by `context`; null before any. */
  toldPath: string[] | null = null;

  context(path: string[], query: Record<string, string> = {}): void {
    this.toldPath = path;
    this.sendContext({ tab: "git", path, query });
  }

  paneContext(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ pane: "changes", tab: "git", route: { tab: "git", path, query } });
  }
}
