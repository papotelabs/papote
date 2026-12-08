// The Changes pane (wiki: Git plugin › The tab and the panes), in the Git tab's rail (`bar:
// tab:git`): the branch, a commit box (message, Amend, Commit, Push), then a virtual `ui-tree` of
// the groups Conflicts, Staged, Changes and Untracked, each with its folders and files. A file's
// row has its status letter and counts, and Stage or Unstage; a folder's and a group's row stage
// or unstage what is beneath. A click or Enter on a file opens its diff in the tab. One write
// runs at a time (stage, unstage, commit, push): the buttons are off meanwhile, and the answer is
// said under the commit box. At most `maxStatusFiles` files are listed; above it the pane says
// how many there are and offers a filter. A pane does not know its workspace's address, so a file
// opens through `navigate` with a `papote:git/…` link. It reads the repository when it starts, on
// Refresh, after a write, and when another of Git's views read something new (the notice
// `changes`) or a branch moved (`branch`); it watches no file itself.

import { ROOT_ID, el, insert, navigate, onContext, onEnvironmentChange, onInit, remove, send, setProp, virtualRows, type ElementNode, type MutationRecord, type Tone, type VirtualRows } from "@papote/plugin/view";
import type { Changes, ChangesOk, EditRefusal } from "../shared/types.ts";
import { fileKey, groupTarget, treeRows, type TreeRow } from "./changeTree.ts";
import { Backend, type EditTarget } from "./data.ts";
import { changesOf, diffHref, letterTone, pickChange, routePlace, type Place } from "./model.ts";
import { branchLine, letterBadge, readOnNotices, stateNotice } from "./parts.ts";
import { words, type Words } from "./strings.ts";

/** How long the filter waits after a key before it reads the repository again. */
const FILTER_DELAY_MS = 250;

/** The catalogue key of a row's Stage or Unstage button label. */
function actionKey(kind: TreeRow["kind"], stage: boolean) {
  if (kind === "file") return stage ? "stageFile" : "unstageFile";
  return stage ? "stageIn" : "unstageIn";
}

/** The icon prop of a row: a file's, or a folder's open or closed; a group has none. */
function rowIcon(r: TreeRow): { icon?: string } {
  if (r.kind === "file") return { icon: "file" };
  if (r.kind === "folder") return { icon: r.expanded ? "folder-open" : "folder" };
  return {};
}

/** What the last write said, under the commit box; `publish`: offer to publish the branch. */
interface Note {
  tone: Tone;
  text: string;
  publish?: boolean;
}

/** The nodes of the pane while it shows a repository: updated where they stand, so focus and scroll stay. */
interface Ui {
  head: ElementNode<"ui-stack">;
  list: ElementNode<"ui-tree">;
  rows: VirtualRows;
  area: ElementNode<"ui-text-area">;
  amend: ElementNode<"ui-checkbox">;
  commitButton: ElementNode<"ui-button">;
  options: ElementNode<"ui-row">;
  pushSlot: ElementNode<"ui-row">;
  feedback: ElementNode<"ui-stack">;
  box: ElementNode<"ui-stack">;
}

/** The records that put `node` in place of the child at `index` of `parent`. */
function replace(parent: ElementNode, index: number, node: ElementNode): MutationRecord[] {
  return [remove(parent, index), insert(parent, index, node)];
}

class ChangesPane {
  private w: Words;
  private backend: Backend;
  private changes: Changes | null = null;
  private error: string | null = null;
  private filter = "";
  private place: Place | null = null;
  private root: ElementNode<"ui-stack"> | null = null;
  private filterBox: ElementNode<"ui-stack"> | null = null;
  private body: ElementNode<"ui-stack"> | null = null;
  private ui: Ui | null = null;
  private asked = 0;
  /** Reads under way: a notice that comes meanwhile is about one of them, and is not followed. */
  reading = 0;
  private filterShown = false;
  private typing: ReturnType<typeof setTimeout> | null = null;
  /** The tree's visible rows; the keys of the groups and folders the person closed. */
  private rows: TreeRow[] = [];
  private readonly collapsed = new Set<string>();
  private message = "";
  private amend = false;
  /** The box is to be emptied (a commit worked): the next draw sets the field back. */
  private clearBox = false;
  private busy = false;
  private note: Note | null = null;

  constructor(locale: string) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.mount();
  }

  setRoute(context: Record<string, unknown>): void {
    this.place = routePlace(context);
  }

  get fingerprint(): string | null {
    return this.changes?.state === "ok" ? this.changes.fingerprint : null;
  }

  async load(): Promise<void> {
    const seq = ++this.asked;
    this.reading += 1;
    const read = await this.backend.changes(this.filter).finally(() => (this.reading -= 1));
    if (seq !== this.asked) return;
    this.changes = read.ok ? read.value : this.changes;
    this.error = read.ok ? null : read.reason;
    this.render();
  }

  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.filterShown = this.needsFilter();
    this.filterBox = el("ui-stack", { gap: 0 }, this.filterShown ? [this.filterField()] : []);
    this.body = el("ui-stack", { gap: 1 }, this.draw());
    this.root = el("ui-stack", { gap: 2, pad: 2 }, [this.filterBox, this.body]);
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
  }

  render(): void {
    if (!this.root || !this.body || !this.filterBox) return;
    const out: MutationRecord[] = [];
    // The filter field stays once shown: drawing it again would take the person's focus away.
    if (this.needsFilter() && !this.filterShown) {
      this.filterShown = true;
      out.push(insert(this.filterBox, 0, this.filterField()));
    }
    if (this.ui !== null && this.changes?.state === "ok") out.push(...this.refresh(this.ui, this.changes));
    else {
      this.body = el("ui-stack", { gap: 1 }, this.draw());
      out.push(remove(this.root, 1), insert(this.root, 1, this.body));
    }
    send(...out);
  }

  private needsFilter(): boolean {
    return this.filter !== "" || (this.changes?.state === "ok" && this.changes.truncated);
  }

  private filterField(): ElementNode<"ui-text-field"> {
    return el("ui-text-field", { label: this.w.t("filterLabel"), placeholder: this.w.t("filterPlaceholder"), value: this.filter }, [], {
      input: ({ value }) => {
        this.filter = value;
        // Each read runs git a few times: wait until the typing pauses.
        if (this.typing !== null) clearTimeout(this.typing);
        this.typing = setTimeout(() => {
          this.typing = null;
          void this.load();
        }, FILTER_DELAY_MS);
      },
    });
  }

  private refreshButton(): ElementNode<"ui-icon-button"> {
    return el("ui-icon-button", { icon: "refresh-cw", label: this.w.t("refreshLabel"), size: "small" }, [], { press: () => void this.load() });
  }

  private draw(): ElementNode[] {
    const w = this.w;
    this.ui = null;
    if (this.changes === null) {
      if (this.error === null) return [el("ui-spinner", { label: w.t("loading") })];
      return [el("ui-error-state", { title: w.t("loadFailed", { reason: this.error }), retryLabel: w.t("tryAgain") }, [], { retry: () => void this.load() })];
    }
    if (this.changes.state !== "ok") return [...stateNotice(w, this.changes), el("ui-row", {}, [el("ui-button", { size: "small", icon: "refresh-cw" }, [w.t("refresh")], { press: () => void this.load() })])];
    const changes = this.changes;
    this.rows = this.treeOf(changes);
    const head = this.head(changes);
    const list = this.drawTree(changes);
    const box = this.commitBox(changes);
    this.ui = { head, ...list, ...box };
    return [head, box.box, list.list];
  }

  /** Updates the nodes in place: the head, the tree's rows and the box's buttons and notes. */
  private refresh(ui: Ui, changes: ChangesOk): MutationRecord[] {
    if (!this.body) return [];
    this.rows = this.treeOf(changes);
    const selected = this.selectedKey(changes);
    const head = this.head(changes);
    const pushSlot = this.pushSlot(changes);
    const feedback = this.feedback();
    const out = [
      ...replace(this.body, 0, head),
      setProp(ui.list, "count", this.rows.length),
      setProp(ui.list, "selected", selected === null ? [] : [selected]),
      ...ui.rows.refresh(),
      setProp(ui.commitButton, "disabled", !this.canCommit(changes)),
      setProp(ui.amend, "disabled", this.busy),
      ...replace(ui.options, 1, pushSlot),
      ...replace(ui.box, 2, feedback),
    ];
    if (this.clearBox) {
      this.clearBox = false;
      out.push(setProp(ui.area, "value", ""), setProp(ui.amend, "checked", false));
    }
    ui.head = head;
    ui.pushSlot = pushSlot;
    ui.feedback = feedback;
    return out;
  }

  private head(changes: ChangesOk): ElementNode<"ui-stack"> {
    const w = this.w;
    const nodes: ElementNode[] = [el("ui-row", { gap: 1, align: "center", justify: "between" }, [branchLine(w, changes), this.refreshButton()])];
    if (this.error !== null) nodes.push(el("ui-text", { tone: "danger", size: "small" }, [w.t("loadFailed", { reason: this.error })]));
    if (changes.operation) nodes.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("operation", { operation: changes.operation })]));
    nodes.push(...this.counts(changes));
    return el("ui-stack", { gap: 1 }, nodes);
  }

  private counts(changes: ChangesOk): ElementNode[] {
    const w = this.w;
    if (changes.files === 0) return [el("ui-text", { emphasis: "low", size: "small" }, [w.t("nothingChanged")])];
    const out: ElementNode[] = [];
    if (this.filter.trim() !== "" && changes.matched === 0) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("noMatch", { filter: this.filter.trim() })]));
    else if (this.filter.trim() !== "") out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("matchedOf", { matched: changes.matched, total: changes.files })]));
    else out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.plural("files", changes.files)]));
    if (changes.truncated) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("listedOf", { listed: changes.listed, total: changes.matched })]));
    if (changes.more) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("moreThan")]));
    return out;
  }

  // The commit box ---------------------------------------------------------------------------

  private canCommit(changes: ChangesOk): boolean {
    if (this.busy || this.message.trim() === "") return false;
    // A filtered or cut-off list may hide what is staged: the backend refuses if nothing is.
    return this.amend || changes.staged.length > 0 || this.filter.trim() !== "" || changes.truncated;
  }

  private commitBox(changes: ChangesOk): Pick<Ui, "area" | "amend" | "commitButton" | "options" | "pushSlot" | "feedback" | "box"> {
    const w = this.w;
    const area = el("ui-text-area", { label: w.t("commitLabel"), placeholder: w.t("commitPlaceholder"), value: this.message, rows: 3 }, [], {
      input: ({ value }) => {
        this.message = value;
        this.syncCommitButton();
      },
      submit: () => void this.commit(),
    });
    const amend = el("ui-checkbox", { label: w.t("amend"), checked: this.amend, disabled: this.busy }, [], {
      change: ({ checked }) => {
        this.amend = checked;
        this.syncCommitButton();
      },
    });
    const commitButton = el("ui-button", { size: "small", tone: "primary", icon: "check", disabled: !this.canCommit(changes) }, [w.t("commit")], { press: () => void this.commit() });
    const pushSlot = this.pushSlot(changes);
    const options = el("ui-row", { gap: 2, align: "center", wrap: true }, [commitButton, pushSlot, amend]);
    const feedback = this.feedback();
    const box = el("ui-stack", { gap: 1 }, [area, options, feedback]);
    return { area, amend, commitButton, options, pushSlot, feedback, box };
  }

  /** Typing or toggling Amend: only the Commit button can change, so only it is sent. */
  private syncCommitButton(): void {
    const changes = this.changes;
    if (this.ui && changes?.state === "ok") send(setProp(this.ui.commitButton, "disabled", !this.canCommit(changes)));
  }

  /** The Push button (nothing when there is no branch to push); a slot, so it can change in place. */
  private pushSlot(changes: ChangesOk): ElementNode<"ui-row"> {
    const w = this.w;
    if (changes.branch === null || changes.detached || changes.unborn) return el("ui-row", { gap: 1 }, []);
    const label = changes.ahead ? w.t("pushAhead", { count: changes.ahead }) : w.t("push");
    return el("ui-row", { gap: 1 }, [el("ui-button", { size: "small", icon: "arrow-up", disabled: this.busy }, [label], { press: () => void this.push(false) })]);
  }

  /** What the last write said, or that one is running; Publish branch when push found no upstream. */
  private feedback(): ElementNode<"ui-stack"> {
    const w = this.w;
    const nodes: ElementNode[] = [];
    if (this.busy) nodes.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("working")]));
    else if (this.note !== null) {
      nodes.push(el("ui-text", { tone: this.note.tone, size: "small" }, [this.note.text]));
      if (this.note.publish) nodes.push(el("ui-row", {}, [el("ui-button", { size: "small", icon: "upload", tone: "primary" }, [w.t("publish")], { press: () => void this.push(true) })]));
    }
    return el("ui-stack", { gap: 1 }, nodes);
  }

  // Writes -----------------------------------------------------------------------------------

  /** Runs one write: the buttons are off meanwhile; then its note is shown and the repository read again. */
  private async write(run: () => Promise<Note | null>): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.note = null;
    this.render();
    try {
      this.note = await run();
    } finally {
      this.busy = false;
    }
    await this.load();
  }

  /** The words of a refused write: ours for the reasons that need a setting, else the backend's. */
  private refused(refusal: EditRefusal): Note {
    return { tone: "danger", text: this.w.maybe(`edit.${refusal.reason}`, refusal.message) };
  }

  private failed(reason: string): Note {
    return { tone: "danger", text: this.w.t("editFailed", { reason }) };
  }

  private async stageOrUnstage(stage: boolean, target: EditTarget): Promise<void> {
    await this.write(async () => {
      const done = await (stage ? this.backend.stage(target) : this.backend.unstage(target));
      if (!done.ok) return this.failed(done.reason);
      return done.value.ok ? null : this.refused(done.value);
    });
  }

  private async commit(): Promise<void> {
    const changes = this.changes;
    if (changes?.state !== "ok" || !this.canCommit(changes)) return;
    await this.write(async () => {
      const done = await this.backend.commit(this.message, this.amend);
      if (!done.ok) return this.failed(done.reason);
      if (!done.value.ok) return this.refused(done.value);
      this.message = "";
      this.amend = false;
      this.clearBox = true;
      return { tone: "success", text: this.w.t(done.value.amended ? "amended" : "committed", { commit: done.value.commit }) };
    });
  }

  private async push(setUpstream: boolean): Promise<void> {
    await this.write(async () => {
      const done = await this.backend.push(setUpstream);
      if (!done.ok) return this.failed(done.reason);
      const answer = done.value;
      if (!answer.ok) {
        if (answer.reason !== "no-upstream") return this.refused(answer);
        return { tone: "warning", text: this.w.t("noUpstream", { branch: answer.branch ?? "", remote: answer.remote ?? "origin" }), publish: true };
      }
      const upstream = answer.upstream ?? `${answer.remote}/${answer.branch}`;
      if (answer.upToDate) return { tone: "success", text: this.w.t("upToDate") };
      return { tone: "success", text: this.w.t(answer.newBranch ? "published" : "pushed", { branch: answer.branch, upstream }) };
    });
  }

  // The tree ---------------------------------------------------------------------------------

  private treeOf(changes: ChangesOk): TreeRow[] {
    const w = this.w;
    const labels = { conflict: w.t("group.conflict"), staged: w.t("group.staged"), unstaged: w.t("group.unstaged"), untracked: w.t("group.untracked") };
    return treeRows(changes, this.collapsed, labels, w.locale);
  }

  /** The row to mark: the file the work area shows, in the change it shows. */
  private selectedKey(changes: ChangesOk): string | null {
    if (this.place === null || this.place.path === "") return null;
    const found = pickChange(changesOf(changes, this.place.path), this.place.side);
    return found === null ? null : fileKey(found.side, this.place.path);
  }

  /** A virtual `ui-tree`, as the Files Explorer's and the Wiki's: a click opens a file or opens and closes a folder. */
  private drawTree(changes: ChangesOk): { list: ElementNode<"ui-tree">; rows: VirtualRows } {
    const selected = this.selectedKey(changes);
    const rows = virtualRows({ insert, remove }, () => this.rows.length, (i) => this.rowNode(i), { margin: 20 });
    const list = el(
      "ui-tree",
      { count: this.rows.length, label: this.w.t("treeLabel"), density: "compact", typeahead: true, ...(selected !== null ? { selected: [selected] } : {}) },
      [],
      {
        range: ({ from, to }) => send(...rows.range(from, to)),
        toggle: ({ key, expanded }) => this.setOpen(key, expanded),
        // A click acts at once, as the links did; the arrows only move, Enter acts.
        select: ({ key, via }) => {
          if (via === "click") this.go(key);
        },
        activate: ({ key }) => this.go(key),
      },
    );
    rows.attach(list);
    return { list, rows };
  }

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    const r = this.rows[index];
    if (!r) return null;
    const props = {
      index,
      key: r.key,
      depth: r.depth,
      label: r.label,
      ...rowIcon(r),
      ...(r.kind !== "file" ? { expandable: true, expanded: r.expanded } : {}),
    };
    return el("ui-list-item", props, this.trailing(r));
  }

  /** What follows a row's name: a group's count, a file's rename, counts and letter; then Stage or Unstage. */
  private trailing(r: TreeRow): ElementNode[] {
    const out: ElementNode[] = [];
    if (r.kind === "group") out.push(el("ui-text", { emphasis: "low", size: "small" }, [new Intl.NumberFormat(this.w.locale).format(r.paths.length)]));
    if (r.change !== undefined) out.push(...this.changeParts(r.change, r.side));
    const action = this.action(r);
    if (action !== null) out.push(action);
    return out;
  }

  /** A changed file's rename, counts and status letter. */
  private changeParts(change: NonNullable<TreeRow["change"]>, side: TreeRow["side"]): ElementNode[] {
    const w = this.w;
    const out: ElementNode[] = [];
    if (change.from !== undefined) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("renamedFrom", { from: change.from })]));
    if (change.binary) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("binary")]));
    else if (change.submodule) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("submodule")]));
    else out.push(...this.countParts(change));
    out.push(letterBadge(change.letter, letterTone(change.letter, side)));
    return out;
  }

  /** The lines added and removed, each shown only when above zero. */
  private countParts(change: NonNullable<TreeRow["change"]>): ElementNode[] {
    const w = this.w;
    const out: ElementNode[] = [];
    if (change.added !== undefined && change.added > 0) out.push(el("ui-text", { tone: "success", size: "small" }, [w.t("added", { count: change.added })]));
    if (change.removed !== undefined && change.removed > 0) out.push(el("ui-text", { tone: "danger", size: "small" }, [w.t("removed", { count: change.removed })]));
    return out;
  }

  /** Stage (Unstage in the Staged group) for a file, a folder or a group; none for the Conflicts group. */
  private action(r: TreeRow): ElementNode<"ui-icon-button"> | null {
    const w = this.w;
    const stage = r.side !== "staged";
    // In Conflicts, staging marks a file resolved: only one file at a time, never a folder's or the group's.
    if (r.side === "conflict" && r.kind !== "file") return null;
    const name = r.label;
    const label = w.t(actionKey(r.kind, stage), { name });
    return el("ui-icon-button", { icon: stage ? "plus" : "minus", label, size: "small", disabled: this.busy }, [], { press: () => void this.stageOrUnstage(stage, this.targetOf(r)) });
  }

  private targetOf(r: TreeRow): EditTarget {
    const changes = this.changes;
    if (r.kind === "group" && changes?.state === "ok") return groupTarget(changes, r.side, this.filter.trim() !== "");
    return { paths: r.paths };
  }

  /** A row pressed: a file opens its diff in the work area; a group or a folder opens or closes. */
  private go(key: string): void {
    const r = this.rows.find((row) => row.key === key);
    if (!r) return;
    if (r.kind === "file") navigate(diffHref(r.paths[0] ?? "", r.side));
    else this.setOpen(key, !r.expanded);
  }

  private setOpen(key: string, open: boolean): void {
    if (open) this.collapsed.delete(key);
    else this.collapsed.add(key);
    this.render();
  }
}

let pane: ChangesPane | null = null;

onInit(async (context, init) => {
  pane = new ChangesPane(init.locale);
  pane.setRoute(context);
  pane.mount();
  await pane.load();
});

onContext((context) => {
  if (!pane) return;
  // A move of the work area only marks another row; the repository is read on Refresh.
  pane.setRoute(context);
  pane.render();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
});

readOnNotices(() => pane);
