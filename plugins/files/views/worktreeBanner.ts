// The sign that the Files tab shows a worktree (wiki: Files plugin › Showing that it is a
// worktree): a line above the tree, in the accent tone the Git branch chip takes at a worktree,
// naming the worktree by its slug, with Back to the main checkout. Nothing for the main checkout.

import { Region, el, navigate, type MutationRecord } from "@papote/plugin/view";
import type { Strings } from "./strings.ts";

export class WorktreeBanner {
  private readonly box = new Region({ gap: 0 });

  /** The banner's place, put by the tab above the tree. */
  get node(): Region["node"] {
    return this.box.node;
  }

  /** The banner for the worktree `slug` (null: none), in the words `s`. */
  records(slug: string | null, s: Strings): MutationRecord[] {
    if (slug === null) return this.box.fill(null);
    return this.box.fill(
      el("ui-callout", { tone: "primary", icon: "git-branch" }, [
        el("ui-text", {}, [s.t("worktreeBanner", { slug })]),
        el("ui-button", { emphasis: "low", size: "small" }, [s.t("worktreeBack")], { press: () => { navigate({ worktree: null }); } }),
      ]),
    );
  }
}
