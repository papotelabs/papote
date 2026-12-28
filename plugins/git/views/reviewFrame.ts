// The Review screen's frame (reviewDiff.ts fills it): the summary bar above the list of the files
// and the file shown. From regular width the list and the file sit side by side in a
// `ui-splitter`. At compact width (a phone, or a narrow window beside the conversations) the page
// is too short to share: a stacked splitter left the list a box of a few rows cut under its
// filter, and the diff another. There the screen shows one at a time, each with the room under the
// summary: the list until a file is opened from it, then that file, with All files to go back; an
// address that names a file opens on it; a view narrowed while the person reads a file keeps it.
// The summary and the file are drawn again in place (`paintSummary`, `paintRight`), so the tree
// keeps its scroll and its focus.

import { el, refill, send, type ElementNode, type ViewSize } from "@papote/plugin/view";
import type { Words } from "./strings.ts";

/** How the list and the file are drawn: side by side, or one at a time. */
export type Arrangement = "row" | "single";

/** What the frame draws, from the screen. */
export interface FrameParts {
  words(): Words;
  size(): ViewSize;
  /** Draws the whole page again. */
  redraw(): void;
  summary(): ElementNode;
  list(): ElementNode;
  /** The file's header and its diff, or what stands in their place. */
  file(): ElementNode;
  /** The file's nodes are about to be replaced: its diff is no longer written to. */
  forgetFile(): void;
  /** Whether a file of the list is shown. */
  hasFile(): boolean;
}

export class ReviewFrame {
  private readonly parts: FrameParts;
  private summaryBox: ElementNode<"ui-stack"> | null = null;
  private fileBox: ElementNode<"ui-stack"> | null = null;
  /** How the page was last drawn; null: not drawn. */
  private drawn: Arrangement | null = null;
  /** One at a time: whether the list is the one shown, rather than the file. */
  private listShown = true;

  constructor(parts: FrameParts) {
    this.parts = parts;
  }

  arrangement(): Arrangement {
    return this.parts.size() === "compact" ? "single" : "row";
  }

  /** The page is drawn again: the nodes drawn before are gone. */
  forget(): void {
    this.summaryBox = null;
    this.fileBox = null;
    this.drawn = null;
  }

  /** Another review: one at a time, it opens on its list. */
  reset(): void {
    this.listShown = true;
  }

  /** The view's width changed: drawn again when the arrangement changes with it; narrowed, it keeps the file the person was reading. */
  resized(): void {
    const next = this.arrangement();
    if (this.drawn === null || this.drawn === next) return;
    if (next === "single") this.listShown = !this.parts.hasFile();
    this.parts.redraw();
  }

  /** An address named the file shown (a link, a reload): one at a time, the file comes first, All files a press away. */
  linked(): void {
    this.listShown = false;
  }

  /** A file opened from the list: one at a time, the file takes the list's place. False when nothing moved. */
  opened(): boolean {
    if (this.drawn !== "single" || !this.listShown) return false;
    this.listShown = false;
    return true;
  }

  /** All files: back to the list, one at a time. */
  private backToList(): void {
    this.listShown = true;
    this.parts.redraw();
  }

  draw(): ElementNode[] {
    const w = this.parts.words();
    this.summaryBox = el("ui-stack", { gap: 0 }, [this.parts.summary()]);
    const arrangement = this.arrangement();
    this.drawn = arrangement;
    if (arrangement === "single" && this.listShown) return [this.summaryBox, this.parts.list()];
    this.fileBox = el("ui-stack", { gap: 2 }, [this.parts.file()]);
    if (arrangement === "row") return [this.summaryBox, el("ui-splitter", { label: w.t("rv.title"), value: 30, min: 15, max: 70, direction: "row" }, [this.parts.list(), this.fileBox])];
    const back = el("ui-button", { size: "small", icon: "arrow-left" }, [w.t("rv.allFiles")], { press: () => this.backToList() });
    return [this.summaryBox, el("ui-stack", { gap: 2 }, [el("ui-row", {}, [back]), this.fileBox])];
  }

  paintSummary(): void {
    if (this.summaryBox === null) return;
    send(...refill(this.summaryBox, 1, [this.parts.summary()]));
  }

  paintFile(): void {
    if (this.fileBox === null) return;
    this.parts.forgetFile();
    send(...refill(this.fileBox, 1, [this.parts.file()]));
  }
}
