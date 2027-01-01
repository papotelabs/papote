// The quick Pull and Push buttons right after the branch chip (branchView.ts draws them): Pull,
// fast-forward only, while the branch is behind its upstream; Push while it is ahead, or Publish
// for a branch with no upstream and a remote to publish to. They run what the chip's right-click
// menu runs (branchMenu.ts), so a refusal and a toast are the same. Hidden at phone width, during
// an operation, on a detached HEAD or a branch with no commit; greyed while a write is under way.
// The dropdown has the same two beside Fetch (`syncButtons`), always drawn: off, each says why.

import { el, type ElementNode } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { fetchRemote } from "./branchModel.ts";
import type { Words } from "./strings.ts";

/** One quick button: what it does, its icon, its short text (none for Publish), and the sentence of its name and tooltip. */
export interface Quick {
  kind: "pull" | "push" | "publish";
  icon: string;
  text: string;
  label: string;
}

/**
 * Publish's icon. The button is the icon alone, as narrow as a `↑2`: the top bar keeps room for
 * the chip's name beside a button that narrow, and a word there left the chip its icon only.
 * Its tooltip and name say what it does.
 */
export const PUBLISH_ICON = "cloud-upload";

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
  if (!worktree && remote) out.push({ kind: "publish", icon: PUBLISH_ICON, text: "", label: w.t("br.quick.publishTip", { branch: b.branch, remote: remote.name }) });
  return out;
}

/**
 * A Pull or Push button of the dropdown (branchSync.ts draws them beside Fetch): always there,
 * off with its reason when it cannot run, so the person reads why rather than miss the button.
 */
export interface Sync {
  kind: "pull" | "push" | "publish";
  icon: string;
  /** Its words: `Pull ↓2`, `Push ↑3`, `Publish branch`, or plain `Pull` and `Push`. */
  text: string;
  /** The sentence of its name and tooltip when it can run (the quick button's); null when off. */
  label: string | null;
  /** Why it is off, in a sentence; null when it can run. */
  why: string | null;
}

/** Why neither can run, whatever the upstream: a write under way, an operation, no branch, no commit. */
function neitherWhy(w: Words, b: BranchesOk, idle: boolean): string | null {
  if (!idle) return w.t("br.sync.busy");
  if (b.operation !== null) return w.t("br.sync.operation", { operation: b.operation.kind });
  if (b.detached || b.branch === null) return w.t("br.sync.detached");
  return b.unborn ? w.t("br.sync.unborn") : null;
}

/**
 * The dropdown's Pull then Push, by the quick buttons' rules: Pull (fast-forward only) while the
 * branch is behind its upstream, Push while it is ahead, Publish for a branch with no upstream and
 * a remote to publish to. The same in a conversation's worktree, Publish included: they move the
 * worktree's own branch and switch nothing (the chip's menu offers them there too).
 */
export function syncButtons(w: Words, b: BranchesOk, idle: boolean): [Sync, Sync] {
  const pull: Sync = { kind: "pull", icon: "arrow-down", text: w.t("br.pull"), label: null, why: null };
  const push: Sync = { kind: "push", icon: "arrow-up", text: w.t("br.push"), label: null, why: null };
  const neither = neitherWhy(w, b, idle);
  const branch = b.branch ?? "HEAD";
  const upstream = b.upstream;
  if (neither !== null) {
    pull.why = neither;
    push.why = neither;
  } else if (upstream === null) {
    const remote = fetchRemote(b);
    pull.why = remote ? w.t("br.sync.noUpstream", { branch }) : w.t("br.sync.noRemote");
    if (remote) return [pull, { kind: "publish", icon: "arrow-up", text: w.t("br.publish"), label: w.t("br.quick.publishTip", { branch, remote: remote.name }), why: null }];
    push.why = pull.why;
  } else if (b.local.some((l) => l.current && l.upstreamGone)) {
    pull.why = w.t("br.sync.gone", { upstream });
    push.label = w.t("br.sync.pushGone", { branch, upstream });
  } else {
    if (b.behind) {
      pull.text = w.t("br.pullBehind", { count: b.behind });
      pull.label = w.plural("br.quick.pull", b.behind, { upstream });
    } else {
      pull.why = w.t("br.sync.nothingToPull", { upstream });
    }
    if (b.ahead) {
      push.text = w.t("br.pushAhead", { count: b.ahead });
      push.label = w.plural("br.quick.push", b.ahead, { upstream });
    } else {
      push.why = w.t("br.sync.nothingToPush", { upstream });
    }
  }
  return [pull, push];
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
    const button = el("ui-button", { size: "small", emphasis: "low", icon: q.icon, label: q.label, disabled: !idle }, q.text === "" ? [] : [q.text], { press });
    return [button, el("ui-tooltip", { for: button.id, text: q.label })];
  });
}
