// The branch chip's right-click menu (branchView.ts draws it as the root's fourth node): Fetch,
// Pull (the person picks how: fast-forward only, merge or rebase), Push (Publish for a branch with
// no upstream), New branch… and Refresh. An entry that cannot run now is greyed: a write under
// way, an operation in progress, a detached HEAD, no upstream to pull from.

import { el, type ElementNode } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { fetchRemote } from "./branchModel.ts";
import { PULL_MODES, type PullMode } from "./branchPanels.ts";
import type { ChipReview } from "./reviewEntry.ts";
import type { Words } from "./strings.ts";

/** What the menu's entries do; `close` takes the menu away before any of them runs. */
export interface MenuActs {
  close(): void;
  fetch(): void;
  pull(mode: PullMode): void;
  push(publish: boolean): void;
  create(): void;
  refresh(): void;
  review(): void;
}

/** The state the menu is drawn for: the branch list read, whether no write is under way, whether a branch may be made here. */
export interface MenuState {
  b: BranchesOk | null;
  idle: boolean;
  canCreate: boolean;
  /** The Review entry: the branch it opens a review of (the one looked at), or why there is none, said in its label. */
  review: ChipReview;
}

/** The Review entry's label: the branch it reviews, else why it is off (a menu item has no tooltip). */
function reviewLabel(w: Words, review: ChipReview): string {
  if (review.href !== null) return w.t("rv.entry.branch", { branch: review.branch });
  if (review.why === "detached") return w.t("rv.entry.detached");
  if (review.why === "same" && review.branch !== null) return w.t("rv.entry.same", { branch: review.branch });
  return w.t("rv.title");
}

export function chipMenu(w: Words, at: { x: number; y: number }, { b, idle, canCreate, review }: MenuState, acts: MenuActs): ElementNode {
  const onBranch = b !== null && b.operation === null && !b.detached && !b.unborn && b.branch !== null;
  const remote = b ? fetchRemote(b) : null;
  const item = (label: string, icon: string, act: (() => void) | null, children: ElementNode[] = []): ElementNode =>
    el("ui-menu-item", { label, icon, disabled: act === null && children.length === 0 }, children, {
      select: () => {
        acts.close();
        act?.();
      },
    });
  const canPull = idle && onBranch && b.upstream !== null;
  const pulls = PULL_MODES.map((mode) => item(w.t(`br.pull.${mode}`), mode === "rebase" ? "git-branch" : "arrow-down", () => acts.pull(mode)));
  const pull = canPull
    ? item(b.behind ? w.t("br.pullBehind", { count: b.behind }) : w.t("br.pull"), "arrow-down", null, pulls)
    : item(w.t("br.pull"), "arrow-down", null);
  const publish = b?.upstream === null;
  const pushLabel = publish ? w.t("br.publish") : b?.ahead ? w.t("br.pushAhead", { count: b.ahead }) : w.t("br.push");
  const canPush = idle && onBranch && (b.upstream !== null || remote !== null);
  return el("ui-menu", { open: true, at, label: w.t("br.menu") }, [
    item(w.t("fetch"), "refresh-cw", idle && remote !== null ? () => acts.fetch() : null),
    pull,
    item(pushLabel, "arrow-up", canPush ? () => acts.push(publish) : null),
    el("ui-divider", {}),
    item(reviewLabel(w, review), "git-pull-request", review.href === null ? null : () => acts.review()),
    item(w.t("br.newBranch"), "plus", canCreate ? () => acts.create() : null),
    item(w.t("refresh"), "rotate-cw", () => acts.refresh()),
  ], { close: () => acts.close() });
}
