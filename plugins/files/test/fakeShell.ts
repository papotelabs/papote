// A stand-in for the shell, to run the tab view (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing), which applies the view's records to a tree as the shell's
// `plugins/tree.ts` does and answers the view's calls, with what only the Files view needs: it sends
// `range` to each `ui-tree` as the shell's virtual list does (on mount, and when its count moves the
// visible range), and has list rows, selection and the text of a node.

import { FakeShell as CommonFakeShell, type Message, type Node, type Props } from "@papote/plugin-common/testing";

export type { Handler } from "@papote/plugin-common/testing";

/** Rows a `ui-tree` asks for: the first screen. */
const SCREEN = 40;

export class FakeShell extends CommonFakeShell {
  private readonly ranges = new Map<string, string>();
  /** The views' own store (`viewState`), as Papote keeps it for the plugin; a value goes as its JSON. */
  readonly state = new Map<string, unknown>();
  /** The store cannot be read: each `viewState.get` fails, as when Papote has none for the view. */
  stateReadFails = false;

  protected override onMessage(message: Message): boolean {
    const m = message as unknown as { t: string; id: number; keys?: string[]; key?: string; value?: unknown };
    if (m.t === "state-get" && this.stateReadFails) {
      this.post({ t: "result", id: m.id, ok: false, error: { code: "unavailable", message: "no store" } });
      return true;
    }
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

  protected override textSeparator = "";
  /** Some tests hold a handler's answer on purpose, and `settle` must not wait for it. */
  protected override settleWaitsForCalls = false;
  /** Three quiet turns, not more: a test checks nothing was sent before the view's own delayed checks. */
  protected override settleQuietTurns = 3;

  init(context: Record<string, unknown> = { tab: "files", path: [], query: {} }, size = "regular", locale = "en"): void {
    this.initView("shell.tab", context, size, locale);
  }

  /** What each `ui-code-editor` last said of its buffer: whether it is unsaved, and its highest revision. */
  private readonly buffers = new Map<string, { dirty: boolean; rev: number }>();

  /**
   * An editor's `saved` comes as the shell's document sends it (shell/src/editor/document.ts,
   * session.ts): `dirty: false` first when no edit is newer than the revision saved, and no word
   * of the unsaved mark when one is (the buffer was unsaved already). A test that says `dirty:
   * false` itself, as after a save chain's transform, gets nothing more.
   */
  override event(node: Node, name: string, payload: unknown = null): void {
    if (node.tag === "ui-code-editor") {
      const said = (payload ?? {}) as { dirty?: unknown; rev?: unknown };
      const buffer = this.buffers.get(node.id) ?? { dirty: false, rev: 0 };
      this.buffers.set(node.id, buffer);
      const rev = typeof said.rev === "number" ? said.rev : buffer.rev;
      if (name === "dirty") buffer.dirty = said.dirty === true;
      if (name === "dirty" || name === "change") buffer.rev = Math.max(buffer.rev, rev);
      if (name === "saved" && buffer.dirty && rev >= buffer.rev) {
        buffer.dirty = false;
        super.event(node, "dirty", { dirty: false, rev });
      }
    }
    super.event(node, name, payload);
  }

  /**
   * The person selects row `key` of a list as the shell's list does: `select` with how
   * (`via`, `mods`) and the selection the shell now shows (that row alone, or added to with Ctrl).
   */
  select(list: Node, key: string, via: "click" | "key" | "menu" = "click", mods: { ctrl?: boolean; shift?: boolean; alt?: boolean } = {}): void {
    const index = this.rows(list).indexOf(key.split("/").pop() ?? key);
    const before = Array.isArray(list.props.selected) ? (list.props.selected as string[]) : [];
    const selected = mods.ctrl ? [...before.filter((k) => k !== key), key] : [key];
    list.props.selected = selected;
    this.event(list, "select", { key, index, via, mods: { ctrl: false, shift: false, alt: false, ...mods }, selected });
  }

  /** Every element of `tag` in the tree, in tree order. */
  override all(tag: string, props: Props = {}): Node[] {
    return [...this.walk()].filter((n) => n.tag === tag && Object.entries(props).every(([k, v]) => n.props[k] === v));
  }

  /** The labels of a list's rows the shell holds, by index. */
  rows(list: Node): string[] {
    return list.children
      .map((id) => this.nodes.get(id))
      .filter((n): n is Node => n !== undefined)
      .sort((a, b) => Number(a.props.index) - Number(b.props.index))
      .map((n) => String(n.props.label));
  }

  /** A failed call: its words, and the error's `data` when it has one, as the core passes a handler's (`{ reason }`). */
  protected override failure(e: unknown): { code: string; message: string; data?: unknown } {
    const data = typeof e === "object" && e !== null ? (e as { data?: unknown }).data : undefined;
    return data === undefined ? { code: "error", message: String(e) } : { code: "error", message: String(e), data };
  }

  protected override afterRecords(): void {
    this.askRanges();
  }

  protected override drop(id: string): void {
    this.ranges.delete(id);
    super.drop(id);
  }

  /** Each `ui-tree` asks for its first screen when mounted and when its count moves it. */
  private askRanges(): void {
    for (const n of this.walk()) {
      if (n.tag !== "ui-tree" || !n.events.includes("range")) continue;
      const to = Math.min(SCREEN, Math.max(0, Number(n.props.count ?? 0)));
      const key = `0-${to}`;
      if (this.ranges.get(n.id) === key) continue;
      this.ranges.set(n.id, key);
      this.event(n, "range", { from: 0, to, seq: 1 });
    }
  }
}
