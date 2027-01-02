// The Git tab's comparison of two refs, as a pull request shows it (wiki: Git plugin › The tab and
// the panes; README › Compare). Another plugin opens it with `navigate({ route })`:
// `/w/<ws>/git?view=compare&base=<ref>&head=<ref>` lists the files changed from the merge base of
// `base` and `head` to `head`, with their letters and counts, each a link to
// `/w/<ws>/git/<path>?view=compare&base=…&head=…`, its diff in `ui-diff` (sides read through
// `side.open` with `ref: "commit"`). Read-only; a ref the repository lacks is said with the advice to
// fetch it, never fetched. The backend checks and resolves the refs (`compare.rs`).

import { el, navigate, type DiffSide, type ElementNode, type ToolbarItem, type ViewSize } from "@papote/plugin/view";
import type { Compare, CompareFile, CompareOk, CompareRow, CompareSide } from "../shared/compare.ts";
import type { Backend, Outcome } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { FileDiff } from "./fileDiff.ts";
import { withFolder } from "./folder.ts";
import { kept } from "./kept.ts";
import { compareHref, letterTone, type Place } from "./model.ts";
import { letterBadge, letterMeaning, pageHead, type HeadBar, type Page } from "./parts.ts";
import type { Words } from "./strings.ts";

/** The most file rows drawn; the rest are counted. */
export const DRAWN = 1000;

/** What the section needs from the tab. */
export interface CompareHost {
  words(): Words;
  backend(): Backend;
  size(): ViewSize;
  redraw(): void;
  /** Reads everything again (Refresh). */
  reload(): void;
  /** The Git tab's whitespace option, one for its diffs and a comparison's (fileDiff.ts `shared`). */
  whitespace?: { get(): string | null; set(option: string | null): void };
}

export class CompareSection {
  private readonly host: CompareHost;
  private list: Outcome<Compare> | null = null;
  private file: Outcome<CompareFile> | null = null;
  /** The address lacked a ref: nothing is asked. */
  private missing = false;
  private loads = 0;
  private place: Place = { path: "", side: null };
  /** The file's diff: the person's choices, its controls and the `ui-diff` (fileDiff.ts). */
  private readonly diff: FileDiff;

  constructor(host: CompareHost) {
    this.host = host;
    // Its layouts are kept apart from the Git tab's; its whitespace option is the tab's (`shared`).
    this.diff = new FileDiff({ size: () => host.size(), redraw: () => host.redraw(), reread: () => void this.rereadFile(), page: "compare", choices: kept().compareDiff, ...(host.whitespace ? { shared: host.whitespace } : {}) });
  }

  /** Another folder is looked at: drops the old comparison and invalidates its reads under way. */
  reset(): void {
    this.loads += 1;
    this.list = null;
    this.file = null;
    this.missing = false;
  }

  /** Reads the comparison the address names, then its file when it names one. */
  async load(place: Place): Promise<void> {
    const seq = ++this.loads;
    this.place = place;
    const [base, head] = [place.base ?? "", place.head ?? ""];
    this.missing = base === "" || head === "";
    this.file = null;
    if (this.missing) {
      this.list = null;
      return;
    }
    const list = await this.host.backend().compare(base, head);
    if (seq !== this.loads) return;
    this.list = list;
    const w = this.host.words();
    const why = failureOf(w, list);
    if (why !== null) tell(w, "git-compare", w.t("cmp.failed", { reason: why }), () => this.host.reload());
    await this.loadFile(seq);
  }

  private async loadFile(seq: number): Promise<void> {
    const compared = this.compared();
    const row = this.row();
    if (compared === null || row === null) return;
    const read = await this.host.backend().compareFile(compared.mergeBase, compared.head.commit, row.path, row.from, this.diff.whitespace);
    if (seq !== this.loads) return;
    this.file = read;
    const w = this.host.words();
    // The toast outlives the folder and the page: its Retry reads everything again, as Refresh does.
    if (!read.ok) tell(w, "git-compare-file", w.t("fileFailed", { path: row.path, reason: read.reason }), () => this.host.reload());
  }

  private compared(): CompareOk | null {
    return this.list?.ok && this.list.value.state === "ok" ? this.list.value : null;
  }

  private row(): CompareRow | null {
    if (this.place.path === "") return null;
    return this.compared()?.files.find((f) => f.path === this.place.path) ?? null;
  }

  /** The page is being redrawn: the diff drawn before is gone from the tree, so it is no longer written to. */
  forget(): void {
    this.diff.forget();
  }

  /** The view's width changed: the diff follows it until the person picks a layout. */
  resized(): void {
    this.diff.resized();
  }

  draw(): Page {
    const w = this.host.words();
    this.diff.forget();
    if (this.missing) return { head: this.listHead(w), body: [el("ui-text", {}, [w.t("cmp.needRefs")])] };
    if (this.list === null) return { head: this.listHead(w), body: [el("ui-spinner", { label: w.t("cmp.loading") })] };
    // The failure was told in a toast (load): here, what is missing.
    if (!this.list.ok || failureOf(w, this.list) !== null) return { head: this.listHead(w), body: [notLoaded(w, "missing.compare", () => this.host.reload())] };
    const answer = this.list.value;
    if (answer.state !== "ok") {
      // What the address names is not there to compare: a state of the page, not a failed read.
      const what = w.maybe(`cmp.state.${answer.state}`, w.maybe(`state.${answer.state}`, answer.state));
      const tone = answer.state === "bad-ref" ? "warning" : "neutral";
      return { head: this.listHead(w), body: [el("ui-text", { emphasis: "high", tone }, [what]), el("ui-text", { size: "small" }, [answer.message])] };
    }
    if (this.place.path === "") {
      const totals = answer.total === 0 ? [] : [el("ui-text", {}, [w.plural("cmp.files", answer.total)]), ...this.counts(w, answer.added, answer.removed, false)];
      return { head: this.listHead(w, totals), body: [this.range(w, answer), ...this.files(w, answer)] };
    }
    return this.fileView(w, answer);
  }

  /** The list's header: Compare, the totals once read, and Refresh. */
  private listHead(w: Words, totals: ElementNode[] = []): ElementNode<"ui-page-header"> {
    return pageHead({ title: w.t("cmp.title") }, totals, this.bar(w, w.t("repoActions"), [{ key: "refresh", label: w.t("refresh"), icon: "refresh-cw" }]));
  }

  /** A header's toolbar: All files goes back to the list, a layout of the ⋯ menu is shown, any other key reads everything again. */
  private bar(w: Words, label: string, items: ToolbarItem[], controls: ElementNode[] = []): HeadBar {
    return {
      label,
      overflowLabel: w.t("moreActions"),
      items,
      controls,
      press: (key) => {
        if (key === "list") navigate({ route: compareHref(this.place.base ?? "", this.place.head ?? "") });
        else if (!this.diff.press(key)) this.host.reload();
      },
    };
  }

  private range(w: Words, c: CompareOk): ElementNode {
    const lines: ElementNode[] = [
      el("ui-row", { gap: 1, align: "center", wrap: true }, [el("ui-chip", {}, [w.t("cmp.range", { base: c.base.ref, head: c.head.ref })])]),
      el("ui-text", { size: "small", emphasis: "low" }, [w.t("cmp.from", { mergeBase: c.mergeBase.slice(0, 7), head: `${c.head.ref} ${c.head.short}` })]),
    ];
    for (const end of [c.base, c.head]) {
      if (end.via !== undefined) lines.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("cmp.via", { ref: end.ref, via: end.via })]));
    }
    return el("ui-stack", { gap: 1 }, lines);
  }

  private counts(w: Words, added: number | undefined, removed: number | undefined, binary: boolean): ElementNode[] {
    if (binary) return [el("ui-text", { size: "small", emphasis: "low" }, [w.t("binary")])];
    const out: ElementNode[] = [];
    if (added) out.push(el("ui-text", { size: "small", tone: "success" }, [w.t("added", { count: added })]));
    if (removed) out.push(el("ui-text", { size: "small", tone: "danger" }, [w.t("removed", { count: removed })]));
    return out;
  }

  private files(w: Words, c: CompareOk): ElementNode[] {
    if (c.total === 0) return [el("ui-text", {}, [w.t("cmp.none", { head: c.head.ref })])];
    const out: ElementNode[] = [];
    if (c.truncated) out.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("cmp.listedOf", { listed: c.listed, total: c.total })]));
    if (c.more) out.push(el("ui-text", { size: "small", tone: "warning" }, [w.t("cmp.more")]));
    const rows = c.files.slice(0, DRAWN).map((f) => {
      const parts: ElementNode[] = [letterBadge(f.letter, letterTone(f.letter, "staged")), el("ui-link", { href: compareHref(this.place.base ?? "", this.place.head ?? "", f.path) }, [f.path])];
      if (f.from !== undefined) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("renamedFrom", { from: f.from })]));
      parts.push(...this.counts(w, f.added, f.removed, f.binary === true));
      return el("ui-row", { gap: 2, align: "center", wrap: true }, parts);
    });
    out.push(el("ui-stack", { gap: 1 }, rows));
    if (c.files.length > DRAWN) out.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("cmp.drawnOf", { drawn: DRAWN, listed: c.files.length })]));
    return out;
  }

  private fileView(w: Words, c: CompareOk): Page {
    const path = this.place.path;
    const row = this.row();
    const title = { title: path, truncate: "middle" as const };
    if (row === null) {
      const back = el("ui-row", {}, [el("ui-link", { href: compareHref(this.place.base ?? "", this.place.head ?? "") }, [w.t("cmp.backToList")])]);
      return { head: pageHead(title), body: [this.range(w, c), el("ui-text", { emphasis: "low" }, [w.t("cmp.notInList", { path })]), back] };
    }
    const facts: ElementNode[] = [];
    if (this.file?.ok) facts.push(...this.counts(w, this.file.value.added, this.file.value.removed, this.file.value.binary));
    if (row.from !== undefined) facts.push(el("ui-text", { emphasis: "low" }, [w.t("renamedFrom", { from: row.from })]));
    const items: ToolbarItem[] = [
      { key: "list", label: w.t("cmp.backToList"), icon: "list", show: "auto" },
      { key: "refresh", label: w.t("refreshLabel"), icon: "refresh-cw", iconOnly: true },
      ...this.diff.menuItems(w, this.file?.ok ? this.file.value.whitespace : null),
    ];
    const head = pageHead({ ...title, badge: { label: row.letter, tone: letterTone(row.letter, "staged") }, meta: letterMeaning(w, row.letter) }, facts, this.bar(w, w.t("actionsLabel"), items, this.diff.controls(w, this.file?.ok ? this.file.value.whitespace : undefined)));
    this.diff.placed(head);
    return { head, body: [this.range(w, c), ...this.body(w, c)] };
  }

  /** Reads the file again (a whitespace option, Retry in its place); with no comparison read, the comparison too, or the read under way would be dropped and none replace it. */
  private async rereadFile(): Promise<void> {
    if (this.list === null) {
      this.host.reload();
      return;
    }
    const seq = ++this.loads;
    this.file = null;
    this.host.redraw();
    await this.loadFile(seq);
    if (seq === this.loads) this.host.redraw();
  }

  private body(w: Words, c: CompareOk): ElementNode[] {
    if (this.file === null) return [el("ui-spinner", { label: w.t("loading") })];
    if (!this.file.ok) return [notLoaded(w, "missing.diff", () => void this.rereadFile())];
    const f = this.file.value;
    const instead = this.diff.instead(w, this.place.path, f);
    if (instead !== null) return instead;
    const a = compareSide(f.a, w.t("cmp.label.base", { short: c.mergeBase.slice(0, 7) }), w);
    const b = compareSide(f.b, w.t("cmp.label.head", { ref: c.head.ref, short: c.head.short }), w);
    return this.diff.draw(f, a, b);
  }
}

/** A side `ui-diff` reads through `side.open`: a commit's blob, or nothing. */
export function compareSide(side: CompareSide, label: string, w: Words): DiffSide {
  if (side.ref === "commit" && side.commit !== undefined) return { label, source: "side", args: withFolder({ path: side.path, ref: "commit", commit: side.commit }) };
  return { label: w.t("label.empty"), source: "side", args: withFolder({ path: side.path, ref: "empty" }) };
}
