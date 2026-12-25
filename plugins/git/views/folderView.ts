// The folder selector's drawing (folderModel.ts says what it shows): a chip right after the branch
// selector's, "Main checkout" or the slug of the conversation's worktree looked at, and its
// dropdown, a `ui-popover` listing the main checkout and the worktrees. Choosing a row changes the
// folder every Git view and Files look at (`navigate` with `worktree`, folder.ts); it never
// switches a branch. The chip is drawn only while there is a folder to choose: the repository has
// a conversation's worktree, or one is looked at. At phone width the bar has no room for it: the
// branch selector's dropdown then starts with the folder, a button that opens this dropdown under
// the branch chip. The whole list of worktrees is slow to read (git
// status in each), so it is read when the dropdown opens, once per opening, and kept for the next:
// the dropdown shows the rows it knows meanwhile, the main checkout first, so the way back never
// waits.

import { el, insert, refill, remove, send, setProp, setText, text, type ElementNode, type ViewSize, type WireText } from "@papote/plugin/view";
import type { WorktreeRow, WorktreesOk } from "../shared/worktrees.ts";
import { small } from "./branchPanels.ts";
import type { Picks } from "./branchPicks.ts";
import { readWorktrees } from "./branchRead.ts";
import { goneFolder, lookAt, viewedFolder } from "./folder.ts";
import { FILTER_FROM, FOLDER_REM, folderFace, folderList, type FolderFace } from "./folderModel.ts";
import type { Words } from "./strings.ts";
import { MAIN_ICON, MAIN_VALUE, parseWorktreeValue } from "./worktreeModel.ts";

/** The dropdown's width in rem, the branch dropdown's; the window's width at phone size. */
const POPOVER_REM = 23;

/** What the branch selector reads that the folder chip shows. */
export interface FolderFacts {
  /** The repository has a conversation's worktree (folderModel.ts, `hasWorktrees`). */
  some: boolean;
  /** The row of the worktree looked at, once read. */
  row: WorktreeRow | null;
  /** The branch the folder looked at has checked out, when known. */
  branch: string | null;
}

/**
 * Where the folder chip and its tooltip go: children `at` and `at + 1` of `row`, the group row
 * holding the branch chip (the two are drawn as one block, `join`). `beside`: the id of the branch chip, which the dropdown opens under while the folder
 * chip is not drawn (phone width).
 */
export interface FolderPlace {
  row: ElementNode<"ui-row">;
  at: number;
  beside: string;
  /** Called when the folder chip enters or leaves the row: the branch chip then joins it as the first half of one block, or stands alone. */
  joined: (on: boolean) => void;
}

export class FolderPicker {
  readonly popover: ElementNode<"ui-popover">;
  private w: Words;
  private size: ViewSize;
  private facts: FolderFacts = { some: false, row: null, branch: null };
  /**
   * The chip is in its row, straight after the branch chip and its quick buttons: a child of the
   * same row, so the two chips share what room a narrow top bar leaves and each cuts its own label.
   * A chip taken out is gone for good: the next one shown is a new node.
   */
  private shown = false;
  private readonly place: FolderPlace;
  private chip: ElementNode<"ui-chip"> = this.newChip();
  private tooltip: ElementNode<"ui-tooltip"> = el("ui-tooltip", { for: this.chip.id, text: "" });
  /** What the dropdown is anchored on now: the folder chip, or the branch chip beside it. */
  private anchor = this.chip.id;
  private open = false;
  /** The whole list, as last read; kept from one opening to the next. */
  private list: WorktreesOk | null = null;
  private reading = false;
  private failed = false;
  private asked = 0;
  private filter = "";
  /** The filter, in `filterBox` while the dropdown is open on a long list. */
  private filterField: ElementNode<"ui-text-field"> | null = null;
  private readonly filterBox: ElementNode<"ui-stack"> = el("ui-stack", { gap: 1 });
  private readonly intro: WireText;
  private readonly notes: ElementNode<"ui-stack"> = el("ui-stack", { gap: 1 });
  private noted = 0;
  private readonly listbox: ElementNode<"ui-listbox">;
  /** The favourites, shared with the branch selector: a starred worktree is listed first. */
  private readonly picks: Picks;
  /** Called as the dropdown opens: the branch selector closes its own dropdown and menu. */
  private readonly opening: () => void;

  constructor(w: Words, size: ViewSize, picks: Picks, place: FolderPlace, opening: () => void) {
    this.w = w;
    this.size = size;
    this.picks = picks;
    this.place = place;
    this.opening = opening;
    this.intro = text(w.t("fd.note"));
    this.listbox = el("ui-listbox", { label: w.t("wt.listLabel"), value: MAIN_VALUE, check: "start", options: [], groups: [] }, [], {
      change: ({ value }) => { this.choose(value); },
      toggle: ({ value, pressed }) => { this.star(value, pressed); },
    });
    this.popover = el("ui-popover", { open: false, anchor: this.chip.id, placement: "bottom-start", label: w.t("fd.label"), width: POPOVER_REM, compactWidth: "fill" }, [
      el("ui-stack", { gap: 2 }, [el("ui-text", { size: "small", emphasis: "low" }, [this.intro]), this.filterBox, this.notes, this.listbox]),
    ], { close: () => this.close() });
  }

  private newChip(): ElementNode<"ui-chip"> {
    return el("ui-chip", { caret: true, size: "small", icon: MAIN_ICON, label: "", join: "end", maxWidth: FOLDER_REM }, [], { press: () => this.toggle() });
  }

  /** What the folder looked at is called and drawn with, or null while there is no folder to choose: one checkout, no worktree. */
  face(): FolderFace | null {
    const slug = viewedFolder();
    return slug !== null || this.facts.some ? folderFace(this.w, slug, this.facts.row, this.facts.branch) : null;
  }

  setLocale(w: Words): void {
    this.w = w;
    const filter = w.t("fd.filter");
    send(setText(this.intro, w.t("fd.note")), setProp(this.popover, "label", w.t("fd.label")), setProp(this.listbox, "label", w.t("wt.listLabel")));
    if (this.filterField) send(setProp(this.filterField, "label", filter), setProp(this.filterField, "placeholder", filter), setProp(this.filterField, "keyHint", w.t("br.escKey")));
    this.draw();
  }

  setSize(size: ViewSize): void {
    this.size = size;
    this.drawChip();
  }

  /** What the branch selector read: whether there are worktrees, and the row of the one looked at. Only once the chips' row and `popover` are in the tree. */
  update(facts: FolderFacts): void {
    this.facts = facts;
    this.draw();
  }

  /** Closes the dropdown; a read under way is dropped, the list it had is kept for the next opening. */
  close(): void {
    if (!this.open) return;
    this.open = false;
    this.asked += 1;
    this.reading = false;
    send(setProp(this.popover, "open", false));
    this.drawFilter();
  }

  /** Opens the dropdown, or closes it: the chip's press, and at phone width the press of the folder's row in the branch dropdown. */
  toggle(): void {
    if (this.open) return this.close();
    this.opening();
    this.open = true;
    // The rows it knows are drawn before it opens: the shell then puts the focus on the row of
    // the folder looked at, and the arrow keys move from there.
    void this.read();
    send(setProp(this.popover, "open", true));
  }

  /** Reads every worktree for the open dropdown; a later opening's read wins over an earlier one. */
  private async read(): Promise<void> {
    const ask = ++this.asked;
    this.reading = true;
    this.drawList();
    const list = await readWorktrees(null);
    if (ask !== this.asked) return;
    this.reading = false;
    this.failed = list === null;
    this.list = list ?? this.list;
    this.drawList();
  }

  /** A row chosen: the shell looks at that folder, and tells every view; no branch is switched. */
  private choose(value: string): void {
    const slug = parseWorktreeValue(value);
    // The listbox showed the choice at once: put the folder looked at back.
    if (slug === undefined) return this.drawList();
    this.close();
    if (slug !== viewedFolder()) lookAt(slug);
  }

  private star(value: string, on: boolean): void {
    this.picks.star(value, on);
    this.drawList();
  }

  private draw(): void {
    this.drawChip();
    this.drawList();
  }

  /**
   * The chip, in the bar while there is a folder to choose, but at phone width: there the bar has
   * no room for a second chip (the branch selector's dropdown offers the folder instead, `face` and
   * `toggle`), and this dropdown opens under the branch chip.
   */
  private drawChip(): void {
    const slug = viewedFolder();
    const some = slug !== null || this.facts.some;
    const inBar = some && this.size !== "compact";
    const { row, at, beside } = this.place;
    if (!some) this.close();
    if (!inBar && this.shown) {
      // The chip taken out is gone for good: a new one stands ready for the next time.
      const gone = [remove(row, at + 1), remove(row, at)];
      this.chip = this.newChip();
      this.tooltip = el("ui-tooltip", { for: this.chip.id, text: "" });
      this.shown = false;
      send(...gone);
      this.place.joined(false);
    }
    if (inBar && !this.shown) {
      send(insert(row, at, this.chip), insert(row, at + 1, this.tooltip));
      this.shown = true;
      this.place.joined(true);
    }
    const anchor = inBar ? this.chip.id : beside;
    if (anchor !== this.anchor) send(setProp(this.popover, "anchor", anchor));
    this.anchor = anchor;
    if (!inBar) return;
    const face = folderFace(this.w, slug, this.facts.row, this.facts.branch);
    send(
      setProp(this.chip, "label", face.name),
      setProp(this.chip, "icon", face.icon),
      setProp(this.chip, "tone", face.tone),
      setProp(this.tooltip, "text", face.tooltip),
    );
  }

  /** The filter: there while the dropdown is open on a long list, a new field each time (it starts empty). */
  private drawFilter(): void {
    const want = this.open && this.list !== null && this.list.worktrees.length >= FILTER_FROM;
    if (want === (this.filterField !== null)) return;
    if (!want) {
      this.filterField = null;
      this.filter = "";
      send(remove(this.filterBox, 0));
      return;
    }
    const label = this.w.t("fd.filter");
    this.filterField = el("ui-text-field", { label, labelHidden: true, placeholder: label, search: true, keyHint: this.w.t("br.escKey") }, [], {
      input: ({ value }) => {
        this.filter = value;
        this.drawList();
      },
    });
    send(insert(this.filterBox, 0, this.filterField));
  }

  /** The open dropdown's rows and what it says above them: a worktree gone, the list being read or not read, no match. */
  private drawList(): void {
    if (!this.open) return;
    this.drawFilter();
    const viewed = viewedFolder();
    const rows = folderList(this.w, { list: this.list, viewed, row: this.facts.row, favorites: this.picks.favorites, filter: this.filter });
    const notes: ElementNode[] = [];
    const gone = goneFolder();
    if (viewed === null && gone !== null) notes.push(el("ui-text", { size: "small", tone: "warning" }, [this.w.t("wt.wentBack", { slug: gone })]));
    if (this.reading) notes.push(small(this.w.t("fd.reading")));
    else if (this.failed) notes.push(small(this.w.t("fd.unreadable")));
    if (rows.empty !== null) notes.push(small(rows.empty));
    send(
      ...refill(this.notes, this.noted, notes),
      setProp(this.listbox, "options", rows.options),
      setProp(this.listbox, "groups", rows.groups),
      setProp(this.listbox, "value", rows.value),
    );
    this.noted = notes.length;
  }
}
