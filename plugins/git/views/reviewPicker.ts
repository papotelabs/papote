// The Review pane's compare picker: two labelled rows, "Base" then its picker chip and "Compare" then
// its picker chip (one under the other: a narrow pane has no room for them side by side), each picker
// filterable and grouped by kind (conversations, worktrees, branches, uncommitted changes, pull
// requests), and, once a conversation filled the pair, its chip and the switch for its uncommitted
// changes. Pure builders: review.ts owns the state and passes what to do.

import { el, type ElementNode } from "@papote/plugin/view";
import { shortRef } from "./reviewModel.ts";
import { compareLabel, conversationOf, groupsOf, optionsFor, pullBase, valueOn, type Lists, type Pair, type Side } from "./reviewPair.ts";
import type { Words } from "./strings.ts";

/** What the picker shows. */
export interface PickerState {
  pair: Pair;
  lists: Lists;
  /** The conversation's base is a guess: say so. */
  guessed: boolean;
}

/** What the picker does. */
export interface PickerHooks {
  pick(side: Side, value: string): void;
  setUncommitted(on: boolean): void;
}

function selector(w: Words, st: PickerState, side: Side, hooks: PickerHooks): ElementNode {
  const pull = st.pair.compare?.kind === "pr";
  // A pull request has its own base, shown here; choosing another leaves the pull request for its branch.
  const base = side === "base" && pull ? pullBase(st.pair, st.lists.pulls) : st.pair.base;
  const value = side === "base" && pull ? (base === "" ? undefined : `br:${base}`) : valueOn(st.pair, side, st.lists);
  // A side the lists lack (a commit, a worktree that is gone) is shown in words, a commit by its short hash.
  const own = side === "base" ? shortRef(base) : compareLabel(w, st.pair.compare);
  const options = optionsFor(w, st.lists, side, value, own);
  const label = w.t(side === "base" ? "rv.cmp.base" : "rv.cmp.compare");
  const picker = el(
    "ui-picker",
    {
      label,
      value,
      options,
      groups: groupsOf(w, options),
      placeholder: w.t(side === "base" ? "rv.pickBase" : "rv.pick"),
      filter: true,
      filterLabel: w.t("rv.cmp.filterPlaceholder"),
      width: 24,
    },
    [],
    { change: ({ value: picked }) => hooks.pick(side, picked) },
  );
  return el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "low", size: "small" }, [label]), picker]);
}

/** The two pickers, and the conversation's chip and switch when one filled the pair. */
export function comparePicker(w: Words, st: PickerState, hooks: PickerHooks): ElementNode {
  const out: ElementNode[] = [selector(w, st, "base", hooks), selector(w, st, "compare", hooks)];
  const conversation = conversationOf(st.pair, st.lists);
  if (conversation !== null) {
    // The chip's own label draws the text: children too would show it twice.
    const label = w.t("rv.cmp.conversation", { title: conversation.title });
    const switcher = el("ui-switch", { label: w.t("rv.cmp.uncommitted"), checked: conversation.uncommitted }, [], { change: ({ checked }) => hooks.setUncommitted(checked) });
    out.push(el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-chip", { label, size: "small", selected: true }), switcher]));
  }
  if (st.guessed) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.cmp.guessed", { base: shortRef(st.pair.base) })]));
  return el("ui-stack", { gap: 2 }, out);
}
