// The Changes pane (wiki: Git plugin › The tab and the panes), in the Git tab's rail (`bar:
// tab:git`): the branch, a commit box (message, Amend, Commit, Push), then the tree of the changed
// files (changeList.ts): its rows, its selection of several files and its right-click menu. One
// write runs at a time (stage, unstage, commit, push): the buttons are off meanwhile, and a commit
// made is said under the commit box. A write or a read that failed is a toast (failures.ts), as are
// a push's start and its end. At most `maxStatusFiles` files are listed; above it the
// pane says how many there are and offers a filter. A pane does not know its workspace's address,
// so a file opens through `navigate` with a `papote:git/…` link. It reads the repository when it
// starts, on Refresh, after a write, when another of Git's views read something new (the notice
// `changes`) or a branch moved (`branch`), and when the repository's files move (repoWatch.ts).

import { ROOT_ID, el, fail, insert, onContext, onEnvironmentChange, onInit, remove, send, setProp, started, toast, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import type { Changes, ChangesOk, EditRefusal } from "../shared/types.ts";
import { ChangeList } from "./changeList.ts";
import { fileKey } from "./changeTree.ts";
import { COMMIT_ADVICE, canCommit, commitWhy, headKey, type CommitState } from "./commitRules.ts";
import { Backend, type EditTarget } from "./data.ts";
import { failedState, failureOf, notLoadedPage, repositoryNotLoaded, tell } from "./failures.ts";
import { fallBack, setViewedFolder, viewedFolder, worktreeOf } from "./folder.ts";
import { CommitDrafts } from "./commitDraft.ts";
import { changesOf, pickChange, routePlace, type Place } from "./model.ts";
import { AUTHOR_SETTINGS, feedback, fileCounts, messageRows, replace, type Note } from "./paneParts.ts";
import { branchLine, readOnNotices, stateNotice } from "./parts.ts";
import { RepoWatch } from "./repoWatch.ts";
import { words, type Words } from "./strings.ts";

/** How long the filter waits after a key before it reads the repository again. */
const FILTER_DELAY_MS = 250;

/** The toast of a push: its start, then its end or its failure in its place. */
const PUSH_TOAST = "git-push";

/** The nodes of the pane while it shows a repository: updated where they stand, so focus and scroll stay. */
interface Ui {
  head: ElementNode<"ui-stack">;
  area: ElementNode<"ui-text-area">;
  amend: ElementNode<"ui-checkbox">;
  /** Commit, and the line beside it saying why it is off; the button is kept, so the focus stays on it. */
  commitSlot: ElementNode<"ui-row">;
  commitButton: ElementNode<"ui-button">;
  /** The line beside Commit, as drawn; null: none. */
  why: string | null;
  options: ElementNode<"ui-row">;
  pushSlot: ElementNode<"ui-row">;
  feedback: ElementNode<"ui-stack">;
  box: ElementNode<"ui-stack">;
}

class ChangesPane {
  private w: Words;
  private backend: Backend;
  private changes: Changes | null = null;
  /** The last read failed (told in a toast): with no changes read before, the pane says so. */
  private readFailed = false;
  private filter = "";
  private place: Place | null = null;
  private root: ElementNode<"ui-stack"> | null = null;
  private filterBox: ElementNode<"ui-stack"> | null = null;
  private body: ElementNode<"ui-stack"> | null = null;
  private ui: Ui | null = null;
  private asked = 0;
  /** Counts the folders looked at: a write started in an earlier one says nothing here. */
  private folders = 0;
  /** Reads under way: a notice that comes meanwhile is about one of them, and is not followed. */
  reading = 0;
  private filterShown = false;
  private typing: ReturnType<typeof setTimeout> | null = null;
  /** The tree of the changed files, with its selection and its menu. */
  private readonly list: ChangeList;
  /** The commit message of each folder, kept while the tab is left (commitDraft.ts). */
  private readonly drafts = new CommitDrafts();
  private message = "";
  private amend = false;
  /** The subject of the commit Amend replaces, once read; null before. */
  private lastSubject: string | null = null;
  /** The HEAD `lastSubject` was read for (commitRules.ts `headKey`): shown only while HEAD is that one. */
  private lastFor: string | null = null;
  /** The box is to be emptied (a commit worked): the next draw sets the field back. */
  private clearBox = false;
  private busy = false;
  private note: Note | null = null;
  /** The pane's size class: compact, the message field is two rows, so the list has room under the box. */
  private size: ViewSize;

  constructor(locale: string, size: ViewSize) {
    this.w = words(locale);
    this.size = size;
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.list = new ChangeList({
      words: () => this.w,
      busy: () => this.busy,
      filtered: () => this.filter.trim() !== "",
      edit: (stage, target) => void this.stageOrUnstage(stage, target),
      reload: () => void this.load(),
    });
  }

  /** Reads what the person kept for the tree, and this folder's commit message; never rejects. */
  async start(): Promise<void> {
    await Promise.all([this.list.start(), this.drafts.read()]);
    // The draft kept comes back, unless the person typed meanwhile.
    if (this.message === "") this.showDraft();
  }

  /** The box shows the draft kept for the folder looked at. */
  private showDraft(): void {
    const draft = this.drafts.of(viewedFolder());
    if (draft === this.message) return;
    this.message = draft;
    if (this.ui) send(setProp(this.ui.area, "value", draft));
    this.syncCommitButton();
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.mount();
  }

  setSize(size: ViewSize): void {
    this.size = size;
    if (this.ui) send(setProp(this.ui.area, "rows", messageRows(size)));
  }

  setRoute(context: Record<string, unknown>): void {
    this.place = routePlace(context);
  }

  get fingerprint(): string | null {
    return this.changes?.state === "ok" ? this.changes.fingerprint : null;
  }

  /** Another folder is looked at: drops the old folder's changes, so no control writes there, then reads the new one. */
  async switchFolder(): Promise<void> {
    this.asked += 1;
    this.folders += 1;
    this.changes = null;
    this.readFailed = false;
    this.note = null;
    this.clearBox = false;
    this.lastSubject = null;
    // Amend ticked for the folder left would rewrite this one's last commit: it starts unticked.
    this.amend = false;
    // Each folder has its own draft: the box, drawn again below, shows this one's.
    this.message = this.drafts.of(viewedFolder());
    this.render();
    await this.load();
  }

  async load(): Promise<void> {
    const seq = ++this.asked;
    this.reading += 1;
    const read = await this.backend.changes(this.filter).finally(() => (this.reading -= 1));
    if (seq !== this.asked) return;
    if (read.ok && read.value.state === "worktree-gone") fallBack();
    const before = this.changes?.state === "ok" ? this.changes.branch : undefined;
    this.changes = read.ok ? read.value : this.changes;
    if (this.changes?.state === "ok") this.followHead(before, this.changes);
    this.readFailed = !read.ok;
    const why = failureOf(this.w, read);
    if (why !== null) tell(this.w, "git-pane-changes", this.w.t("loadFailed", { reason: why }), () => void this.load());
    this.render();
  }

  /** HEAD as read now: another branch unticks Amend, whose commit is no longer the one meant; another commit is read again for its subject. */
  private followHead(before: string | null | undefined, changes: ChangesOk): void {
    if (before !== undefined && before !== changes.branch) this.amend = false;
    if (this.amend && this.lastFor !== headKey(changes)) void this.readLast();
  }

  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.filterShown = this.needsFilter();
    // The tree's menu is drawn by the shell above the view: its box, last here, takes no room.
    this.filterBox = el("ui-stack", { gap: 0 }, [...(this.filterShown ? [this.filterField()] : []), this.list.overlay()]);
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
      // A menu left open by a tree that is gone closes.
      out.push(remove(this.root, 1), insert(this.root, 1, this.body), ...this.list.update(null, null));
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
    this.list.leave();
    if (this.changes === null) {
      if (!this.readFailed) return [el("ui-spinner", { label: w.t("loading") })];
      return [notLoadedPage(w, "missing.repository", () => void this.load())];
    }
    // git itself failed (told in a toast): what is missing; else what the folder is, with Refresh.
    if (failedState(this.changes.state)) return [repositoryNotLoaded(w, this.changes.state, () => void this.load())];
    if (this.changes.state !== "ok") return [...stateNotice(w, this.changes), el("ui-row", {}, [el("ui-button", { size: "small", icon: "refresh-cw" }, [w.t("refresh")], { press: () => void this.load() })])];
    const changes = this.changes;
    const head = this.head(changes);
    const tree = this.list.draw(changes, this.selectedKey(changes));
    const box = this.commitBox(changes);
    this.ui = { head, ...box };
    return [head, box.box, tree];
  }

  /** Updates the nodes in place: the head, the tree's rows and the box's buttons and notes. */
  private refresh(ui: Ui, changes: ChangesOk): MutationRecord[] {
    if (!this.body) return [];
    const head = this.head(changes);
    const pushSlot = this.pushSlot(changes);
    const feedback = this.feedback();
    const out = [
      ...replace(this.body, 0, head),
      ...this.list.update(changes, this.selectedKey(changes)),
      // Amend as it is now: unticked by a commit, another folder or another branch.
      setProp(ui.amend, "disabled", this.busy),
      setProp(ui.amend, "checked", this.amend),
      ...replace(ui.options, 1, pushSlot),
      ...replace(ui.box, 2, feedback),
    ];
    if (this.clearBox) {
      this.clearBox = false;
      out.push(setProp(ui.area, "value", ""));
    }
    // After the box is emptied: Commit and its line read the message and Amend as they are now.
    out.push(...this.commitRecords(ui, changes));
    ui.head = head;
    ui.pushSlot = pushSlot;
    ui.feedback = feedback;
    return out;
  }

  private head(changes: ChangesOk): ElementNode<"ui-stack"> {
    const w = this.w;
    const nodes: ElementNode[] = [el("ui-row", { gap: 1, align: "center", justify: "between" }, [branchLine(w, changes), this.refreshButton()])];
    if (changes.operation) nodes.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("operation", { operation: changes.operation })]));
    nodes.push(...fileCounts(w, changes, this.filter));
    return el("ui-stack", { gap: 1 }, nodes);
  }

  // The commit box ---------------------------------------------------------------------------

  /** The box as the rules read it (commitRules.ts); the subject only for the HEAD it was read for. */
  private state(changes: ChangesOk): CommitState {
    return { busy: this.busy, message: this.message, amend: this.amend, filter: this.filter, lastSubject: this.lastFor === headKey(changes) ? this.lastSubject : null };
  }

  /** The line beside Commit: why it is off, or what Amend keeps. */
  private whyNode(why: string): ElementNode {
    return el("ui-text", { size: "small", emphasis: "low" }, [why]);
  }

  /** Commit on or off and its line, set in place: the button stays the node the person pressed or focused. */
  private commitRecords(ui: Ui, changes: ChangesOk): MutationRecord[] {
    const s = this.state(changes);
    const out = [setProp(ui.commitButton, "disabled", !canCommit(changes, s))];
    const why = commitWhy(this.w, changes, s);
    if (why === ui.why) return out;
    if (ui.why !== null) out.push(remove(ui.commitSlot, 1));
    if (why !== null) out.push(insert(ui.commitSlot, 1, this.whyNode(why)));
    ui.why = why;
    return out;
  }

  /** Reads the last commit's subject, for the line that says Amend keeps its message; an answer for a HEAD that moved meanwhile is dropped. */
  private async readLast(): Promise<void> {
    const folder = this.folders;
    const key = this.changes?.state === "ok" ? headKey(this.changes) : null;
    const log = await this.backend.history(0, "", 1);
    if (folder !== this.folders || !log.ok || this.changes?.state !== "ok" || headKey(this.changes) !== key) return;
    this.lastSubject = log.value.commits[0]?.subject ?? null;
    this.lastFor = key;
    this.syncCommitButton();
  }

  private commitBox(changes: ChangesOk): Pick<Ui, "area" | "amend" | "commitSlot" | "commitButton" | "why" | "options" | "pushSlot" | "feedback" | "box"> {
    const w = this.w;
    const area = el("ui-text-area", { label: w.t("commitLabel"), placeholder: w.t("commitPlaceholder"), value: this.message, rows: messageRows(this.size) }, [], {
      input: ({ value }) => {
        this.message = value;
        void this.drafts.keep(viewedFolder(), value);
        this.syncCommitButton();
      },
      submit: () => void this.commit(),
    });
    const amend = el("ui-checkbox", { label: w.t("amend"), checked: this.amend, disabled: this.busy }, [], {
      change: ({ checked }) => {
        this.amend = checked;
        this.syncCommitButton();
        if (checked) void this.readLast();
      },
    });
    const s = this.state(changes);
    const commitButton = el("ui-button", { size: "small", tone: "primary", icon: "check", disabled: !canCommit(changes, s) }, [w.t("commit")], { press: () => void this.commit() });
    const why = commitWhy(w, changes, s);
    const commitSlot = el("ui-row", { gap: 1, align: "center", wrap: true }, [commitButton, ...(why === null ? [] : [this.whyNode(why)])]);
    const pushSlot = this.pushSlot(changes);
    const options = el("ui-row", { gap: 2, align: "center", wrap: true }, [commitSlot, pushSlot, amend]);
    const feedback = this.feedback();
    const box = el("ui-stack", { gap: 1 }, [area, options, feedback]);
    return { area, amend, commitSlot, commitButton, why, options, pushSlot, feedback, box };
  }

  /** Typing or toggling Amend: only Commit and its line can change, so only they are sent. */
  private syncCommitButton(): void {
    const changes = this.changes;
    if (!this.ui || changes?.state !== "ok") return;
    send(...this.commitRecords(this.ui, changes));
  }

  /** The Push button (nothing when there is no branch to push; off, and why, with no remote); a slot, so it can change in place. */
  private pushSlot(changes: ChangesOk): ElementNode<"ui-row"> {
    const w = this.w;
    if (changes.branch === null || changes.detached || changes.unborn) return el("ui-row", { gap: 1 }, []);
    const label = changes.ahead ? w.t("pushAhead", { count: changes.ahead }) : w.t("push");
    // An older backend does not say: Push stays on, and the push says why it failed.
    const noRemote = changes.hasRemote === false;
    const button = el("ui-button", { size: "small", icon: "arrow-up", disabled: this.busy || noRemote }, [label], { press: () => void this.push(false) });
    const why = noRemote ? [el("ui-text", { size: "small", emphasis: "low" }, [w.t("pushNoRemote")])] : [];
    return el("ui-row", { gap: 1, align: "center", wrap: true }, [button, ...why]);
  }

  private feedback(): ElementNode<"ui-stack"> {
    return feedback(this.w, this.busy, this.note, () => void this.push(true));
  }

  // Writes -----------------------------------------------------------------------------------

  /** Runs one write: the buttons are off meanwhile; then its note is shown and the repository read again. */
  private async write(run: () => Promise<Note | null>): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.note = null;
    this.render();
    const folder = this.folders;
    try {
      const note = await run();
      if (folder === this.folders) this.note = note;
    } finally {
      this.busy = false;
    }
    if (folder === this.folders) await this.load();
    else this.render();
  }

  /** A refused write, told in the toast `id`: our words for the reasons that need a setting, else the backend's. No note under the box. */
  private refused(id: string, refusal: EditRefusal): null {
    tell(this.w, id, this.w.maybe(`edit.${refusal.reason}`, refusal.message));
    return null;
  }

  /** A write whose call failed, told in the toast `id`. */
  private failed(id: string, reason: string): null {
    tell(this.w, id, this.w.t("editFailed", { reason }));
    return null;
  }

  private async stageOrUnstage(stage: boolean, target: EditTarget): Promise<void> {
    await this.write(async () => {
      const done = await (stage ? this.backend.stage(target) : this.backend.unstage(target));
      if (!done.ok) return this.failed("git-stage", done.reason);
      return done.value.ok ? null : this.refused("git-stage", done.value);
    });
  }

  private async commit(): Promise<void> {
    const changes = this.changes;
    if (changes?.state !== "ok" || !canCommit(changes, this.state(changes))) return;
    const folder = this.folders;
    const [slug, message] = [viewedFolder(), this.message];
    await this.write(async () => {
      const done = await this.backend.commit(message, this.amend);
      if (!done.ok) return this.failed("git-commit", done.reason);
      if (!done.value.ok) {
        const refusal = done.value;
        const said = this.w.maybe(`edit.${refusal.reason}`, refusal.message);
        // git itself failed (a timeout, a lock, `failed`): a danger toast, git's sentence the cause Investigate hands over.
        if (!COMMIT_ADVICE.has(refusal.reason)) {
          fail(said, refusal.message === "" ? { id: "git-commit" } : { id: "git-commit", cause: refusal.message });
          return null;
        }
        // What to do before committing, not a failure: it stays under the box until the next write, with the setting it needs.
        return { tone: "warning", text: said, ...(refusal.reason === "no-identity" ? { settings: AUTHOR_SETTINGS } : {}) };
      }
      // The draft committed is done with; one typed since is kept.
      if (this.drafts.of(slug) === message) void this.drafts.keep(slug, "");
      // Another folder looked at meanwhile: the draft in the box is its own, not the one committed.
      // A message typed while the commit ran stays in the box; Amend is unticked either way.
      if (folder === this.folders) {
        this.amend = false;
        if (this.message === message) {
          this.message = "";
          this.clearBox = true;
        }
      }
      this.lastSubject = null;
      this.lastFor = null;
      return { tone: "success", text: this.w.t(done.value.amended ? "amended" : "committed", { commit: done.value.commit }) };
    });
  }

  /** A push reaches the remote and runs on: its start is a toast, which its end or its failure replaces. */
  private async push(setUpstream: boolean): Promise<void> {
    const branch = this.changes?.state === "ok" ? (this.changes.branch ?? "HEAD") : "HEAD";
    await this.write(async () => {
      started(this.w.t("br.started.push", { branch }), { id: PUSH_TOAST });
      const done = await this.backend.push(setUpstream);
      if (!done.ok) return this.failed(PUSH_TOAST, done.reason);
      const answer = done.value;
      if (!answer.ok) {
        if (answer.reason !== "no-upstream") return this.refused(PUSH_TOAST, answer);
        // Not pushed for what the branch is, not a failure: said with Publish branch under the box.
        const text = this.w.t("noUpstream", { branch: answer.branch ?? "", remote: answer.remote ?? "origin" });
        toast(text, { id: PUSH_TOAST, tone: "warning" });
        return { tone: "warning", text, publish: true };
      }
      const upstream = answer.upstream ?? `${answer.remote}/${answer.branch}`;
      const text = answer.upToDate ? this.w.t("upToDate") : this.w.t(answer.newBranch ? "published" : "pushed", { branch: answer.branch, upstream });
      toast(text, { id: PUSH_TOAST, tone: "success" });
      return null;
    });
  }

  /** The row of the file the work area shows, in the change it shows: the tree selects it when the work area moves to it. */
  private selectedKey(changes: ChangesOk): string | null {
    if (this.place === null || this.place.path === "") return null;
    const found = pickChange(changesOf(changes, this.place.path), this.place.side);
    return found === null ? null : fileKey(found.side, this.place.path);
  }
}

let pane: ChangesPane | null = null;
const watch = new RepoWatch(() => pane);

onInit(async (context, init) => {
  setViewedFolder(worktreeOf(init));
  pane = new ChangesPane(init.locale, init.size);
  pane.setRoute(context);
  const kept = pane.start();
  pane.mount();
  await Promise.all([kept, pane.load(), watch.watch()]);
});

onContext((context) => {
  if (!pane) return;
  // A move of the work area only marks another row; the repository is read on Refresh.
  pane.setRoute(context);
  pane.render();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
  if (changed.includes("size")) pane?.setSize(env.size);
  // Another folder looked at: its changes, staged and committed there.
  if (changed.includes("worktree") && setViewedFolder(worktreeOf(env))) void Promise.all([pane?.switchFolder(), watch.watch()]);
});

readOnNotices(() => pane);
