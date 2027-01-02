// What the two pages that show one file's diff share (compare.ts: a file of a comparison;
// reviewDiff.ts: a file of the Review panel): the person's choices (Unified | Split, the whitespace
// option, a diff too large loaded anyway), the controls that make them, what stands in place of a
// diff that is not drawn (a submodule, a binary file, no change under the whitespace option, a diff
// too large), and the `ui-diff` itself, whose layout follows the view's width until the person
// picks one. Each page reads its file and names the two sides. A comparison's layouts are kept
// (kept.ts `compare.diff`), its whitespace option is the Git tab's (`tab.diff`), the Review's
// choices are kept by the Review itself (`review.diff`); a diff too large loaded anyway is kept per
// page, folder and file (`diff.loaded`).

import { command, el, send, setProp, type DiffLayout, type DiffSide, type ElementNode, type KeptField, type ToolbarItem, type ViewSize } from "@papote/plugin/view";
import { layoutItems, layoutOf, repress, whitespaceItems, whitespaceOf } from "./diffControls.ts";
import { heldBack, tooLargeNote, type SizedDiff } from "./diffLimit.ts";
import { NO_PICK, diffLoadedId, keepName, kept, type DiffPick } from "./kept.ts";
import { WHITESPACE, isWhitespace, shownLayout } from "./model.ts";
import type { Words } from "./strings.ts";

/** What the diff needs from its page. */
export interface FileDiffHost {
  size(): ViewSize;
  redraw(): void;
  /** Reads the file again, under the whitespace option chosen (`whitespace`). */
  reread(): void;
  /** "Show all" on a file with no change under the whitespace option; absent: the diff sets the option itself and rereads. */
  showAll?(): void;
  /** The page, in the ids of the diffs too large loaded anyway (kept.ts `diff.loaded`): `compare`, `review`. */
  page: string;
  /** Where the layouts (and the whitespace option, with no `shared`) are kept; absent: the page keeps them itself (the Review's `review.diff`). */
  choices?: KeptField<DiffPick>;
  /** The whitespace option kept by the page for all its diffs (the Git tab's, for a comparison too); absent: `choices`, else the diff's own. */
  shared?: { get(): string | null; set(option: string | null): void };
}

/** What `compare.file` and `review.file` both say of a file's diff. */
export interface DiffFacts extends SizedDiff {
  path: string;
  binary: boolean;
  submodule: boolean;
  tooLarge: boolean;
  whitespace: string;
  noChange: boolean;
}

export class FileDiff {
  /** The choices while the page keeps them itself (no `choices`). */
  private own: DiffPick = NO_PICK;
  private head: ElementNode<"ui-page-header"> | null = null;
  private diff: ElementNode<"ui-diff"> | null = null;
  private readonly host: FileDiffHost;

  constructor(host: FileDiffHost) {
    this.host = host;
  }

  private get picked(): DiffPick {
    return this.host.choices?.get() ?? this.own;
  }

  private pick(patch: Partial<DiffPick>): void {
    const next = { ...this.picked, ...patch };
    if (this.host.choices) this.host.choices.set(next);
    else this.own = next;
  }

  /** The whitespace option the person chose, asked of the backend; null: the setting. */
  get whitespace(): string | null {
    return this.host.shared ? this.host.shared.get() : this.picked.whitespace;
  }

  set whitespace(option: string | null) {
    if (this.host.shared) this.host.shared.set(option);
    else this.pick({ whitespace: option !== null && isWhitespace(option) ? option : null });
  }

  /** The layout the person chose; null: the view's width decides. */
  private get layout(): DiffLayout | null {
    return this.picked.layout;
  }

  private set layout(layout: DiffLayout) {
    this.pick({ layout });
  }

  /** The page is being redrawn: the diff drawn before is gone from the tree, so it is no longer written to. */
  forget(): void {
    this.diff = null;
    this.head = null;
  }

  /** The header drawn over the diff, whose ⋯ menu holds the layouts at compact size (`menuItems`). */
  placed(head: ElementNode<"ui-page-header">): void {
    this.head = head;
  }

  /** The layout shown: at compact size the one picked in the ⋯ menu, else Unified; wider, the one picked, else the width's. */
  shown(): DiffLayout {
    return shownLayout(this.layout, this.host.size(), this.picked.compact);
  }

  /** At compact size, Unified and Split as the ⋯ menu's entries, then the whitespace options when `read` (the option of the file read) is given; none wider, where the controls hold them. */
  menuItems(w: Words, read?: string | null): ToolbarItem[] {
    if (this.host.size() !== "compact") return [];
    const layouts = layoutItems(w, this.shown());
    return read === undefined ? layouts : [...layouts, ...whitespaceItems(w, this.whitespace ?? read ?? "all")];
  }

  /** A key of the header's toolbar: true when it was one of `menuItems`, the diff and the menu then following in place (a whitespace option reads the file again). */
  press(key: string): boolean {
    const option = whitespaceOf(key);
    if (option !== null) {
      this.whitespace = option;
      this.host.reread();
      return true;
    }
    const layout = layoutOf(key);
    if (layout === null) return false;
    this.pick({ compact: layout });
    if (this.diff) send(setProp(this.diff, "layout", layout), ...repress(this.head, layoutOf, layout));
    else this.host.redraw();
    return true;
  }

  /** The view's width changed: the diff follows it until the person picks a layout. */
  resized(): void {
    if (this.diff) send(setProp(this.diff, "layout", this.shown()));
  }

  /** The layout the page picked for the person (the Review's summary bar): shown at once on the diff drawn. */
  setLayout(layout: DiffLayout): void {
    this.layout = layout;
    if (this.diff) send(setProp(this.diff, "layout", layout));
  }

  /** The diff's controls: Unified | Split and the whitespace option; `read`: the option of the file read, when one was. */
  controls(w: Words, read: string | undefined): ElementNode[] {
    const chosen = this.whitespace ?? read ?? "all";
    const whitespace = el("ui-select", { label: w.t("whitespace"), value: chosen, options: WHITESPACE.map((v) => ({ value: v, label: w.t(`ws.${v}`) })) }, [], {
      change: ({ value }) => {
        if (!isWhitespace(value)) return;
        this.whitespace = value;
        this.host.reread();
      },
    });
    // At compact size the layouts and the whitespace options are in the ⋯ menu (menuItems), as the Git tab's own diff has them.
    if (this.host.size() === "compact") return [];
    const layout = el("ui-segmented", { label: w.t("layout"), collapse: true, value: shownLayout(this.layout, this.host.size()), options: [{ value: "inline", label: w.t("unified") }, { value: "split", label: w.t("split") }] }, [], {
      change: ({ value }) => this.setLayout(value === "inline" ? "inline" : "split"),
    });
    return [layout, whitespace];
  }

  /**
   * What stands in place of the diff of the file `f` read at `path`; null when its diff is to be
   * drawn (`draw`). `editor`: the file to open in the editor when its diff is too large to draw
   * at all; null when none is on disk.
   */
  instead(w: Words, path: string, f: DiffFacts, editor: string | null = null): ElementNode[] | null {
    if (f.submodule) return [el("ui-text", { emphasis: "low" }, [w.t("submoduleFile", { path })])];
    if (f.binary) return [el("ui-text", { emphasis: "low" }, [w.t("binaryFile", { path })])];
    if (f.noChange) {
      const option = w.t(`ws.${isWhitespace(f.whitespace) ? f.whitespace : "all"}`);
      const showAll = () => {
        if (this.host.showAll) return this.host.showAll();
        this.whitespace = "all";
        this.host.reread();
      };
      return [el("ui-text", {}, [w.t("noChangeWs", { path, option })]), el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("showAll")], { press: showAll })])];
    }
    // A diff too large loaded anyway stays loaded, per page, folder and file (kept.ts).
    const id = diffLoadedId(this.host.page, path);
    if (!heldBack(f, kept().diffLoaded.get(id) === true)) return null;
    const load = () => {
      kept().diffLoaded.set(id, true);
      this.host.redraw();
    };
    return tooLargeNote(w, path, f, load, editor);
  }

  /**
   * The diff of `f` between the sides `a` and `b`, kept so that its layout can follow. `own`: the
   * page draws the legend and the change bar itself (the Review screen): the diff fills its column
   * with no box, and tells where the person is among its changes.
   */
  draw(f: DiffFacts, a: DiffSide, b: DiffSide, own?: { current: (at: { index: number; count: number }) => void }): ElementNode[] {
    const props = { path: f.path, layout: this.shown(), a, b, mode: "view" as const, whitespace: isWhitespace(f.whitespace) ? f.whitespace : "all", keep: keepName(`${this.host.page}-diff`, f.path) };
    this.diff = own === undefined ? el("ui-diff", props) : el("ui-diff", { ...props, controls: false, fill: true }, [], { current: (at) => own.current(at) });
    return [this.diff];
  }

  /** Moves to the next (1) or previous (-1) change of the diff drawn. */
  hunk(delta: 1 | -1): void {
    if (this.diff) command(this.diff, delta === 1 ? "next-hunk" : "previous-hunk", {});
  }
}
