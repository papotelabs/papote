// The Review pane's list for choosing what to review, while no review is open and behind Review
// something else (review.ts shows it): the filter and Refresh, the chips All / Conversations / Pull
// requests / Branches, then one list per group (reviewChoose.ts), a click, Space or Enter on a row
// opening it at once, the line that counts the worktrees left out, with Show them, and under All the
// one that counts the branches listed under Branches, with Show branches. It reads the
// started reviews and the main checkout's changes itself, again each time it is shown; the pane
// gives the worktrees, the branches and the pull requests it reads for the two-sided picker. Each
// part loads and fails on its own, said in its group with Retry; a read that failed after one that
// came keeps its rows, said not refreshed. What changed is drawn in its place only: the chips and
// Show them keep their nodes (props and texts set), a group whose notes stay keeps its list (its
// rows drawn again under their keys), so the focus stays where it is. A row holds what a
// `ui-list-item` takes: its title, `base ← head`, then texts, a badge and the time of its last mark;
// the list moves with ↑ ↓, as it takes no keys of a view's (j and k stay the screen's).

import { el, refill, send, setProp, setText, text, type ElementNode, type MutationRecord, type Outcome, type WireText } from "@papote/plugin/view";
import type { Ahead, StartedOk } from "../shared/review.ts";
import type { Changes } from "../shared/types.ts";
import type { Backend } from "./data.ts";
import { failureOf, notLoaded } from "./failures.ts";
import { CHOOSE_CHIPS, GROUPS, chooseList, filledOf, fillKeys, type ChooseChip, type ChooseData, type ChooseList, type Choice, type Filled, type Group, type Opening } from "./reviewChoose.ts";
import { fallbackBase } from "./reviewPair.ts";
import { pullsRefusal, staleNote, unlistedNode } from "./reviewPaneParts.ts";
import { share } from "./reviewShare.ts";
import type { PaneSources } from "./reviewSources.ts";
import type { Words } from "./strings.ts";

export interface ChooserHost {
  words(): Words;
  backend(): Backend;
  /** The worktrees, branches and pull requests the pane reads for its pickers too. */
  sources: PaneSources;
  open(opening: Opening): void;
  refresh(): void;
}

type Pulls = PaneSources["pulls"];
type Note = { key: string; node: ElementNode };

/** A group's place: its children, what they were drawn from, and its list while it has one. */
interface Slot {
  node: ElementNode<"ui-stack">;
  count: number;
  /** The notes and whether a list is drawn: a change draws the group again. */
  shape: string;
  list: ElementNode<"ui-item-list"> | null;
  /** The rows: a change draws the list's rows again, the list kept. */
  rows: string;
  rowCount: number;
}

/** A line under the list kept while it shows: its place, and its texts to set. */
interface FootLine {
  box: ElementNode<"ui-stack">;
  shown: boolean;
  texts: { node: WireText; said: string }[];
  /** What its button does. */
  press: () => void;
}

export class Chooser {
  private readonly host: ChooserHost;
  private chip: ChooseChip = "all";
  private text = "";
  private showHidden = false;
  private started: Outcome<StartedOk> | null = null;
  private main: Outcome<Changes> | null = null;
  /** The last read of the started reviews, or of the main checkout, failed after one that came: its rows are from that one. */
  private startedStale = false;
  private mainStale = false;
  private readonly filled = new Map<string, Filled>();
  /** The started reviews whose counts are read and not in yet: their rows say they are being counted. */
  private readonly counting = new Set<string>();
  /** The Branches rows' commits, read after the started reviews' counts; null: not read. */
  private ahead: Outcome<Ahead> | null = null;
  /** Counts the folders read: an answer of an earlier one is dropped. */
  private seq = 0;
  /** Counts the reads of the counts: an older one still under way stops. */
  private pass = 0;
  /** What each row drawn opens, by its key. */
  private opens = new Map<string, Opening>();
  private field: ElementNode<"ui-text-field"> | null = null;
  private readonly chipNodes = new Map<ChooseChip, { node: ElementNode<"ui-chip">; label: string; selected: boolean }>();
  private readonly slots = new Map<Group, Slot>();
  private noMatch: FootLine | null = null;
  private hiddenLine: FootLine | null = null;
  private branchLine: FootLine | null = null;

  constructor(host: ChooserHost) {
    this.host = host;
  }

  /** Another folder or workspace: what was read of the one before is dropped, its late answers too. */
  reset(): void {
    this.seq += 1;
    this.started = null;
    this.main = null;
    this.startedStale = false;
    this.mainStale = false;
    this.filled.clear();
    this.counting.clear();
    this.ahead = null;
  }

  /** Its parts in the order of their cost: the started reviews, the main checkout, the counts. */
  async reread(): Promise<void> {
    await this.readStarted();
    await this.readMain();
    await this.fill();
  }

  /** The started reviews: the cheapest read, first. */
  async readStarted(): Promise<void> {
    const seq = this.seq;
    const read = await this.host.backend().reviewStarted();
    if (seq !== this.seq) return;
    this.startedStale = this.failed(read) && this.started !== null && !this.failed(this.started);
    if (!this.startedStale) this.started = read;
    // The rows to be counted say so from the first frame: their marks count a file edited since as viewed.
    for (const key of fillKeys(this.started?.ok === true ? this.started.value.reviews : [])) if (!this.filled.has(key)) this.counting.add(key);
    this.paint();
  }

  /** The main checkout's uncommitted files. */
  async readMain(): Promise<void> {
    const seq = this.seq;
    const read = await this.host.backend().mainChanges();
    if (seq !== this.seq) return;
    this.mainStale = this.failed(read) && this.main !== null && !this.failed(this.main);
    if (!this.mainStale) this.main = read;
    this.paint();
  }

  private failed(read: Outcome<unknown>): boolean {
    return failureOf(this.host.words(), read) !== null;
  }

  /**
   * The counts of the newest started reviews ("6 of 14", edited since), one `review.open` each, at
   * most FILL_MAX and never a pull request's (it would fetch from GitHub), behind every other read;
   * then told to the tab's page for choosing (`tell`).
   */
  async fill(): Promise<void> {
    const seq = this.seq;
    const pass = ++this.pass;
    const started = this.started?.ok === true ? this.started.value.reviews : [];
    const keys = new Set(fillKeys(started));
    for (const s of started.filter((r) => keys.has(r.key))) {
      const read = await this.host.backend().reviewOpen(s.source, null);
      if (seq !== this.seq || pass !== this.pass) return;
      // Not counted: the row says its marks, as one past FILL_MAX does.
      if (read.ok && read.value.state === "ok") this.filled.set(s.key, filledOf(read.value));
      else this.filled.delete(s.key);
      this.counting.delete(s.key);
      this.paint();
    }
    // Then the Branches rows' commits: one git call counts them all, against the base their rows name.
    const branches = this.host.sources.branches;
    if (branches !== null) {
      const read = await this.host.backend().reviewAhead(fallbackBase(branches));
      if (seq !== this.seq || pass !== this.pass) return;
      this.ahead = read;
      this.paint();
    }
    this.tell();
  }

  /** The counts read, to the tab's page for choosing: it offers to continue a review with files left. */
  tell(): void {
    if (this.filled.size > 0) share({ kind: "started", review: {}, filled: Object.fromEntries(this.filled) });
  }

  private data(): ChooseData {
    const src = this.host.sources;
    const pulls = src.pulls;
    const listed = pulls !== null && pulls !== "loading" && pulls.ok && pulls.value.state === "ok" ? pulls.value : null;
    return { started: this.started, filled: this.filled, trees: src.treesRead, branches: src.branches, pulls: listed?.pulls ?? null, pullsWhole: listed !== null && !listed.more, main: this.main, ahead: this.ahead, counting: this.counting };
  }

  // Drawing ------------------------------------------------------------------------------------

  /** The nodes drawn before are gone. */
  forget(): void {
    this.field = null;
    this.chipNodes.clear();
    this.slots.clear();
    this.noMatch = null;
    this.hiddenLine = null;
    this.branchLine = null;
  }

  /** The filter row, the chips, a place per group and the foot. */
  draw(): ElementNode[] {
    const w = this.host.words();
    this.forget();
    this.field = el("ui-text-field", { label: w.t("rv.ch.filter"), labelHidden: true, placeholder: w.t("rv.ch.filterPlaceholder"), value: this.text, search: true }, [], {
      input: ({ value }) => {
        this.text = value;
        this.paint();
      },
    });
    const refresh = el("ui-icon-button", { icon: "refresh-cw", label: w.t("rv.ch.refresh"), size: "small" }, [], { press: () => this.host.refresh() });
    const list = this.build();
    const chips = el("ui-row", { gap: 1, align: "center", wrap: true }, CHOOSE_CHIPS.map((c) => this.chipNode(c, list.counts)));
    const body = GROUPS.map((group) => {
      const parts = this.parts(group, list);
      const drawn = this.groupNodes(group, parts);
      const node = el("ui-stack", { gap: 0 }, drawn.nodes);
      this.slots.set(group, { node, count: drawn.nodes.length, shape: parts.shape, list: drawn.list, rows: parts.rows, rowCount: parts.choices.length });
      return node;
    });
    this.noMatch = this.footLine(this.noMatchTexts(list));
    this.hiddenLine = this.footLine(this.hiddenTexts(list), () => (this.showHidden = !this.showHidden));
    // Show branches leaves the line (Branches lists them now): the focus goes to the filter rather than to the page.
    this.branchLine = this.footLine(this.branchTexts(list), () => {
      this.chip = "branches";
      this.focusFilter();
    });
    const foot = el("ui-stack", { gap: 1 }, [this.noMatch.box, this.hiddenLine.box, this.branchLine.box]);
    return [el("ui-row", { gap: 1, align: "center" }, [this.field, refresh]), chips, el("ui-stack", { gap: 0 }, body), foot];
  }

  /** What changed is drawn again in its place: the chips' props, the groups whose notes or rows changed, the foot's lines. */
  paint(): void {
    if (this.noMatch === null || this.hiddenLine === null || this.branchLine === null) return;
    const list = this.build();
    const out: MutationRecord[] = this.paintChips(list.counts);
    for (const group of GROUPS) {
      const slot = this.slots.get(group);
      if (slot !== undefined) out.push(...this.paintGroup(group, slot, list));
    }
    out.push(...this.paintFoot(this.noMatch, this.noMatchTexts(list)), ...this.paintFoot(this.hiddenLine, this.hiddenTexts(list)), ...this.paintFoot(this.branchLine, this.branchTexts(list)));
    if (out.length > 0) send(...out);
  }

  /** `/`: the filter takes the focus. */
  focusFilter(): void {
    if (this.field === null) return;
    send(setProp(this.field, "autoFocus", false), setProp(this.field, "autoFocus", true));
  }

  private build(): ChooseList {
    const list = chooseList(this.host.words(), this.data(), { chip: this.chip, text: this.text, showHidden: this.showHidden });
    this.opens = new Map(list.groups.flatMap((g) => g.choices.flatMap((c) => (c.open === undefined ? [] : [[c.key, c.open] as const]))));
    return list;
  }

  private chipLabel(c: ChooseChip, counts: ChooseList["counts"]): string {
    const w = this.host.words();
    const name = w.t(`rv.ch.chip.${c}`);
    const n = c === "conversations" ? counts.conversations : c === "pulls" ? counts.pulls : c === "branches" ? counts.branches : null;
    return n === null ? name : w.t("rv.ch.chipCount", { label: name, count: n });
  }

  private chipNode(c: ChooseChip, counts: ChooseList["counts"]): ElementNode {
    const label = this.chipLabel(c, counts);
    const selected = this.chip === c;
    const node = el("ui-chip", { label, selected, size: "small" }, [], {
      press: () => {
        this.chip = c;
        this.paint();
      },
    });
    this.chipNodes.set(c, { node, label, selected });
    return node;
  }

  private paintChips(counts: ChooseList["counts"]): MutationRecord[] {
    const out: MutationRecord[] = [];
    for (const [c, kept] of this.chipNodes) {
      const label = this.chipLabel(c, counts);
      const selected = this.chip === c;
      if (label !== kept.label) out.push(setProp(kept.node, "label", label));
      if (selected !== kept.selected) out.push(setProp(kept.node, "selected", selected));
      this.chipNodes.set(c, { node: kept.node, label, selected });
    }
    return out;
  }

  /** Whether a group's notes show under the chip picked. */
  private noted(group: Group): boolean {
    if (this.chip === "all") return group !== "branches" && group !== "hidden";
    return (group === "conversations" && this.chip === "conversations") || (group === "pulls" && this.chip === "pulls") || (group === "branches" && this.chip === "branches");
  }

  private parts(group: Group, list: ChooseList): { choices: Choice[]; notes: Note[]; shape: string; rows: string } {
    const choices = list.groups.find((g) => g.group === group)?.choices ?? [];
    // A filter that finds nothing in a group leaves out its notes too: they are not what was looked for.
    const filtered = this.text.trim() !== "" && choices.length === 0;
    const notes = this.noted(group) && !filtered ? this.notes(group, list) : [];
    return { choices, notes, shape: JSON.stringify([notes.map((n) => n.key), choices.length > 0]), rows: JSON.stringify(choices) };
  }

  private groupNodes(group: Group, parts: { choices: Choice[]; notes: Note[] }): { nodes: ElementNode[]; list: ElementNode<"ui-item-list"> | null } {
    if (parts.choices.length === 0 && parts.notes.length === 0) return { nodes: [], list: null };
    const name = this.host.words().t(`rv.ch.group.${group}`);
    const list = parts.choices.length === 0 ? null : this.listNode(name, parts.choices);
    const children: ElementNode[] = [el("ui-text", { size: "small", emphasis: "low" }, [name]), ...parts.notes.map((n) => n.node), ...(list === null ? [] : [list])];
    return { nodes: [el("ui-stack", { gap: 1, padBlock: 1 }, children)], list };
  }

  private paintGroup(group: Group, slot: Slot, list: ChooseList): MutationRecord[] {
    const parts = this.parts(group, list);
    if (parts.shape !== slot.shape) {
      const drawn = this.groupNodes(group, parts);
      const out = refill(slot.node, slot.count, drawn.nodes);
      Object.assign(slot, { count: drawn.nodes.length, shape: parts.shape, list: drawn.list, rows: parts.rows, rowCount: parts.choices.length });
      return out;
    }
    if (parts.rows === slot.rows || slot.list === null) return [];
    // The list stays: a row drawn again under its key keeps the focus.
    const out = refill(slot.list, slot.rowCount, parts.choices.map((c) => this.rowNode(c)));
    Object.assign(slot, { rows: parts.rows, rowCount: parts.choices.length });
    return out;
  }

  private listNode(label: string, choices: Choice[]): ElementNode<"ui-item-list"> {
    const go = (key: string): void => {
      const open = this.opens.get(key);
      if (open !== undefined) this.host.open(open);
    };
    // No selection kept: a click on the row picked before opens it again.
    return el("ui-item-list", { label, density: "compact", selected: [] }, choices.map((c) => this.rowNode(c)), {
      select: ({ key }) => go(key),
      activate: ({ key }) => go(key),
    });
  }

  /** A row: its title and `base ← head`, then what a `ui-list-item` takes, side by side (a pane of 264 px wraps them). */
  private rowNode(c: Choice): ElementNode {
    const children: ElementNode[] = c.facts.map((f) => el("ui-text", { size: "small", emphasis: "low" }, [f]));
    if (c.badge !== undefined) children.push(el("ui-badge", { tone: c.badge.tone }, [c.badge.label]));
    if (c.at !== undefined) children.push(el("ui-text", { size: "small", emphasis: "low" }, [el("ui-time", { at: c.at * 1000, precision: "minute" })]));
    return el("ui-list-item", { key: c.key, label: c.title, icon: c.icon, ...(c.detail === "" ? {} : { detail: c.detail }), ...(c.open === undefined ? { dim: true } : {}) }, children);
  }

  /** What a group says besides its rows: still reading, not loaded (Retry), not refreshed (Retry), refused, cut. */
  private notes(group: Group, list: ChooseList): Note[] {
    const w = this.host.words();
    const stale = (retry: () => void): Note => ({ key: "stale", node: staleNote(w, retry) });
    if (group === "branches") return this.branchNotes(list);
    if (group === "started") {
      const s = this.started;
      // Read again, then counted: a row left "Counting…" would never change.
      const again = () => void this.readStarted().then(() => this.fill());
      if (s !== null && this.failed(s)) return [{ key: "failed", node: notLoaded(w, "missing.started", again) }];
      const out = this.startedStale ? [stale(again)] : [];
      if (s?.ok === true && s.value.more) out.push(low(`cut:${s.value.reviews.length}`, w.t("rv.ch.startedCut", { count: s.value.reviews.length })));
      return out;
    }
    if (group === "conversations") return this.treeNotes();
    if (group === "pulls") return this.pullNotes(this.host.sources.pulls);
    if (group !== "uncommitted" || this.main === null) return [];
    if (this.failed(this.main)) return [{ key: "failed", node: notLoaded(w, "missing.main", () => void this.readMain()) }];
    return this.mainStale ? [stale(() => void this.readMain())] : [];
  }

  /** Under Branches, with no branch row: why (still reading, not loaded with Retry, what the folder is, all started, only the base). */
  private branchNotes(list: ChooseList): Note[] {
    const w = this.host.words();
    if (list.groups.some((g) => g.group === "branches")) return this.aheadNote();
    const src = this.host.sources;
    if (src.branches === null) {
      const read = src.branchesRead;
      if (read === null) return [{ key: "loading", node: el("ui-spinner", { label: w.t("rv.ch.branchesLoading") }) }];
      // A failed read says so with Retry, a folder Git cannot read here says what it is: never "Reading…" for ever.
      const state = read.ok && failureOf(w, read) === null && read.value.state !== "ok" ? read.value.state : null;
      return [{ key: state === null ? "failed" : `state:${state}`, node: unlistedNode(w, read, () => void src.readLists().then(() => this.paint())) }];
    }
    const started = list.groups.some((g) => g.group === "started");
    if (started) return [low("started", w.t("rv.ch.branchesStarted"))];
    // Branches there are, with no commit the base lacks: nothing new to review on them.
    if (list.branchesEmpty > 0) return [low("empty", w.plural("rv.ch.branchesNoCommits", list.branchesEmpty))];
    return [low("none", w.t("rv.ch.branchesNone"))];
  }

  /** Over the branch rows: why their commits were not counted, once (an older git, a base it lacks, out of time). */
  private aheadNote(): Note[] {
    const read = this.ahead;
    if (read === null || (read.ok && read.value.state === "ok")) return [];
    const reason = read.ok && read.value.state === "failed" && read.value.message !== "" ? read.value.message : this.host.words().t("rv.ch.notCounted");
    return [low(`ahead:${reason}`, this.host.words().t("rv.ch.aheadFailed", { reason }))];
  }

  private treeNotes(): Note[] {
    const w = this.host.words();
    const src = this.host.sources;
    const trees = src.treesRead;
    const retry = (): void => void src.readLists().then(() => this.paint());
    if (trees === null) return [{ key: "loading", node: el("ui-spinner", { label: w.t("rv.ch.treesLoading") }) }];
    if (this.failed(trees)) return [{ key: "failed", node: notLoaded(w, "missing.worktrees", retry) }];
    const out: Note[] = src.treesStale ? [{ key: "stale", node: staleNote(w, retry) }] : [];
    if (!trees.ok) return out;
    const t = trees.value;
    if (t.state !== "ok") return [...out, { key: `refused:${t.message}`, node: el("ui-text", { size: "small", tone: "warning" }, [t.message]) }];
    if (t.total > t.worktrees.length) out.push(low(`cut:${t.worktrees.length}/${t.total}`, w.t("rv.ch.treesCut", { listed: t.worktrees.length, total: t.total })));
    return out;
  }

  private pullNotes(pulls: Pulls): Note[] {
    const w = this.host.words();
    const retry = (): void => void this.host.sources.loadPulls(true);
    if (pulls === null || pulls === "loading") return [{ key: "loading", node: el("ui-spinner", { label: w.t("rv.ch.pullsLoading") }) }];
    if (this.failed(pulls) || !pulls.ok) return [{ key: "failed", node: notLoaded(w, "missing.pulls", retry) }];
    const out: Note[] = this.host.sources.pullsStale ? [{ key: "stale", node: staleNote(w, retry) }] : [];
    const answer = pulls.value;
    if (answer.state !== "ok") out.push(low(`refused:${answer.reason ?? answer.message}`, pullsRefusal(w, answer)));
    else if (answer.more) out.push(low("more", w.t("rv.pulls.more")));
    return out;
  }

  // The foot ----------------------------------------------------------------------------------

  /** That nothing matches the filter; null while something does, or a list is still being read. */
  private noMatchTexts(list: ChooseList): string[] | null {
    const pulls = this.host.sources.pulls;
    const reading = this.started === null || this.main === null || this.host.sources.treesRead === null || pulls === null || pulls === "loading";
    const none = !reading && this.text.trim() !== "" && list.groups.every((g) => g.group === "else");
    return none ? [this.host.words().t("rv.ch.noMatch")] : null;
  }

  /** Under All with no filter: the branches it leaves out, and Show branches; null when there are none. */
  private branchTexts(list: ChooseList): string[] | null {
    if (list.branchesUnlisted === 0) return null;
    const w = this.host.words();
    return [w.plural("rv.ch.branchesUnder", list.branchesUnlisted), w.t("rv.ch.showBranches")];
  }

  /** The worktrees left out, and Show them or Hide them; null while none is, or the chip shows no conversation. */
  private hiddenTexts(list: ChooseList): string[] | null {
    if (list.hidden === 0 || (this.chip !== "all" && this.chip !== "conversations")) return null;
    const w = this.host.words();
    return [w.plural("rv.ch.hidden", list.hidden), w.t(this.showHidden ? "rv.ch.hide" : "rv.ch.show")];
  }

  /** A line under the list; `press`: what its button does, when it has one. */
  private footLine(texts: string[] | null, press: () => void = () => undefined): FootLine {
    const line: FootLine = { box: el("ui-stack", { gap: 0 }, []), shown: false, texts: [], press };
    if (texts !== null) {
      line.box = el("ui-stack", { gap: 0 }, [this.footNode(line, texts)]);
      line.shown = true;
    }
    return line;
  }

  /** A foot line's node, its texts kept in `line` to be set later. */
  private footNode(line: FootLine, texts: string[]): ElementNode {
    line.texts = texts.map((said) => ({ node: text(said), said }));
    const [first, toggle] = line.texts;
    const lead = el("ui-text", { size: "small", emphasis: "low" }, first === undefined ? [] : [first.node]);
    if (toggle === undefined) return lead;
    const button = el("ui-button", { size: "small", emphasis: "low" }, [toggle.node], {
      press: () => {
        line.press();
        this.paint();
      },
    });
    return el("ui-row", { gap: 1, align: "center", wrap: true }, [lead, button]);
  }

  /** A foot line shown or gone, or its texts set: its button stays the node the person pressed. */
  private paintFoot(line: FootLine, texts: string[] | null): MutationRecord[] {
    const shown = texts !== null;
    if (shown !== line.shown) {
      const out = refill(line.box, line.shown ? 1 : 0, texts === null ? [] : [this.footNode(line, texts)]);
      line.shown = shown;
      return out;
    }
    if (texts === null) return [];
    return line.texts.flatMap((t, i) => {
      const said = texts[i] ?? "";
      if (said === t.said) return [];
      t.said = said;
      return [setText(t.node, said)];
    });
  }
}

const low = (key: string, said: string): Note => ({ key, node: el("ui-text", { size: "small", emphasis: "low" }, [said]) });
