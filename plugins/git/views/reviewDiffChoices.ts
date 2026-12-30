// The Review screen's diff choices (reviewDiff.ts): Unified | Split and Hide whitespace, kept for the
// whole plugin in `viewState` (`DIFF_KEY`); an older version kept them with the list's options
// (`OPTIONS_KEY`), read until this key is written. The list's own options are the pane's: they are
// read here only so the screen walks the files in the kept order until the pane tells its list.

import { viewState, type DiffLayout } from "@papote/plugin/view";
import type { FileDiff } from "./fileDiff.ts";
import { DEFAULT_OPTIONS, OPTIONS_KEY, readOptions, type ReviewOptions } from "./reviewTreeModel.ts";

/** The `viewState` key of the diff's choices. */
export const DIFF_KEY = "review.diff";

export class DiffChoices {
  private options: ReviewOptions = DEFAULT_OPTIONS;
  private read = false;
  private readonly diff: FileDiff;

  constructor(diff: FileDiff) {
    this.diff = diff;
  }

  /** The kept choices, once: answers the list's options as kept (null: none could be read), or null when they were read already. */
  async restore(): Promise<{ list: ReviewOptions | null } | null> {
    if (this.read) return null;
    this.read = true;
    let list: ReviewOptions | null = null;
    try {
      const kept = await viewState.getAll([DIFF_KEY, OPTIONS_KEY]);
      this.options = readOptions(kept[DIFF_KEY] ?? kept[OPTIONS_KEY]);
      list = readOptions(kept[OPTIONS_KEY]);
    } catch (e) {
      // Without a store (no workspace) the choices live as long as the view.
      console.warn("git: review options not read", e);
    }
    this.diff.setLayout(this.layout());
    this.applyWhitespace();
    return { list };
  }

  /** The layout of the diff: the remembered choice, Unified until one is made; the width never decides. */
  layout(): DiffLayout {
    return this.options.layout ?? "inline";
  }

  get hideWhitespace(): boolean {
    return this.options.hideWhitespace;
  }

  setLayout(layout: DiffLayout): void {
    this.options = { ...this.options, layout };
    this.diff.setLayout(layout);
    this.keep();
  }

  /** The person's choice of Hide whitespace (the ⋯ menu, or Show all on a file with no change under it): kept. */
  setHideWhitespace(hide: boolean): void {
    this.options = { ...this.options, hideWhitespace: hide, whitespaceChosen: true };
    this.applyWhitespace();
    this.keep();
  }

  /** Hide whitespace is the whitespace option the diff reads; off, the setting applies until the person first chooses (kept in `whitespaceChosen`). */
  private applyWhitespace(): void {
    this.diff.whitespace = this.options.hideWhitespace ? "ignore-all" : this.options.whitespaceChosen ? "all" : null;
  }

  private keep(): void {
    const { layout, hideWhitespace, whitespaceChosen } = this.options;
    viewState.set(DIFF_KEY, { layout, hideWhitespace, whitespaceChosen }).catch((e: unknown) => { console.warn("git: review options not kept", e); });
  }
}
