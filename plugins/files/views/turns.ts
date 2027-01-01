// The Files tab's two sides taking turns in a narrow window, as the shell's tab panes do under
// 40rem: `ui-splitter`'s `narrow` shows either the list side (the Explorer or Search) or the file
// page while the splitter is under 40rem; wider, both show as before. Nothing is rebuilt when the
// turn changes (the other side stays mounted, hidden), so the search, the scroll and the editor's
// text are kept. Opening a file shows the page, with a button back to the list above it (while
// narrow only: the shell's `narrow` event says when); no file shown shows the list. The shell
// moves the focus to the side shown: back to the row opened, when going back.

import { Region, el, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";

export type Turn = "first" | "second";

export class Turns {
  /** The box of the button back, above the file page: filled while narrow and the page shows. */
  readonly back = new Region({ gap: 0 });
  private turn: Turn = "first";
  private narrow = false;
  private split: ElementNode<"ui-splitter"> | null = null;
  /** The button's words: "Back to" the side that shows in the list's turn. */
  private readonly label: () => string;

  constructor(label: () => string) {
    this.label = label;
  }

  /** Which side the splitter shows while narrow: `first`, the list, at first. */
  get current(): Turn {
    return this.turn;
  }

  /** The splitter whose `narrow` this sets, once built. */
  attach(split: ElementNode<"ui-splitter">): void {
    this.split = split;
  }

  /** A file was opened: the page shows. */
  toPage(): MutationRecord[] {
    return this.set("second");
  }

  /** The list shows: the button back, no file shown, or the side asked for (Ctrl ⇧ F, Reveal). */
  toList(): MutationRecord[] {
    return this.set("first");
  }

  /** The shell's `narrow`: whether the splitter is under 40rem, its sides taking turns. */
  setNarrow(narrow: boolean): MutationRecord[] {
    this.narrow = narrow;
    return this.backRecords();
  }

  /** New words, or another side in the list's turn: the button's label. */
  relabel(): MutationRecord[] {
    return this.backRecords();
  }

  private set(turn: Turn): MutationRecord[] {
    if (turn === this.turn || this.split === null) return [];
    this.turn = turn;
    return [setProp(this.split, "narrow", turn), ...this.backRecords()];
  }

  private backRecords(): MutationRecord[] {
    const shown = this.narrow && this.turn === "second";
    const label = this.label();
    return this.back.show([shown, label], () =>
      shown ? el("ui-button", { emphasis: "low", icon: "arrow-left" }, [label], { press: () => send(...this.toList()) }) : null,
    );
  }
}
