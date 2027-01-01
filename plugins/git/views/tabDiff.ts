// One file's diff in the Git tab (gitTab.ts): its controls (which of the file's changes, Unified |
// Split, the whitespace option; at compact size the last two in the header's ⋯ menu), what stands
// in place of a diff not drawn (fileBody.ts), the `ui-diff`, and the counts in the header, replaced
// in place when the whitespace option changes (diffCounts.ts). Unified | Split, the layout picked at
// compact size and the whitespace option are kept for the whole plugin (kept.ts `tab.diff`; a
// comparison's file shares the option), a diff too large loaded anyway per folder and file
// (`diff.loaded`); which change is shown is the address's (`?side=`), so a pick moves it and the
// Changes pane marks that row.

import { el, navigate, send, setProp, type DiffEvents, type DiffLayout, type ElementNode, type ToolbarItem, type ViewSize } from "@papote/plugin/view";
import type { DiffSideName, FileDiff } from "../shared/types.ts";
import type { Backend, Outcome } from "./data.ts";
import { diffControls, layoutItems, layoutOf, whitespaceItems, whitespaceOf } from "./diffControls.ts";
import { CountsSlot, countFacts } from "./diffCounts.ts";
import { tell } from "./failures.ts";
import { fileBody } from "./fileBody.ts";
import { diffLoadedId, keepName, kept, type DiffPick } from "./kept.ts";
import { diffHref, diffSides, editorHref, isWhitespace, pickChange, shownLayout, viewHref, type Place, type WhitespaceName } from "./model.ts";
import type { Words } from "./strings.ts";

/** What the diff needs from the tab. */
export interface TabDiffHost {
  words(): Words;
  backend(): Backend;
  size(): ViewSize;
  place(): Place;
  /** The change shown: the address's file, on the side asked if it has it. */
  current(): ReturnType<typeof pickChange>;
  /** The file read, null while it is read. */
  file(): Outcome<FileDiff> | null;
  /** A read of the file under another whitespace option, whose counts replaced the header's in place. */
  setFile(read: Outcome<FileDiff>): void;
  /** A new read's number: a read whose number is no longer the last one is dropped. */
  ask(): number;
  last(seq: number): boolean;
  /** Reads the file again as read `seq`, under the whitespace option chosen. */
  reread(seq: number): void;
  redraw(): void;
  /** Reads everything again (Retry). */
  reload(): void;
  /** The diff's Find references answered. */
  references(found: DiffEvents["references"]): void;
}

export class TabDiff {
  private readonly host: TabDiffHost;
  private node: ElementNode<"ui-diff"> | null = null;
  /** The diff's +/− in the header, replaced in place when the whitespace option changes. */
  private readonly counts = new CountsSlot();

  constructor(host: TabDiffHost) {
    this.host = host;
  }

  /** The whitespace option the person chose, asked of the backend; null: the setting. */
  get whitespace(): WhitespaceName | null {
    return kept().tabDiff.get().whitespace;
  }

  /** Set by the person, here or over a comparison's file (compare.ts `whitespace`). */
  set whitespace(option: string | null) {
    this.pick({ whitespace: option !== null && isWhitespace(option) ? option : null });
  }

  private pick(patch: Partial<DiffPick>): void {
    kept().tabDiff.set({ ...kept().tabDiff.get(), ...patch });
  }

  /** The diff's layout: the one picked for this size, else its default. */
  private laid(): DiffLayout {
    const { layout, compact } = kept().tabDiff.get();
    return shownLayout(layout, this.host.size(), compact);
  }

  private chosenWhitespace(): string {
    const file = this.host.file();
    return this.whitespace ?? (file?.ok ? file.value.whitespace : "all");
  }

  /** The page is drawn again: the diff drawn before is gone. */
  forget(): void {
    this.node = null;
    this.counts.forget();
  }

  /** The view's width changed, within or out of compact size alike: the diff follows it until the person picks a layout. */
  resized(): void {
    if (this.node) send(setProp(this.node, "layout", this.laid()));
  }

  /** The counts of the file read, for the header's facts. */
  countFacts(): ElementNode[] {
    const file = this.host.file();
    return file?.ok ? countFacts(this.host.words(), file.value) : [];
  }

  /** The header drawn, with its `count` counts first among its facts. */
  placed(head: ElementNode<"ui-page-header">, count: number): void {
    this.counts.placed(head, count);
  }

  /** At compact size, Unified and Split then the whitespace options, as the ⋯ menu's entries. */
  menuItems(): ToolbarItem[] {
    if (this.host.size() !== "compact") return [];
    const w = this.host.words();
    return [...layoutItems(w, this.laid()), ...whitespaceItems(w, this.chosenWhitespace())];
  }

  /** A key of the header's toolbar: true when it was one of `menuItems`. */
  press(key: string): boolean {
    const option = whitespaceOf(key);
    if (option !== null) {
      this.setWhitespace(option);
      return true;
    }
    const layout = layoutOf(key);
    if (layout === null) return false;
    // Unified or Split picked in the ⋯ menu at compact size: the diff and the menu follow in place.
    this.pick({ compact: layout });
    if (this.node) send(setProp(this.node, "layout", layout), ...this.counts.laidOut(layout));
    else this.host.redraw();
    return true;
  }

  /** Which of the file's changes, Unified | Split, and the whitespace option. */
  controls(sides: DiffSideName[], side: DiffSideName): ElementNode[] {
    return diffControls(this.host.words(), {
      sides,
      side,
      layout: this.laid(),
      whitespace: this.chosenWhitespace(),
      compact: this.host.size() === "compact",
      // What is shown is the address's: the tab reads the other change when it comes back.
      setSide: (picked) => {
        const place = this.host.place();
        navigate({ route: place.view === "diff" ? viewHref(place.path, picked, "diff") : diffHref(place.path, picked) });
      },
      setLayout: (layout) => {
        this.pick({ layout });
        if (this.node) send(setProp(this.node, "layout", layout));
      },
      setWhitespace: (option) => this.setWhitespace(option),
    });
  }

  private setWhitespace(option: WhitespaceName): void {
    this.whitespace = option;
    if (this.node === null) this.host.reread(this.host.ask());
    else void this.recount(option, this.host.ask());
  }

  /** The diff of the file read, or what stands in its place. */
  body(): ElementNode[] {
    const path = this.host.place().path;
    const id = diffLoadedId("tab", path);
    return fileBody(this.host.words(), path, this.host.file(), {
      forced: kept().diffLoaded.get(id) === true,
      retry: () => this.host.reload(),
      showAll: () => {
        this.whitespace = "all";
        this.host.reread(this.host.ask());
      },
      load: () => {
        kept().diffLoaded.set(id, true);
        this.host.redraw();
      },
      diff: (f) => this.diffNode(f),
    });
  }

  /** A whitespace option chosen over a diff drawn: `ui-diff` applies it at once, git's counts follow in place (diffCounts.ts); a read with no diff to draw redraws the page. */
  private async recount(option: WhitespaceName, seq: number): Promise<void> {
    const change = this.host.current();
    if (this.node === null || change === null) return this.host.reread(seq);
    const w = this.host.words();
    const counting = [CountsSlot.counting(w)];
    send(setProp(this.node, "whitespace", option), ...this.counts.chose(option), ...(this.counts.fits(counting) ? this.counts.replace(counting) : []));
    const path = this.host.place().path;
    const read = await this.host.backend().file(path, change.side, change.row.from, option);
    if (!this.host.last(seq)) return;
    this.host.setFile(read);
    const f = read.ok ? read.value : null;
    const counts = f === null ? [] : countFacts(w, f);
    if (f !== null && this.node !== null && !f.noChange && !f.binary && !f.submodule && this.counts.fits(counts)) {
      send(...this.counts.replace(counts));
      return;
    }
    if (!read.ok) tell(w, "git-file", w.t("fileFailed", { path, reason: read.reason }), () => this.host.reload());
    this.host.redraw();
  }

  /** The diff: ui-diff draws its own count of changes, their previous and next, and its failures. */
  private diffNode(f: FileDiff): ElementNode<"ui-diff"> {
    const w = this.host.words();
    const { a, b } = diffSides(f, { a: w.t(`label.${f.a.ref}`), b: w.t(`label.${f.b.ref}`) });
    // The option chosen, even while its counts are read again (recount) and the page is drawn meanwhile.
    const option = this.whitespace ?? f.whitespace;
    const side = this.host.place().side ?? "";
    this.node = el("ui-diff", { path: f.path, layout: this.laid(), a, b, mode: "view", whitespace: isWhitespace(option) ? option : "all", keep: keepName("diff", side, f.path) }, [], {
      // The IDE layer of the working copy found a place: Files' tab opens it, as the editor's own does.
      navigate: ({ path, line }) => { navigate({ route: editorHref(path, line) }); },
      references: (found) => { this.host.references(found); },
    });
    return this.node;
  }
}
