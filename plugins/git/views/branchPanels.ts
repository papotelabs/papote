// What the branch switcher's dropdown says around its lists (branchView.ts): the panel of an
// operation under way, the place of a branch list not read, the Fetch row, the link to
// Git › Changes, and the words of the toasts after a pull or a push. A refused write and why the
// list was not read are toasts (branchTell.ts), never drawn here.

import { el, type ElementNode } from "@papote/plugin/view";
import { asBranches, type Branches, type BranchesOk, type Pulled, type Refusal } from "../shared/branches.ts";
import { asPushed, type Pushed } from "../shared/types.ts";
import { fetchNote, fetchRemote, operationTitle } from "./branchModel.ts";
import { notLoaded } from "./failures.ts";
import type { Words } from "./strings.ts";

/** Where "Open Git › Changes" goes: the Git tab with its Changes pane. */
export const CHANGES_ROUTE = "papote:git?pane=git:changes";

/** How Pull joins the upstream's commits: the person picks it in the chip's menu. */
export const PULL_MODES = ["ff-only", "merge", "rebase"] as const;
export type PullMode = (typeof PULL_MODES)[number];

export const small = (s: string, low = true): ElementNode => el("ui-text", low ? { size: "small", emphasis: "low" } : { size: "small" }, [s]);

/** A push's answer with the branch list the backend adds to it, as the switcher's `write` takes it. */
export function asPushedList(v: unknown): (Pushed & { list: Branches | null }) | Refusal | null {
  const pushed = asPushed(v);
  if (pushed === null || !pushed.ok) return pushed as Refusal | null;
  return { ...pushed, list: asBranches((v as { list?: unknown }).list) };
}

/** What a pull that worked says in its toast. */
export function pulledWords(w: Words, p: Pulled): string {
  if (p.pulled === 0) return w.t("br.pulledNothing", { branch: p.branch, upstream: p.upstream });
  return w.plural("br.pulled", p.pulled, { upstream: p.upstream, how: w.t(`br.how.${p.made ?? "fast-forward"}`) });
}

/** What a push that worked says in its toast. */
export function pushedWords(w: Words, p: Pushed): string {
  if (p.upToDate) return w.t("br.pushedNothing", { branch: p.branch, remote: p.remote });
  return w.t(p.upstreamSet ? "br.published" : "br.pushed", { branch: p.branch, remote: p.remote });
}

/**
 * A link, as the mockup's: the shell follows it and closes the dropdown on the way (`close`
 * with `reason: "navigate"`). In a small text, so it takes the small size beside it.
 */
function changesLink(w: Words): ElementNode {
  return el("ui-text", { size: "small" }, [el("ui-link", { href: CHANGES_ROUTE, tone: "primary" }, [w.t("br.busy.open")])]);
}

/** Fetch, and when the remote was last fetched; it stays on while an operation is in progress: it moves no branch of this folder. */
export function fetchRow(w: Words, b: BranchesOk, working: "write" | "fetch" | null, fetch: () => void): ElementNode {
  const remote = fetchRemote(b);
  const note = working === "fetch" ? w.t("br.fetching", { remote: remote?.name ?? "" }) : fetchNote(w, b, Date.now());
  return el("ui-row", { gap: 2, align: "center", justify: "between" }, [
    el("ui-button", { emphasis: "low", icon: "refresh-cw", disabled: working !== null || remote === null }, [w.t("fetch")], { press: fetch }),
    small(note),
  ]);
}

/** The branch list not read, with Retry (why is a toast); Back to the main checkout stays above it while a worktree is looked at. */
export function notReadPanel(w: Words, refresh: () => void): ElementNode {
  return notLoaded(w, "br.notRead", refresh);
}

/** An operation under way (a merge, a rebase…): what it is, how far, and the way to Changes. */
export function busyPanel(w: Words, b: BranchesOk): ElementNode {
  const op = b.operation;
  const kind = op?.kind ?? "";
  const parts: ElementNode[] = [];
  if (op?.step != null && op.total != null) parts.push(small(w.t("br.busy.steps", { step: op.step, total: op.total }), false));
  parts.push(small(w.t("br.busy.text", { operation: kind }), false), el("ui-row", {}, [changesLink(w)]));
  return el("ui-callout", { tone: "warning", title: operationTitle(w, b) }, [el("ui-stack", { gap: 1 }, parts)]);
}
