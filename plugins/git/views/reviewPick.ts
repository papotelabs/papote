// The Git tab's Review page while no review is open (`?view=review` with no source): what the Review
// pane beside is for, the review already started to go on with, and the keys of the pane's list. The
// pane lists everything (reviewChooser.ts); this page only offers Continue, on the newest started
// review that is not a pull request's (which would ask GitHub). It reads `review.started`; the pane's
// chooser opens the newest ones for their counts and tells them (`started`, reviewShare.ts), asked
// for once the page has read, and the page counts the one it offers itself meanwhile (a closed pane
// never tells), saying it counts until then; a review counted with no file left is passed over, and
// one that could not be counted is said by its marks ("3 files marked viewed"). Answers for
// a folder looked at before are dropped (`reset`); a read that failed says so, with Retry.

import { el, formats, navigate, type ElementNode, type Outcome } from "@papote/plugin/view";
import type { ReviewSource, StartedOk, StartedReview } from "../shared/review.ts";
import type { Backend } from "./data.ts";
import { notLoaded } from "./failures.ts";
import { pageHead, type Page } from "./parts.ts";
import { filledOf, type Filled } from "./reviewChoose.ts";
import { reviewHref } from "./reviewModel.ts";
import { pairLine } from "./reviewPair.ts";
import { share } from "./reviewShare.ts";
import type { Words } from "./strings.ts";

export interface PickHost {
  words(): Words;
  backend(): Backend;
  /** Draws the page again, when it is shown. */
  redraw(): void;
}

export class PickPage {
  private readonly host: PickHost;
  private seq = 0;
  /** null: still reading; a failure: the started reviews could not be read. */
  private read: Outcome<StartedOk> | null = null;
  /** What the pane's chooser counted, by the review's key in the marks' file. */
  private readonly filled = new Map<string, Filled>();
  /** The conversation's title of the review offered, once read (null: it has none). */
  private title: { key: string; title: string | null } | null = null;
  /** The review offered while this page counts it; null: not counting. */
  private counting: string | null = null;

  constructor(host: PickHost) {
    this.host = host;
  }

  /** Another folder is looked at: what was read is dropped, its late answers too. */
  reset(): void {
    this.seq += 1;
    this.read = null;
    this.filled.clear();
    this.title = null;
    this.counting = null;
  }

  /** The started reviews; then the pane is asked for its counts, and the title of the one offered is read. */
  async load(): Promise<void> {
    const seq = ++this.seq;
    const read = await this.host.backend().reviewStarted();
    if (seq !== this.seq) return;
    // A read that failed keeps what was found before: it is still true.
    if (read.ok || this.read === null) this.read = read;
    if (!read.ok) return;
    share({ kind: "askStarted", review: {} });
    // Said from the first frame: the marks count a file edited since it was viewed.
    const found = this.found();
    this.counting = found === null || this.filled.has(found.key) ? null : found.key;
    await this.readTitle(seq);
    // Not waited for: the page draws at once, saying it counts.
    void this.count(seq);
  }

  /** Counts the review offered itself when the pane has not (closed, or not answered yet); the card says it counts until one count is in. */
  private async count(seq: number): Promise<void> {
    const found = this.found();
    if (found === null || this.filled.has(found.key)) {
      this.counting = null;
      return;
    }
    this.counting = found.key;
    const read = await this.host.backend().reviewOpen(found.source, null);
    if (seq !== this.seq) return;
    if (read.ok && read.value.state === "ok" && !this.filled.has(found.key)) this.filled.set(found.key, filledOf(read.value));
    this.counting = null;
    this.host.redraw();
  }

  /** The pane told its counts: the review offered may be another, or said by them. */
  heard(filled: Readonly<Record<string, Filled>>): void {
    for (const [key, f] of Object.entries(filled)) this.filled.set(key, f);
    const seq = this.seq;
    this.host.redraw();
    void this.readTitle(seq).then((changed) => {
      if (changed) this.host.redraw();
    });
  }

  /** The review to continue: the newest started one, not a pull request's, that the pane did not count done. */
  private found(): StartedReview | null {
    const read = this.read;
    if (read?.ok !== true) return null;
    return read.value.reviews.find((s) => {
      const f = this.filled.get(s.key);
      return s.source.kind !== "pr" && (f === undefined || f.viewed < f.total);
    }) ?? null;
  }

  /** The title of the review offered, when it is another than the one read; true when it was read. */
  private async readTitle(seq: number): Promise<boolean> {
    const found = this.found();
    if (found === null || this.title?.key === found.key) return false;
    const title = await this.titleOf(found.source);
    if (seq !== this.seq) return false;
    this.title = { key: found.key, title };
    return true;
  }

  /** A conversation's title, from its worktree's row; null for anything else or when it is not read. */
  private async titleOf(source: ReviewSource): Promise<string | null> {
    const slug = source.kind === "pr" ? undefined : source.folder;
    if (slug === undefined) return null;
    const read = await this.host.backend().worktree(slug);
    if (!read.ok || read.value.state !== "ok") return null;
    return read.value.worktrees.find((r) => r.slug === slug)?.title ?? null;
  }

  private retry(): void {
    void this.load().then(() => this.host.redraw());
  }

  draw(): Page {
    const w = this.host.words();
    const body: ElementNode[] = [el("ui-empty", { title: w.t("rv.pk.title"), text: w.t("rv.pk.lead"), icon: "file-check" })];
    const read = this.read;
    const found = this.found();
    if (read === null) body.push(el("ui-spinner", { label: w.t("rv.pk.reading") }));
    else if (!read.ok) body.push(notLoaded(w, "missing.started", () => this.retry()));
    else if (found !== null) body.push(this.card(w, found));
    body.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("rv.pk.hint")]));
    return { head: pageHead({ title: w.t("rv.diff.title") }), body: [el("ui-stack", { gap: 3, pad: 4 }, body)] };
  }

  private card(w: Words, review: StartedReview): ElementNode {
    const title = (this.title?.key === review.key ? this.title.title : null) ?? pairLine(w, review.source);
    const filled = this.filled.get(review.key);
    let viewed: string;
    if (filled !== undefined) viewed = w.t("rv.pk.viewedOf", { title, viewed: filled.viewed, total: filled.total });
    else viewed = this.counting === review.key ? w.t("rv.pk.counting", { title }) : w.plural("rv.pk.viewed", review.viewed, { title });
    const lines: ElementNode[] = [el("ui-text", {}, [viewed])];
    if (filled !== undefined && filled.edited > 0) {
      const edited = filled.edited === 1 && filled.editedPath !== null ? w.t("rv.pk.editedOne", { name: baseName(filled.editedPath) }) : w.t("rv.pk.editedMany", { count: filled.edited });
      lines.push(el("ui-text", { tone: "warning" }, [edited]));
    }
    const at = review.last.at;
    const left = at === null ? w.t("rv.pk.leftNoTime", { path: review.last.path }) : w.t("rv.pk.left", { path: review.last.path, when: formats(w.locale).when(at * 1000, Date.now()) });
    // The screen opens on the first file not viewed, as any review does.
    const go = el("ui-button", { tone: "primary", size: "small" }, [w.t("rv.pk.continue")], { press: () => navigate(reviewHref({ source: review.source, folder: null })) });
    lines.push(el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [el("ui-text", { size: "small", emphasis: "low" }, [left]), go]));
    return el("ui-card", { title: w.t("rv.pk.continueTitle"), level: 3 }, [el("ui-stack", { gap: 1 }, lines)]);
  }
}

const baseName = (path: string): string => path.slice(path.lastIndexOf("/") + 1);
