// The Review screen's frame of the file shown (reviewDiff.ts owns the review, the file read and the
// marks): the line under the header (‹ File 9 of 14 ›, the +/−, the two sides, "Change 2 of 2"),
// the file's part (its diff filling the room, or what stands in its place, scrolling there) and the
// bar at the bottom. The three stand straight in the page's root (a flush page, gitTab.ts), from
// child `at` on, so each is drawn again alone: the file once it is read, the line and the bar on a
// mark or another order. The line says nothing of the changes until the diff has counted them.

import { el, refill, send, text, type ElementNode, type Outcome, type WireText } from "@papote/plugin/view";
import type { ReviewFile, ReviewFolded, ReviewRefused, ReviewRow } from "../shared/review.ts";
import { failureOf, notLoaded } from "./failures.ts";
import type { FileDiff } from "./fileDiff.ts";
import { keepName } from "./kept.ts";
import type { ReviewTarget } from "./reviewModel.ts";
import { bottomBar, changeText, navLine, refillAt } from "./reviewFile.ts";
import { foldedNote } from "./reviewFolded.ts";
import { reviewSides } from "./reviewSides.ts";
import { isViewed, neighbour } from "./reviewTreeModel.ts";
import type { Words } from "./strings.ts";

/** What the frame reads of the screen, and what its controls ask of it. */
export interface ColumnHost {
  words(): Words;
  file(): Outcome<ReviewFile | ReviewRefused> | null;
  current(): string | null;
  files(): readonly ReviewRow[];
  target(): ReviewTarget | null;
  isCommit(): boolean;
  /** The paths in the list's order, the one the screen walks. */
  order(): string[];
  /** Why `path` is shown folded; undefined when its diff is read. */
  folded(path: string): ReviewFolded | undefined;
  nextUnviewed(from: string | null): string | null;
  /** The file shown may be marked: what the screen shows of it is on screen. */
  markable(): boolean;
  goTo(path: string | null): void;
  /** Shows `path` again (Retry), its folded diff loaded first when `load`. */
  reshow(path: string, load: boolean): void;
  skip(): void;
  viewedNext(): void;
}

export class FileColumn {
  private readonly host: ColumnHost;
  private readonly diff: FileDiff;
  /** The page's root that holds the line, the file and the bar, from child `at` on, as last drawn. */
  private box: ElementNode | null = null;
  private at = 0;
  /** The box of "Change 2 of 2": empty until the diff tells its count, then holding its one text. */
  private change: ElementNode<"ui-text"> | null = null;
  private changeShown = false;
  /** Where the diff's cursor is among its changes; null until the diff drawn last has told it. */
  private hunk: { index: number; count: number } | null = null;
  /** A diff was just drawn: its first change is shown, and focused, once it says it has one. */
  private jump = false;
  /** The path of the last diff drawn: only a file not shown before steps to its first change, never the same one drawn again. */
  private lastDiff: string | null = null;
  /** The file's part holds a diff (not what stands in its place): its changes can be stepped through. */
  private hasDiff = false;

  constructor(host: ColumnHost, diff: FileDiff) {
    this.host = host;
    this.diff = diff;
  }

  /** The page is drawn again: the nodes drawn before are gone. */
  forget(): void {
    this.box = null;
    this.change = null;
  }

  /** Whether the frame's nodes are on the page now (not while a spinner or the end screen stands in their place). */
  drawn(): boolean {
    return this.box !== null;
  }

  /** Another review: its first diff is a new one, even for a path the last review had. */
  newReview(): void {
    this.lastDiff = null;
  }

  /** The page put the frame's three nodes in `parent`, the last one just before `end`. */
  placed(parent: ElementNode, end: number): void {
    this.box = parent;
    this.at = end - 3;
  }

  /** The line, the file's part and the bar of `row`; the file's part first, as it says whether there is a diff the line steps through. */
  nodes(row: ReviewRow): ElementNode[] {
    const content = this.contentNode();
    return [this.navNode(row), content, this.barNode(row)];
  }

  /** The diff, or what stands in its place, again (a file read, a folded file loaded): the line and the bar stay. */
  paintFile(): void {
    if (this.box === null) return;
    this.diff.forget();
    send(...refillAt(this.box, this.at + 1, this.contentNode()));
  }

  /** The line and the bar again (a mark, the list's order): the diff stays. */
  paintChrome(): void {
    const current = this.host.current();
    const row = this.host.files().find((f) => f.path === current);
    if (this.box === null || row === undefined) return;
    send(...refillAt(this.box, this.at, this.navNode(row)), ...refillAt(this.box, this.at + 2, this.barNode(row)));
  }

  /** The change line's text: none until the diff told how many changes it has. */
  private changeLine(): WireText[] {
    return this.hunk === null ? [] : [text(changeText(this.host.words(), this.hunk.index, this.hunk.count))];
  }

  private navNode(row: ReviewRow): ElementNode {
    const w = this.host.words();
    const order = this.host.order();
    const read = this.host.file();
    const f = read?.ok === true && "a" in read.value ? read.value : null;
    const sides = f === null ? null : reviewSides(w, f, this.host.target(), this.host.isCommit());
    const said = this.changeLine();
    const change = el("ui-text", { size: "small", emphasis: "low" }, said);
    // The line draws it only beside a diff: written to only then.
    this.change = this.hasDiff ? change : null;
    this.changeShown = said.length > 0;
    return navLine(w, {
      at: order.indexOf(row.path),
      count: order.length,
      added: f?.added ?? row.added ?? 0,
      removed: f?.removed ?? row.removed ?? 0,
      sides: sides === null ? null : { a: sides.a.label, b: sides.b.label },
      diff: this.hasDiff,
    }, change, {
      step: (delta) => this.host.goTo(neighbour(order, row.path, delta)),
      hunk: (delta) => this.diff.hunk(delta),
    });
  }

  /** The bar counts the files left in the order Viewed, next walks: the list's, said to be the filter's when it leaves some out. */
  private barNode(row: ReviewRow): ElementNode {
    const unviewed = new Set(this.host.files().filter((f) => !isViewed(f)).map((f) => f.path));
    const left = this.host.order().filter((p) => unviewed.has(p)).length;
    const viewed = isViewed(row);
    const facts = { left, filtered: left !== unviewed.size, next: this.host.nextUnviewed(row.path), viewed, ready: viewed || this.host.markable() };
    return bottomBar(this.host.words(), facts, { skip: () => this.host.skip(), viewedNext: () => this.host.viewedNext() });
  }

  /** The file's part: its diff filling the room left, or what stands in its place, padded, scrolling in that room. */
  private contentNode(): ElementNode {
    const w = this.host.words();
    const path = this.host.current();
    const read = this.host.file();
    const padded = (nodes: ElementNode[]): ElementNode => el("ui-scroll", { label: w.t("rv.file.area"), keep: keepName("review-file", path ?? "") }, [el("ui-stack", { gap: 2, pad: 3 }, nodes)]);
    this.hasDiff = false;
    this.hunk = null;
    if (path === null) return padded([]);
    const folded = this.host.folded(path);
    if (folded !== undefined) return padded(foldedNote(w, folded, () => this.host.reshow(path, true)));
    if (read === null) return padded([el("ui-spinner", { label: w.t("loading") })]);
    // The failure was told in a toast (reviewDiff.ts, `readFile`): here, what is missing.
    if (!read.ok || failureOf(w, read) !== null) return padded([notLoaded(w, "missing.diff", () => this.host.reshow(path, false))]);
    const f = read.value;
    if (!("a" in f)) return padded([el("ui-text", { tone: "warning" }, [w.maybe(`rv.state.${f.state}`, f.message)]), el("ui-text", { size: "small" }, [f.message])]);
    // Open in editor as the ⋯ menu offers it: any file the change leaves on disk.
    const instead = this.diff.instead(w, path, f, f.b.ref === "empty" ? null : path);
    if (instead !== null) return padded(instead);
    const { a, b } = reviewSides(w, f, this.host.target(), this.host.isCommit());
    if (this.lastDiff !== path) this.jump = true;
    this.lastDiff = path;
    this.hasDiff = true;
    return el("ui-stack", { gap: 0 }, this.diff.draw(f, a, b, { current: (at) => this.moved(at) }));
  }

  /** The diff says where the person is among its changes: "Change 2 of 2"; a diff just drawn for a file newly shown first shows its first change. */
  private moved(at: { index: number; count: number }): void {
    this.hunk = at;
    if (this.change !== null) send(...refill(this.change, this.changeShown ? 1 : 0, this.changeLine()));
    this.changeShown = true;
    if (!this.jump) return;
    this.jump = false;
    if (at.count > 0 && at.index < 0) this.diff.hunk(1);
  }
}
