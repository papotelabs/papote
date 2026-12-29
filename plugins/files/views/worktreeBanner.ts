// The sign that the Files tab shows a worktree (wiki: Files plugin › Showing that it is a
// worktree): a line above the tree, in the accent tone the Git branch chip takes at a worktree,
// naming the worktree by its slug, with Back to the main checkout. Nothing for the main checkout.
//
// The side column is narrow (about 360 px, and resizable), and a slug is often longer than it: the
// name stays on one line, cut with an ellipsis, whole for assistive software and in a tooltip. The
// name and the button are the callout's own children, never in a row or a stack of their own: the
// callout's line wraps the button under a name that leaves it no room, and only a direct child of
// that line may shrink to be cut. The button is a bordered one, so that under the name its box
// lines up with the name's start; a low-emphasis one, borderless, looked indented by its padding.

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
    const name = s.t("worktreeBanner", { slug });
    return this.box.fill(
      el("ui-callout", { tone: "primary", icon: "git-branch" }, [
        el("ui-text", { truncate: true }, [name]),
        el("ui-button", { size: "small" }, [s.t("worktreeBack")], { press: () => { navigate({ worktree: null }); } }),
        // On the banner's box: a text is no tooltip's target, and a pointer anywhere on the banner,
        // or the keyboard on its button, shows the whole name.
        el("ui-tooltip", { for: this.box.node.id, text: name }),
      ]),
    );
  }
}
