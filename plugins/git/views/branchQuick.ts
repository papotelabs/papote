// The quick Pull and Push buttons right after the branch chip (branchView.ts draws them): Pull,
// fast-forward only, while the branch is behind its upstream; Push while it is ahead, or Publish
// for a branch with no upstream and a remote to publish to. They run what the chip's right-click
// menu runs (branchMenu.ts), so a refusal and a toast are the same. Hidden at phone width, during
// an operation, on a detached HEAD or a branch with no commit; greyed while a write is under way.

import { el, type ElementNode } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { fetchRemote } from "./branchModel.ts";
import type { Words } from "./strings.ts";

/** One quick button: what it does, its icon, its short text, and the sentence of its name and tooltip. */
export interface Quick {
  kind: "pull" | "push" | "publish";
  icon: string;
  text: string;
  label: string;
}

/** What the buttons are drawn for. `worktree`: a conversation's worktree is looked at. */
export interface QuickState {
  b: BranchesOk | null;
  compact: boolean;
  worktree: boolean;
}

/**
 * The buttons to show, Pull first. None at phone width (the bar's first row has no room for them),
 * during an operation, on a detached HEAD or an unborn branch. Publish is not offered in a
 * conversation's worktree: its branch is ended through the conversation (End and push), and the
 * button would stand beside every such chip.
 */
export function quickButtons(w: Words, { b, compact, worktree }: QuickState): Quick[] {
  if (compact || !b || b.operation !== null || b.detached || b.unborn || b.branch === null) return [];
  const out: Quick[] = [];
  const upstream = b.upstream;
  if (upstream !== null) {
    if (b.behind) out.push({ kind: "pull", icon: "arrow-down", text: String(b.behind), label: w.plural("br.quick.pull", b.behind, { upstream }) });
    if (b.ahead) out.push({ kind: "push", icon: "arrow-up", text: String(b.ahead), label: w.plural("br.quick.push", b.ahead, { upstream }) });
    return out;
  }
  const remote = fetchRemote(b);
  if (!worktree && remote) out.push({ kind: "publish", icon: "arrow-up", text: w.t("br.quick.publish"), label: w.t("br.quick.publishTip", { branch: b.branch, remote: remote.name }) });
  return out;
}

/** What a button does: the menu's Pull (fast-forward only) and Push or Publish. */
export interface QuickActs {
  pull(): void;
  push(publish: boolean): void;
}

/** A button and its tooltip, side by side in the chip's row. */
export function quickNodes(quick: Quick[], idle: boolean, acts: QuickActs): ElementNode[] {
  return quick.flatMap((q) => {
    const press = (): void => (q.kind === "pull" ? acts.pull() : acts.push(q.kind === "publish"));
    const button = el("ui-button", { size: "small", emphasis: "low", icon: q.icon, label: q.label, disabled: !idle }, [q.text], { press });
    return [button, el("ui-tooltip", { for: button.id, text: q.label })];
  });
}
