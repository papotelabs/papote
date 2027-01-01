// What the two pages that show one file's diff share (compare.ts: a file of a comparison;
// reviewDiff.ts: a file of the Review panel): the person's choices (Unified | Split, the whitespace
// option, a diff too large loaded anyway), the controls that make them, what stands in place of a
// diff that is not drawn (a submodule, a binary file, no change under the whitespace option, a diff
// too large), and the `ui-diff` itself, whose layout follows the view's width until the person
// picks one. Each page reads its file and names the two sides. A comparison's choices are kept
// (kept.ts `compare.diff`), the Review's by the Review itself (`review.diff`); a diff too large
// loaded anyway is kept per page, folder and file (`diff.loaded`).

import { command, el, send, setProp, type DiffLayout, type DiffSide, type ElementNode, type KeptField, type ViewSize } from "@papote/plugin/view";
import { diffLoadedId, keepName, kept, type DiffPick } from "./kept.ts";
import { WHITESPACE, defaultLayout, isWhitespace } from "./model.ts";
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
  /** Where the layout and the whitespace option are kept; absent: the page keeps them itself (the Review's `review.diff`). */
  choices?: KeptField<DiffPick>;
}

/** What `compare.file` and `review.file` both say of a file's diff. */
export interface DiffFacts {
  path: string;
  binary: boolean;
  submodule: boolean;
  tooLarge: boolean;
  maxDiffKB: number;
  whitespace: string;
  noChange: boolean;
}

export class FileDiff {
  /** The choices while the page keeps them itself (no `choices`). */
  private own: { whitespace: string | null; layout: DiffLayout | null } = { whitespace: null, layout: null };
  private diff: ElementNode<"ui-diff"> | null = null;
  private readonly host: FileDiffHost;

  constructor(host: FileDiffHost) {
    this.host = host;
  }

  /** The whitespace option the person chose, asked of the backend; null: the setting. */
  get whitespace(): string | null {
    return this.host.choices?.get().whitespace ?? this.own.whitespace;
  }

  set whitespace(option: string | null) {
    const choices = this.host.choices;
    if (choices === undefined) this.own = { ...this.own, whitespace: option };
    else choices.set({ ...choices.get(), whitespace: option !== null && isWhitespace(option) ? option : null });
  }

  /** The layout the person chose; null: the view's width decides. */
  private get layout(): DiffLayout | null {
    return this.host.choices === undefined ? this.own.layout : this.host.choices.get().layout;
  }

  private set layout(layout: DiffLayout) {
    const choices = this.host.choices;
    if (choices === undefined) this.own = { ...this.own, layout };
    else choices.set({ ...choices.get(), layout });
  }

  /** The page is being redrawn: the diff drawn before is gone from the tree, so it is no longer written to. */
  forget(): void {
    this.diff = null;
  }

  /** The view's width changed: the diff follows it until the person picks a layout. */
  resized(): void {
    if (this.layout === null && this.diff) send(setProp(this.diff, "layout", defaultLayout(this.host.size())));
  }

  /** The layout the page picked for the person (the Review's summary bar): shown at once on the diff drawn. */
  setLayout(layout: DiffLayout): void {
    this.layout = layout;
    if (this.diff) send(setProp(this.diff, "layout", layout));
  }

  /** The diff's controls: Unified | Split and the whitespace option; `read`: the option of the file read, when one was. */
  controls(w: Words, read: string | undefined): ElementNode[] {
    const chosen = this.whitespace ?? read ?? "all";
    return [
      el("ui-segmented", { label: w.t("layout"), collapse: true, value: this.layout ?? defaultLayout(this.host.size()), options: [{ value: "inline", label: w.t("unified") }, { value: "split", label: w.t("split") }] }, [], {
        change: ({ value }) => this.setLayout(value === "inline" ? "inline" : "split"),
      }),
      el("ui-select", { label: w.t("whitespace"), value: chosen, options: WHITESPACE.map((v) => ({ value: v, label: w.t(`ws.${v}`) })) }, [], {
        change: ({ value }) => {
          if (!isWhitespace(value)) return;
          this.whitespace = value;
          this.host.reread();
        },
      }),
    ];
  }

  /** What stands in place of the diff of the file `f` read at `path`; null when its diff is to be drawn (`draw`). */
  instead(w: Words, path: string, f: DiffFacts): ElementNode[] | null {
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
    if (!f.tooLarge || kept().diffLoaded.get(id) === true) return null;
    const load = () => {
      kept().diffLoaded.set(id, true);
      this.host.redraw();
    };
    return [el("ui-text", {}, [w.t("tooLarge", { path, limit: f.maxDiffKB })]), el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("loadDiff")], { press: load })])];
  }

  /**
   * The diff of `f` between the sides `a` and `b`, kept so that its layout can follow. `own`: the
   * page draws the legend and the change bar itself (the Review screen): the diff fills its column
   * with no box, and tells where the person is among its changes.
   */
  draw(f: DiffFacts, a: DiffSide, b: DiffSide, own?: { current: (at: { index: number; count: number }) => void }): ElementNode[] {
    const props = { path: f.path, layout: this.layout ?? defaultLayout(this.host.size()), a, b, mode: "view" as const, whitespace: isWhitespace(f.whitespace) ? f.whitespace : "all", keep: keepName(`${this.host.page}-diff`, f.path) };
    this.diff = own === undefined ? el("ui-diff", props) : el("ui-diff", { ...props, controls: false, fill: true }, [], { current: (at) => own.current(at) });
    return [this.diff];
  }

  /** Moves to the next (1) or previous (-1) change of the diff drawn. */
  hunk(delta: 1 | -1): void {
    if (this.diff) command(this.diff, delta === 1 ? "next-hunk" : "previous-hunk", {});
  }
}
