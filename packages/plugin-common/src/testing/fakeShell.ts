// A stand-in for the shell, to run a plugin's view in a test: it applies the view's records to a
// tree as the shell's `plugins/tree.ts` does (a record naming a node the tree does not hold is
// refused, `bad-node`), answers the view's `call`s with the test's handlers (a stand-in backend) and
// its `config` (`saveConfig`) with the test's host, keeps every message and record the view sent,
// and sends `init`, `context`, events and notices as the shell would.
//
// A plugin's own `test/fakeShell.ts` extends it: it says how its view is `init`ed and given its
// `context`, and adds what only that view needs (hooks: `onMessage`, `afterRecords`, `failure`).
//
// It answers the view's own store (`viewState`, `keptState()`) from `kept`, a map of key to value as
// Papote keeps it: a test preloads it before `init` (`shell.kept.set("list.sort", "date")`), reads
// what the view wrote with `shell.kept.get(key)` (a key set to its default is removed), and makes the
// read or every write fail with `keptReadFails` or `keptWriteFails`. A subclass whose `onMessage`
// takes `state-get` or `state-set` answers them itself instead.
//
// It answers `unsavedDocuments()` (`unsaved-docs`) at once with `unsavedDocs`, empty unless a test
// sets it before `init`, and `forgetUnsavedDocument()` (`unsaved-forget`) by removing that `doc` from
// `unsavedDocs` and adding it to `unsavedForgotten`; a subclass whose `onMessage` takes either
// answers it itself.

export type Props = Record<string, unknown>;

/** A node as the view sends it in an `insert` record. */
export interface WireNode {
  id: string;
  kind: "element" | "text";
  tag?: string;
  data?: string;
  props?: Props;
  events?: string[];
  children?: WireNode[];
}

/** A node as the shell's tree holds it: its children by id. */
export interface Node {
  id: string;
  kind: "element" | "text";
  tag: string;
  data: string;
  props: Props;
  events: string[];
  children: string[];
}

export type ShellRecord =
  | { op: "insert"; parent: string; index: number; node: WireNode }
  | { op: "remove"; parent: string; index: number }
  | { op: "text"; id: string; data: string }
  | { op: "prop"; id: string; name: string; value: unknown };

/** A message the view posts to the shell. */
export interface Message {
  t: string;
  records?: ShellRecord[];
  id?: number;
  handler?: string;
  args?: Record<string, unknown>;
  config?: Record<string, unknown>;
  [k: string]: unknown;
}

/** A stand-in backend method: answers a `call`'s args, or throws. */
export type Handler = (args: Record<string, unknown>) => unknown;

/** The host's answer to a `saveConfig`: nothing when saved, else the error the view gets. */
export type ConfigHost = (config: Record<string, unknown>) => { code: string; message: string } | undefined;

type Listener = (e: { data: unknown }) => void;

/**
 * `M` is how a test reads the messages the view sent (`messages`): `unknown` unless the plugin's
 * fake says more.
 */
export class FakeShell<M = unknown> {
  readonly nodes = new Map<string, Node>([["~", { id: "~", kind: "element", tag: "ui-root", data: "", props: {}, events: [], children: [] }]]);
  /** Records the shell refused, with why. */
  readonly refused: string[] = [];
  /** Every message the view sent, in order. */
  readonly messages: M[] = [];
  /** Every record the view sent, in order. */
  readonly records: ShellRecord[] = [];
  /** Every `call` the view made, in order. */
  readonly calls: { handler: string; args: Record<string, unknown> }[] = [];
  /** Every `config` the view saved, in order. */
  readonly configs: Record<string, unknown>[] = [];
  readonly handlers: Record<string, Handler>;
  /** The view's own store (`viewState`) by key, as Papote keeps it: preload it, read it back. */
  readonly kept = new Map<string, unknown>();
  /** Each `state-get` fails, as when Papote cannot read the store. */
  keptReadFails = false;
  /** Each `state-set` fails and changes nothing. */
  keptWriteFails = false;
  /** What `unsavedDocuments()` answers: the view's documents holding unsaved edits (`UnsavedDocument`s). */
  unsavedDocs: { doc: string; path?: string; loaded: boolean }[] = [];
  /** Every `doc` the view dropped with `forgetUnsavedDocument()`, in order. */
  readonly unsavedForgotten: string[] = [];
  /** What `text` puts between the pieces of text under a node. */
  protected textSeparator = " ";
  /** Whether `settle` waits for a `call`'s handler to answer (a test may hold one on purpose). */
  protected settleWaitsForCalls = true;
  /** How many quiet turns of the timer queue in a row `settle` waits for before it returns. */
  protected settleQuietTurns = 5;
  protected listener: Listener | null = null;
  protected pending = 0;
  private readonly host: ConfigHost;

  constructor(handlers: Record<string, Handler> = {}, host: ConfigHost = () => undefined) {
    this.handlers = handlers;
    this.host = host;
  }

  /** Makes `globalThis` the view's worker scope, talking to this shell. */
  install(): void {
    const scope = globalThis as unknown as { postMessage: (m: unknown) => void; addEventListener: (t: string, fn: Listener) => void };
    scope.postMessage = (m) => this.receive(m as Message);
    scope.addEventListener = (_t, fn) => {
      this.listener = fn;
    };
  }

  /** Sends the view a message, later, as the shell would. */
  post(data: unknown): void {
    this.pending += 1;
    setTimeout(() => {
      this.pending -= 1;
      this.listener?.({ data });
    }, 0);
  }

  /** Sends the view `init` for `slot` with its `context`. */
  protected initView(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.post({ t: "init", api: 1, slot, context, theme: { mode: "light", tokens: {} }, locale, size });
  }

  /** Sends the view its new `context`. */
  protected sendContext(context: Record<string, unknown>): void {
    this.post({ t: "context", context });
  }

  /** The person (or the shell's widget) sends event `name` from `node`. */
  event(node: Node, name: string, payload: unknown = null): void {
    this.post({ t: "event", node: node.id, name, payload });
  }

  /** The plugin's command ran: the shell sends its running views the notice. */
  viewEvent(name: string, data: unknown = null): void {
    this.post({ t: "view-event", name, data });
  }

  /**
   * A turn of the workspace ended: sent as the shell would, only while the view watches turns (its
   * latest `watch-turns` said `on: true`). Answers whether it was sent.
   */
  turnEnded(conversation: string, outcome: "completed" | "closed" | "stopped" = "completed"): boolean {
    const watching = this.sent("watch-turns").at(-1)?.on === true;
    if (watching) this.post({ t: "turn-ended", conversation, outcome });
    return watching;
  }

  /** Waits until neither side has anything left to say. */
  async settle(): Promise<void> {
    for (let quiet = 0; quiet < this.settleQuietTurns; ) {
      await new Promise((r) => setTimeout(r, 0));
      quiet = this.pending === 0 ? quiet + 1 : 0;
    }
  }

  /** The nodes in the tree, depth first from `from`. */
  *walk(from = "~"): Generator<Node> {
    const node = this.nodes.get(from);
    if (!node) return;
    yield node;
    for (const c of node.children) yield* this.walk(c);
  }

  /** Every element of `tag` in the tree (in the order they were made), optionally with `props` matching. */
  all(tag: string, props: Props = {}): Node[] {
    return [...this.nodes.values()].filter((n) => n.tag === tag && Object.entries(props).every(([k, v]) => n.props[k] === v));
  }

  /** The first element of `tag` (satisfying `where`); throws when there is none. */
  find(tag: string, where: (n: Node) => boolean = () => true): Node {
    const found = this.all(tag).find(where);
    if (!found) throw new Error(`no ${tag} in the tree`);
    return found;
  }

  /** The one element of `tag` with `props` matching; throws unless there is exactly one. */
  one(tag: string, props: Props = {}): Node {
    const found = this.all(tag, props);
    if (found.length !== 1) throw new Error(`${found.length} ${tag} ${JSON.stringify(props)} in the tree`);
    return found[0] as Node;
  }

  /** The text under a node (the whole page by default), its pieces joined by `textSeparator`. */
  text(node: Node = this.nodes.get("~") as Node): string {
    return this.textOf(node);
  }

  /** The text under a node, its pieces joined by `textSeparator`. */
  textOf(node: Node): string {
    if (node.kind === "text") return node.data;
    return node.children
      .map((c) => this.nodes.get(c))
      .filter((n): n is Node => n !== undefined)
      .map((n) => this.textOf(n))
      .filter((s) => s !== "")
      .join(this.textSeparator);
  }

  /** The element with this text, of this tag. */
  byText(tag: string, text: string): Node {
    const found = this.all(tag).filter((n) => this.textOf(n) === text);
    if (found.length !== 1) throw new Error(`${found.length} ${tag} reading "${text}"`);
    return found[0] as Node;
  }

  /** The messages of type `t` the view sent. */
  sent(t: string): Message[] {
    return (this.messages as unknown as Message[]).filter((m) => m.t === t);
  }

  /** A message the base does not know (`call`, `config`, `mutations`): true when the subclass took it. */
  protected onMessage(_message: Message): boolean {
    return false;
  }

  /** Called after each `mutations` message was applied. */
  protected afterRecords(): void {
    // Nothing by default: a subclass reacts here.
  }

  /** How a failed `call` reaches the view. */
  protected failure(e: unknown): { code: string | number; message: string } {
    return { code: -32000, message: e instanceof Error ? e.message : String(e) };
  }

  protected receive(message: Message): void {
    this.messages.push(message as unknown as M);
    if (message.t === "call") return this.answer(message);
    if (message.t === "config") return this.saveConfig(message);
    // `openExternal` and `copyText`: done, as after the person's press, unless a subclass answers
    // them itself; a test reads them with `sent("open-external")` and `sent("copy-text")`.
    if (message.t === "open-external" || message.t === "copy-text") {
      if (!this.onMessage(message)) this.post({ t: "result", id: message.id, ok: true, value: null });
      return;
    }
    // `proposeConversation` (a new id, `c_fake<n>`) and `notify`: done, unless a subclass answers them
    // itself; a test reads them with `sent("propose")` and `sent("notify")`.
    if (message.t === "propose" || message.t === "notify") {
      const value = message.t === "propose" ? { conversation: `c_fake${this.sent("propose").length}` } : null;
      if (!this.onMessage(message)) this.post({ t: "result", id: message.id, ok: true, value });
      return;
    }
    // `startConversations`: the person pressed Start (ids `c_fakestart<request>_<index>`, titles as given or the task's
    // first 40 characters), unless a subclass answers it itself (a Cancel: `declined`); read with `sent("start")`.
    if (message.t === "start") {
      const asked = message.conversations as { title?: string; task: string }[];
      const started = asked.map((c, i) => ({ id: `c_fakestart${message.id}_${i}`, title: c.title ?? c.task.slice(0, 40) }));
      if (!this.onMessage(message)) this.post({ t: "result", id: message.id, ok: true, value: { started } });
      return;
    }
    // `approveAutomation`, `runAutomation` and `revokeAutomation`: done, as within the person's press
    // (the state approved with the hash asked, a run started), unless a subclass answers them itself
    // (a stale hash: `changed-since-shown`); a test reads them with `sent("automation")`.
    if (message.t === "automation") {
      const state = { key: message.key, approved: true, hash: message.hash };
      const value = message.act === "revoke" ? null : message.act === "run" ? { state, started: true } : { state };
      if (!this.onMessage(message)) this.post({ t: "result", id: message.id, ok: true, value });
      return;
    }
    if (message.t === "state-get" || message.t === "state-set") {
      if (!this.onMessage(message)) this.answerState(message);
      return;
    }
    if (message.t === "unsaved-docs") {
      if (!this.onMessage(message)) this.post({ t: "result", id: message.id, ok: true, value: { docs: this.unsavedDocs.map((d) => ({ ...d })) } });
      return;
    }
    if (message.t === "unsaved-forget") {
      if (this.onMessage(message)) return;
      const doc = typeof message.doc === "string" ? message.doc : "";
      this.unsavedDocs = this.unsavedDocs.filter((d) => d.doc !== doc);
      this.unsavedForgotten.push(doc);
      this.post({ t: "result", id: message.id, ok: true, value: null });
      return;
    }
    if (message.t !== "mutations" || !message.records) {
      this.onMessage(message);
      return;
    }
    for (const r of message.records) {
      this.records.push(r);
      const why = this.apply(r);
      if (why) this.refused.push(why);
    }
    this.afterRecords();
  }

  private saveConfig(m: Message): void {
    const config = m.config ?? {};
    this.configs.push(config);
    const error = this.host(config);
    this.post(error ? { t: "result", id: m.id, ok: false, error } : { t: "result", id: m.id, ok: true, value: null });
  }

  /** Answers `state-get` and `state-set` from `kept`; a value goes as its JSON, as the shell's does. */
  private answerState(m: Message): void {
    const fails = m.t === "state-get" ? this.keptReadFails : this.keptWriteFails;
    if (fails) {
      this.post({ t: "result", id: m.id, ok: false, error: { code: "unavailable", message: "the store cannot be reached" } });
      return;
    }
    if (m.t === "state-get") {
      const keys = Array.isArray(m.keys) ? m.keys.filter((k): k is string => typeof k === "string") : [...this.kept.keys()];
      const values = Object.fromEntries(keys.filter((k) => this.kept.has(k)).map((k) => [k, JSON.parse(JSON.stringify(this.kept.get(k))) as unknown]));
      this.post({ t: "result", id: m.id, ok: true, value: { values } });
      return;
    }
    if (typeof m.key === "string") {
      if (m.value === null || m.value === undefined) this.kept.delete(m.key);
      else this.kept.set(m.key, JSON.parse(JSON.stringify(m.value)) as unknown);
    }
    this.post({ t: "result", id: m.id, ok: true, value: null });
  }

  private answer(m: Message): void {
    const handler = this.handlers[m.handler ?? ""];
    const args = m.args ?? {};
    this.calls.push({ handler: m.handler ?? "", args });
    if (this.settleWaitsForCalls) this.pending += 1;
    void (async () => {
      try {
        if (!handler) throw Object.assign(new Error(`no handler ${m.handler}`), { code: -32601 });
        const value = await handler(args);
        this.post({ t: "result", id: m.id, ok: true, value });
      } catch (e) {
        this.post({ t: "result", id: m.id, ok: false, error: this.failure(e) });
      } finally {
        if (this.settleWaitsForCalls) this.pending -= 1;
      }
    })();
  }

  private apply(r: ShellRecord): string | null {
    switch (r.op) {
      case "insert":
        return this.applyInsert(r);
      case "remove":
        return this.applyRemove(r);
      case "text": {
        const node = this.nodes.get(r.id);
        if (node?.kind !== "text") return `bad-node: No text ${r.id}`;
        node.data = r.data;
        return null;
      }
      case "prop": {
        const node = this.nodes.get(r.id);
        if (node?.kind !== "element") return `bad-node: No element ${r.id} (prop ${r.name})`;
        node.props[r.name] = r.value;
        return null;
      }
    }
  }

  private applyInsert(r: Extract<ShellRecord, { op: "insert" }>): string | null {
    const parent = this.nodes.get(r.parent);
    if (parent?.kind !== "element") return `bad-node: No element ${r.parent} (insert)`;
    if (r.index > parent.children.length) return `bad-record: index ${r.index} past the end of ${r.parent}`;
    const nodes = this.flatten(r.node);
    const taken = nodes.find((n) => this.nodes.has(n.id));
    if (taken) return `bad-node: The id ${taken.id} is taken`;
    for (const n of nodes) this.nodes.set(n.id, n);
    parent.children.splice(r.index, 0, r.node.id);
    return null;
  }

  private applyRemove(r: Extract<ShellRecord, { op: "remove" }>): string | null {
    const parent = this.nodes.get(r.parent);
    if (parent?.kind !== "element") return `bad-node: No element ${r.parent} (remove)`;
    const id = parent.children[r.index];
    if (id === undefined) return `bad-node: No child ${r.index} of ${r.parent}`;
    parent.children.splice(r.index, 1);
    this.drop(id);
    return null;
  }

  /** Forgets a node and what is under it. */
  protected drop(id: string): void {
    const n = this.nodes.get(id);
    this.nodes.delete(id);
    for (const c of n?.children ?? []) this.drop(c);
  }

  private flatten(w: WireNode): Node[] {
    const node: Node = {
      id: w.id,
      kind: w.kind,
      tag: w.tag ?? "",
      data: w.data ?? "",
      props: { ...w.props },
      events: [...(w.events ?? [])],
      children: (w.children ?? []).map((c) => c.id),
    };
    return [node, ...(w.children ?? []).flatMap((c) => this.flatten(c))];
  }
}
