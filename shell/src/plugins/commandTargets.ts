// A view's `command` messages and the rich widgets that take them (runtime.ts): a command for a
// node whose widget is drawn runs at once; one for a widget not drawn yet waits for it (at most
// MAX_WAITING_COMMANDS per node), and goes with its node when the node is removed first.

import type { RefusalCode } from "./protocol";
import type { ViewTree } from "./tree";

/**
 * A rich widget drawn for a node (`ui-code-editor`, `ui-diff`, `ui-log`, `ui-terminal`): it takes the view's `command` messages.
 * Answers false for a name it does not know (refused with `bad-command`).
 */
export type CommandTarget = (name: string, args: Record<string, unknown>) => boolean;

/** The tags whose node takes commands; a command for one not drawn yet waits for it. */
const COMMAND_TAGS: ReadonlySet<string> = new Set(["ui-code-editor", "ui-diff", "ui-log", "ui-terminal", "ui-slot"]);
/** Commands kept per node while its widget is not drawn yet. */
const MAX_WAITING_COMMANDS = 32;

export class CommandTargets {
  /** The widgets drawn, by node id, and the commands that came before theirs was. */
  private readonly targets = new Map<string, CommandTarget>();
  private readonly waiting = new Map<string, { name: string; args: Record<string, unknown> }[]>();

  constructor(
    private readonly tree: ViewTree,
    private readonly refuse: (node: string, code: RefusalCode, message: string) => void,
  ) {}

  /** A widget is drawn for `node`: it gets the commands that waited for it. Call the answer when it goes. */
  register(node: string, target: CommandTarget): () => void {
    this.targets.set(node, target);
    const waiting = this.waiting.get(node) ?? [];
    this.waiting.delete(node);
    for (const c of waiting) this.run(node, c.name, c.args);
    return () => { if (this.targets.get(node) === target) this.targets.delete(node); };
  }

  /** A view's `command`: run, kept for the widget to come, or refused for a node that takes none. */
  command(node: string, name: string, args: Record<string, unknown>): void {
    const el = this.tree.nodes[node];
    if (el?.kind !== "element" || !COMMAND_TAGS.has(el.tag)) {
      this.refuse(node, "bad-command", `Node ${node} takes no commands.`);
      return;
    }
    if (this.targets.has(node)) {
      this.run(node, name, args);
      return;
    }
    const waiting = this.waiting.get(node) ?? [];
    if (waiting.length < MAX_WAITING_COMMANDS) waiting.push({ name, args });
    this.waiting.set(node, waiting);
  }

  /** A node removed before it was drawn never takes its commands: they go with it. */
  prune(): void {
    for (const node of this.waiting.keys()) {
      if (this.tree.nodes[node] === undefined) this.waiting.delete(node);
    }
  }

  private run(node: string, name: string, args: Record<string, unknown>): void {
    const target = this.targets.get(node);
    if (target && !target(name, args)) this.refuse(node, "bad-command", `Unknown command ${name}.`);
  }
}
