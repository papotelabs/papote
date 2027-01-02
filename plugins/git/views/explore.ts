// The Git tab's History, Blame and Conflict sections (wiki: Git plugin › The tab and the panes), each
// a small class the tab draws in its work area: the log as a `ui-commit-list` with its graph (a
// commit opens whole in the Review screen), a file's blame as a `ui-blame`, and a file in conflict
// as a `ui-conflict`. They read through the backend's
// `history`, `blame` and `conflict`; the conflict section writes the person's choices with `resolve`
// (once every conflict has one) and stages the file only when the person presses Mark as resolved.
// What a press or a choice changes is set on the nodes in place (a redraw would drop the choices
// `ui-conflict` keeps), and the section asks the tab to redraw only when its data changed. Kept per
// folder (kept.ts): the History's commit selected and how far it was listed, a blame's run selected;
// the shell keeps the conflict's partial choices (`keep`), and a restore of them never writes the file.

import { el, navigate, send, setProp, setText, text, type ElementNode } from "@papote/plugin/view";
import type { BlameOk, ConflictDeleted, ConflictOk, EditRefusal, HistoryCommit, NoText } from "../shared/types.ts";
import type { Backend, Outcome } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { keepName, kept, ofRoot, rootId } from "./kept.ts";
import { blameRows, commitRows } from "./model.ts";
import { commitHref } from "./reviewModel.ts";
import type { Words } from "./strings.ts";

type Text = ReturnType<typeof text>;

/** The most commits the History lists again on its own, to reach the pages and the commit the person left. */
export const HISTORY_REACH = 1000;

/** The id of a file's blame in the kept runs: the folder looked at and the path. */
const blameId = (path: string): string => `${rootId()}\n${path}`;

/** What a section needs from the tab: the words, the backend, a redraw and a re-read. */
export interface SectionHost {
  words(): Words;
  backend(): Backend;
  redraw(): void;
  /** Reads the repository again (a file was staged). */
  reload(): void;
}

/** A date as the person's locale writes it, or the text as it came. */
export function when(w: Words, iso: string): string {
  const at = Date.parse(iso);
  return Number.isNaN(at) ? iso : new Date(at).toLocaleString(w.locale, { dateStyle: "medium", timeStyle: "short" });
}

/** The current branch's log, newest first, a page at a time. */
export class HistorySection {
  private readonly host: SectionHost;
  private commits: HistoryCommit[] = [];
  private more = false;
  /** The last read failed: told in a toast, and the place of a log never read says so. */
  private failed = false;
  private loaded = false;
  private busy = false;
  private generation = 0;
  /** The commit last chosen: still selected when the person comes back from its Review screen. */
  private selected: string | null = null;
  /**
   * The commit a click just opened: the `activate` of the same double-click comes after it, and
   * must not open it a second time (a second entry in the tab's history). Forgotten as soon as the
   * History is shown again (`revisit`), and when the log is read again.
   */
  private opened: string | null = null;

  constructor(host: SectionHost) {
    this.host = host;
  }

  /** Forgets the commits listed and refuses the pages still on their way: they belong to the folder left. */
  reset(): void {
    this.generation += 1;
    this.commits = [];
    this.more = false;
    this.failed = false;
    this.loaded = false;
    this.busy = false;
    this.selected = null;
    this.opened = null;
  }

  /** The History is shown again (the tab came back to the overview): a click opens any commit, the one opened last too. */
  revisit(): void {
    this.opened = null;
  }

  /** A page read: its failure is told in a toast, with `retry`. */
  private took(read: Outcome<unknown>, retry: () => void): void {
    this.failed = !read.ok;
    const w = this.host.words();
    if (!read.ok) tell(w, "git-history", w.t("historyFailed", { reason: read.reason }), retry);
  }

  /**
   * Reads the first page again, replacing what was listed; then the older pages, as far as the
   * person had loaded them and as far as the commit they selected (kept per folder), at most
   * HISTORY_REACH commits. A commit no longer in the log is silently not selected.
   */
  async load(): Promise<void> {
    const generation = ++this.generation;
    this.opened = null;
    const read = await this.host.backend().history(0);
    if (generation !== this.generation) return;
    this.loaded = true;
    this.busy = false;
    this.took(read, () => this.host.reload());
    if (!read.ok) return;
    this.commits = read.value.commits;
    this.more = read.value.more;
    const place = ofRoot(kept().history);
    const want = place?.hash ?? "";
    const has = (): boolean => want !== "" && this.commits.some((c) => c.hash === want);
    const count = Math.min(place?.count ?? 0, HISTORY_REACH);
    while (this.more && this.commits.length < HISTORY_REACH && (this.commits.length < count || (want !== "" && !has()))) {
      const page = await this.host.backend().history(this.commits.length);
      if (generation !== this.generation) return;
      if (!page.ok || page.value.commits.length === 0) break;
      this.commits = [...this.commits, ...page.value.commits];
      this.more = page.value.more;
    }
    this.selected = has() ? want : null;
  }

  /** Keeps how far the log is listed and the commit selected, for the folder looked at. */
  private keepPlace(): void {
    kept().history.set(rootId(), { hash: this.selected ?? "", count: this.commits.length });
  }

  /** Reads the next page and adds it below. */
  async loadMore(): Promise<void> {
    if (this.busy || !this.more) return;
    const generation = this.generation;
    this.busy = true;
    this.host.redraw();
    const read = await this.host.backend().history(this.commits.length);
    if (generation !== this.generation) return;
    this.busy = false;
    this.took(read, () => void this.loadMore());
    if (read.ok) {
      this.commits = [...this.commits, ...read.value.commits];
      this.more = read.value.more;
      this.keepPlace();
    }
    this.host.redraw();
  }

  /**
   * Opens the commit whole in the Review screen: on a click (`select` `via: "click"`), on Enter or a
   * double-click (`activate`). The arrow keys only move the selection. A double-click sends its
   * click then `activate`: the commit its click opened is not opened again.
   */
  private open(hash: string): void {
    this.choose(hash);
    if (this.opened === hash) return;
    const commit = this.commits.find((c) => c.hash === hash);
    if (!commit) return;
    this.opened = hash;
    navigate(commitHref(commit.hash, commit.parents));
  }

  private choose(hash: string): void {
    if (hash === this.selected) return;
    this.selected = hash;
    this.keepPlace();
  }

  private select(hash: string, via: string | undefined): void {
    if (via === "click") this.open(hash);
    else this.choose(hash);
  }

  draw(): ElementNode[] {
    const w = this.host.words();
    const out: ElementNode[] = [el("ui-heading", { level: 3 }, [w.t("historyTitle")])];
    if (!this.loaded) return [...out, el("ui-spinner", { label: w.t("historyLoading") })];
    // A page that failed leaves the commits listed, with Load older commits to ask again.
    if (this.failed && this.commits.length === 0) return [...out, notLoaded(w, "missing.history", () => this.host.reload())];
    const list = el("ui-commit-list", { keep: keepName("history"), label: w.t("historyLabel"), commits: commitRows(this.commits), graph: true, empty: w.t("historyEmpty"), ...(this.selected === null ? {} : { selected: this.selected }) }, [], {
      select: ({ hash, via }) => this.select(hash, via),
      activate: ({ hash }) => this.open(hash),
    });
    out.push(list);
    // A shallow clone: where its history stops, once the list reached it.
    const cut = this.more ? undefined : this.commits.find((c) => c.shallow === true);
    if (cut !== undefined) out.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("historyCut", { short: cut.short })]));
    if (this.more) out.push(el("ui-row", {}, [el("ui-button", { size: "small", disabled: this.busy }, [w.t("historyMore")], { press: () => void this.loadMore() })]));
    return out;
  }
}

/** One file's blame: its text with who last changed each run of lines. */
export class BlameSection {
  private readonly host: SectionHost;
  private data: Outcome<BlameOk | NoText> | null = null;
  /** Counts the loads: only the last one's answer is kept, whatever order the answers come in. */
  private loads = 0;
  /** The hash of the run selected, "" for lines not committed yet, null for none; kept per folder and file. */
  private selected: string | null = null;
  /** The file blamed, once read. */
  private path: string | null = null;
  private node: ElementNode<"ui-blame"> | null = null;
  private detail: Text = text("");

  constructor(host: SectionHost) {
    this.host = host;
  }

  /** Forgets the blame shown and refuses the answer on its way: the tab moved to another page. */
  reset(): void {
    this.loads += 1;
    this.data = null;
    this.selected = null;
    this.path = null;
  }

  async load(path: string): Promise<void> {
    this.reset();
    const load = this.loads;
    const data = await this.host.backend().blame(path);
    if (load !== this.loads) return;
    this.data = data;
    this.path = path;
    // The run the person selected last in this file, while it still has one.
    const run = kept().blameRun.get(blameId(path));
    const rows = data.ok && data.value.state === "ok" ? data.value.rows : [];
    if (run !== undefined && (run === "" || rows.some((r) => r.hash === run))) this.selected = run;
    const w = this.host.words();
    const why = failureOf(w, data);
    if (why !== null) tell(w, "git-blame", w.t("blameFailed", { path, reason: why }), () => this.host.reload());
  }

  private select(hash: string): void {
    this.selected = hash;
    if (this.path !== null) kept().blameRun.set(blameId(this.path), hash);
    if (this.node) send(setProp(this.node, "selected", hash === "" ? null : hash));
    send(setText(this.detail, this.detailText()));
  }

  private detailText(): string {
    const w = this.host.words();
    if (this.data?.ok !== true || this.data.value.state !== "ok") return "";
    if (this.selected === null) return "";
    const selected = this.selected;
    const run = this.data.value.rows.find((r) => r.hash === selected);
    if (!run) return w.t("blameUncommitted");
    return w.t("blameSelected", { short: run.hash?.slice(0, 7) ?? "", summary: run.summary ?? "", author: run.author ?? "", date: run.date === null ? "" : when(w, run.date) });
  }

  draw(path: string): ElementNode[] {
    const w = this.host.words();
    if (this.data === null) return [el("ui-spinner", { label: w.t("loading") })];
    if (!this.data.ok || failureOf(w, this.data) !== null) return [notLoaded(w, "missing.blame", () => this.host.reload())];
    const blame = this.data.value;
    if (blame.state !== "ok") return [el("ui-text", { emphasis: "low" }, [w.maybe(`blame.${blame.state}`, blame.message, { path })])];
    const selected = this.selected === null || this.selected === "" ? {} : { selected: this.selected };
    this.node = el("ui-blame", { label: w.t("blameLabel", { path }), text: blame.text, rows: blameRows(blame.rows), keep: keepName("blame", path), ...selected }, [], {
      select: ({ hash }) => this.select(hash),
    });
    this.detail = text(this.detailText());
    return [el("ui-text", { size: "small", emphasis: "low" }, [this.detail]), this.node];
  }
}

/** One file in conflict: ours or theirs or both for each conflict; the file is written once all are chosen. */
export class ConflictSection {
  private readonly host: SectionHost;
  private data: Outcome<ConflictOk | ConflictDeleted | NoText> | null = null;
  /** Counts the loads: only the last one's answer is kept, so one file's text never sits under another's path. */
  private loads = 0;
  private saves = 0;
  /**
   * Counts the resets (another page, another folder), never the reads of the same page: a stage
   * started before one neither says nor offers a Retry there, since Retry stages in the folder looked at.
   */
  private context = 0;
  private progress: Text = text("");
  private status: ElementNode<"ui-text"> | null = null;
  private statusText: Text = text("");
  private mark: ElementNode<"ui-button"> | null = null;
  /** Delete the file, on the page of a file one side deleted. */
  private remove: ElementNode<"ui-button"> | null = null;

  constructor(host: SectionHost) {
    this.host = host;
  }

  /** Forgets the conflict shown and refuses the answers still on their way: the folder it came from is left. */
  reset(): void {
    this.loads += 1;
    this.saves += 1;
    this.context += 1;
    this.data = null;
  }

  async load(path: string): Promise<void> {
    const load = ++this.loads;
    this.data = null;
    this.saves += 1;
    const data = await this.host.backend().conflict(path);
    if (load !== this.loads) return;
    this.data = data;
    const w = this.host.words();
    const why = failureOf(w, data);
    if (why !== null) tell(w, "git-conflict", w.t("conflictFailed", { path, reason: why }), () => this.host.reload());
  }

  /** Says a state under the choices, in `tone`, and turns Mark as resolved on or off. A failure is not said here: it is a toast. */
  private say(message: string, tone: "warning" | "success" | null, markable: boolean): void {
    const records = [setText(this.statusText, message)];
    if (this.status) records.push(setProp(this.status, "tone", tone));
    if (this.mark) records.push(setProp(this.mark, "disabled", !markable));
    if (this.remove) records.push(setProp(this.remove, "disabled", !markable));
    send(...records);
  }

  /**
   * The choices changed. `restored`: the shell gave back choices kept from before (a tab switch, a
   * restart); only the progress follows, and the file is never written for it: a restore never acts.
   */
  private async changed(path: string, chosen: string, resolved: number, total: number, restored: boolean): Promise<void> {
    const w = this.host.words();
    const save = ++this.saves;
    send(setText(this.progress, w.t("conflictProgress", { resolved, total })));
    this.say("", null, false);
    if (restored || resolved < total) return;
    const written = await this.host.backend().resolve(path, chosen);
    if (save !== this.saves) return;
    if (!written.ok) tell(w, "git-conflict-save", w.t("conflictSaveFailed", { reason: written.reason }));
    else if (!written.value.ok) tell(w, "git-conflict-save", w.t("conflictSaveFailed", { reason: written.value.message }));
    // Written, yet not resolved: what the file holds now, not a failed write.
    else if (written.value.markers > 0) this.say(w.t("conflictStill", { path }), "warning", false);
    else this.say(w.t("conflictSaved", { path }), "success", true);
  }

  /** Marks the file resolved: staged as the working folder holds it. */
  private stage(path: string): Promise<void> {
    return this.settle(path, () => this.host.backend().stage({ paths: [path] }), "resolvedStaged", "git-conflict-stage");
  }

  /** Resolves a file one side deleted by deleting it. */
  private drop(path: string): Promise<void> {
    return this.settle(path, () => this.host.backend().resolveDeleted(path), "conflictDeletedDone", "git-conflict-delete");
  }

  /** Runs a write that resolves the file, and says how it ended; `done` is said when it worked. */
  private async settle(path: string, write: () => Promise<Outcome<{ ok: true } | EditRefusal>>, done: "resolvedStaged" | "conflictDeletedDone", toast: string): Promise<void> {
    const w = this.host.words();
    const context = this.context;
    this.say("", null, false);
    const written = await write();
    let why: string | null = null;
    if (!written.ok) why = written.reason;
    else if (!written.value.ok) why = written.value.message;
    // The person moved meanwhile: the page shown is another's, and a Retry would write there.
    const here = context === this.context;
    if (why === null) {
      if (!here) return;
      this.say(w.t(done, { path }), "success", false);
      this.host.reload();
      return;
    }
    // Not written: told in a toast, and the buttons are on again. Its Retry does nothing once the person moved.
    tell(w, toast, w.t("editFailed", { reason: why }), here ? () => { if (context === this.context) void this.settle(path, write, done, toast); } : undefined);
    if (here) this.say("", null, true);
  }

  /** A file a side has no file for (deleted there, on both sides, or only added or renamed on one): how, and Keep (when the working folder has a file) or Delete instead of choices. */
  private drawDeleted(path: string, deleted: ConflictDeleted): ElementNode[] {
    const w = this.host.words();
    this.statusText = text("");
    this.status = el("ui-text", { size: "small" }, [this.statusText]);
    this.remove = el("ui-button", { size: "small", tone: "danger", icon: "trash-2" }, [w.t("conflictDelete")], { press: () => void this.drop(path) });
    // Gone from the working folder too: there is nothing to keep.
    this.mark = deleted.exists ? el("ui-button", { size: "small", tone: "primary", icon: "check" }, [w.t("conflictKeep")], { press: () => void this.stage(path) }) : null;
    const buttons = this.mark === null ? [this.remove] : [this.mark, this.remove];
    return [
      el("ui-text", {}, [w.t(`conflict.how.${deleted.how}`, { path })]),
      el("ui-text", { size: "small", emphasis: "low" }, [w.t(deleted.exists ? "conflictDeletedHelp" : "conflictDeletedGone", { path })]),
      el("ui-row", { gap: 2, align: "center", wrap: true }, [...buttons, this.status]),
    ];
  }

  draw(path: string): ElementNode[] {
    const w = this.host.words();
    if (this.data === null) return [el("ui-spinner", { label: w.t("loading") })];
    if (!this.data.ok || failureOf(w, this.data) !== null) return [notLoaded(w, "missing.conflict", () => this.host.reload())];
    const conflict = this.data.value;
    this.remove = null;
    if (conflict.state === "deleted") return this.drawDeleted(path, conflict);
    if (conflict.state !== "ok") return [el("ui-text", { emphasis: "low" }, [w.maybe(`conflict.${conflict.state}`, conflict.message, { path })])];
    this.progress = text("");
    this.statusText = text("");
    this.status = el("ui-text", { size: "small" }, [this.statusText]);
    this.mark = el("ui-button", { size: "small", tone: "primary", icon: "check", disabled: true }, [w.t("markResolved")], { press: () => void this.stage(path) });
    // The shell keeps a partial set of choices, per folder and file, tied to this text, and tells them
    // back as a `change` with `restored: true` when the resolver is drawn again: only the progress follows.
    const choices = el("ui-conflict", { label: w.t("conflictLabel", { path }), path, text: conflict.text, keep: keepName("conflict", path) }, [], {
      change: (event) => void this.changed(path, event.text, event.resolved, event.total, event.restored === true),
    });
    return [
      el("ui-text", { size: "small", emphasis: "low" }, [w.t("conflictHelp")]),
      choices,
      el("ui-row", { gap: 2, align: "center", wrap: true }, [this.mark, el("ui-text", { size: "small", emphasis: "low" }, [this.progress]), this.status]),
    ];
  }
}
